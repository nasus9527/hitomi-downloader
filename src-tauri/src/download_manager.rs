use std::{
    collections::HashMap,
    io::Write,
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use anyhow::{anyhow, Context};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;
use tokio::{
    sync::{watch, OwnedSemaphorePermit, Semaphore},
    task::JoinSet,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use crate::{
    config::Config,
    events::{DownloadSpeedEvent, DownloadTaskEvent},
    extensions::AnyhowErrorToStringChain,
    history::DownloadHistory,
    hitomi::{image_url_from_image, Ext},
    hitomi_client::HitomiClient,
    types::{Comic, ComicInfo, DownloadFormat},
    utils::filename_filter,
};

/// Used to manage download tasks
///
/// Cloning `DownloadManager` has minimal overhead, and the performance overhead is almost negligible.
/// You can safely clone and use it in multiple threads.
///
/// Specifically:
/// - `app` is of type `AppHandle`, according to the `Tauri` documentation, the overhead of cloning it is minimal.
/// - Other fields are wrapped in `Arc`, and the cloning operation of these fields only increases the reference count.
#[derive(Clone)]
pub struct DownloadManager {
    app: AppHandle,
    comic_sem: Arc<RwLock<Arc<Semaphore>>>,
    img_sem: Arc<RwLock<Arc<Semaphore>>>,
    byte_per_sec: Arc<AtomicU64>,
    download_tasks: Arc<RwLock<HashMap<i32, DownloadTask>>>,
    queue_file: Option<PathBuf>,
    persist_lock: Arc<parking_lot::Mutex<()>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RestoredDownloadTask {
    pub state: DownloadTaskState,
    pub comic: Comic,
    pub downloaded_img_count: u32,
    pub total_img_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedDownloadTask {
    comic: Comic,
    state: DownloadTaskState,
    total_img_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum DownloadTaskState {
    Pending,
    Downloading,
    Paused,
    Cancelled,
    Completed,
    Failed,
}

impl DownloadManager {
    pub fn new(app: &AppHandle) -> Self {
        let (comic_concurrency, img_concurrency, download_format) = {
            let config = app.state::<RwLock<Config>>();
            let config = config.read();
            (
                config.comic_concurrency.clamp(1, 6),
                config.img_concurrency.clamp(2, 24),
                config.download_format,
            )
        };

        let queue_file = app
            .path()
            .app_data_dir()
            .ok()
            .map(|dir| dir.join("download_queue.json"));

        let manager = DownloadManager {
            app: app.clone(),
            comic_sem: Arc::new(RwLock::new(Arc::new(Semaphore::new(comic_concurrency)))),
            img_sem: Arc::new(RwLock::new(Arc::new(Semaphore::new(img_concurrency)))),
            byte_per_sec: Arc::new(AtomicU64::new(0)),
            download_tasks: Arc::new(RwLock::new(HashMap::new())),
            queue_file,
            persist_lock: Arc::new(parking_lot::Mutex::new(())),
        };

        manager.restore_persisted_tasks(download_format);
        tauri::async_runtime::spawn(manager.clone().emit_download_speed_loop());

        manager
    }

    #[allow(clippy::cast_possible_truncation)]
    fn restore_persisted_tasks(&self, download_format: DownloadFormat) {
        let Some(ref queue_file) = self.queue_file else {
            return;
        };
        if !queue_file.exists() {
            return;
        }
        let Ok(content) = std::fs::read_to_string(queue_file) else {
            return;
        };
        let Ok(persisted) = serde_json::from_str::<Vec<PersistedDownloadTask>>(&content) else {
            tracing::warn!("Failed to parse download queue file `{}`", queue_file.display());
            return;
        };

        let ext = download_format.to_extension();
        let mut restored_count = 0usize;

        for item in persisted {
            if matches!(
                item.state,
                DownloadTaskState::Completed | DownloadTaskState::Cancelled
            ) {
                continue;
            }
            let mut comic = item.comic;
            if comic.comic_download_dir.is_none() {
                if comic.update_dir_name_fields_by_fmt(&self.app).is_err() {
                    continue;
                }
            }

            let existing_count = comic
                .get_temp_download_dir()
                .ok()
                .and_then(|dir| std::fs::read_dir(dir).ok())
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .filter(|entry| {
                            entry
                                .path()
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|e| e.eq_ignore_ascii_case(ext))
                                .unwrap_or(false)
                        })
                        .count() as u32
                })
                .unwrap_or(0);

            let total_count = if item.total_img_count > 0 {
                item.total_img_count
            } else {
                comic.files.len() as u32
            };
            let initial_state = if item.state == DownloadTaskState::Failed {
                DownloadTaskState::Failed
            } else {
                DownloadTaskState::Paused
            };

            let id = comic.id;
            let task = DownloadTask::new_with_manager(
                self.app.clone(),
                self.clone(),
                comic,
                initial_state,
                existing_count.min(total_count),
                total_count,
                download_format,
            );

            if initial_state == DownloadTaskState::Paused {
                tauri::async_runtime::spawn(task.clone().process(false));
            }
            self.download_tasks.write().insert(id, task);
            restored_count += 1;
        }

        if restored_count > 0 {
            tracing::info!(restored_count, "Restored uncompleted download tasks from queue");
        }
    }

    pub fn persist_queue(&self) {
        let Some(ref queue_file) = self.queue_file else {
            return;
        };
        let _guard = self.persist_lock.lock();
        let items: Vec<PersistedDownloadTask> = {
            let tasks = self.download_tasks.read();
            tasks
                .values()
                .filter_map(|task| {
                    let state = *task.state_sender.borrow();
                    if matches!(
                        state,
                        DownloadTaskState::Completed | DownloadTaskState::Cancelled
                    ) {
                        return None;
                    }
                    let total = task.total_img_count.load(Ordering::Relaxed);
                    Some(PersistedDownloadTask {
                        comic: task.comic.as_ref().clone(),
                        state,
                        total_img_count: if total > 0 {
                            total
                        } else {
                            #[allow(clippy::cast_possible_truncation)]
                            {
                                task.comic.files.len() as u32
                            }
                        },
                    })
                })
                .collect()
        };

        if let Some(parent) = queue_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(json) = serde_json::to_string_pretty(&items) else {
            return;
        };
        let tmp_path = queue_file.with_extension("json.tmp");
        if std::fs::write(&tmp_path, json).is_ok() {
            if let Err(err) = std::fs::rename(&tmp_path, queue_file) {
                tracing::warn!("Failed to replace download queue file: {err}");
            }
        }
    }

    pub fn get_uncompleted_tasks(&self) -> Vec<RestoredDownloadTask> {
        let tasks = self.download_tasks.read();
        tasks
            .values()
            .filter_map(|task| {
                let state = *task.state_sender.borrow();
                if matches!(
                    state,
                    DownloadTaskState::Completed | DownloadTaskState::Cancelled
                ) {
                    return None;
                }
                let total = task.total_img_count.load(Ordering::Relaxed);
                Some(RestoredDownloadTask {
                    state,
                    comic: task.comic.as_ref().clone(),
                    downloaded_img_count: task.downloaded_img_count.load(Ordering::Relaxed),
                    total_img_count: if total > 0 {
                        total
                    } else {
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            task.comic.files.len() as u32
                        }
                    },
                })
            })
            .collect()
    }

    pub fn reload_concurrency(&self, comic_concurrency: usize, img_concurrency: usize) {
        let comic_concurrency = comic_concurrency.clamp(1, 6);
        let img_concurrency = img_concurrency.clamp(2, 24);
        *self.comic_sem.write() = Arc::new(Semaphore::new(comic_concurrency));
        *self.img_sem.write() = Arc::new(Semaphore::new(img_concurrency));
        tracing::info!(
            comic_concurrency,
            img_concurrency,
            "Reloaded download concurrency limits"
        );
    }

    pub fn create_download_task(&self, comic: Comic) -> anyhow::Result<()> {
        use DownloadTaskState::{Downloading, Paused, Pending};
        let id = comic.id;
        {
            let mut tasks = self.download_tasks.write();
            if let Some(task) = tasks.get(&id) {
                // If the task already exists and the state is `Pending`, `Downloading`, or `Paused`, a new task will not be created
                let state = *task.state_sender.borrow();
                if matches!(state, Pending | Downloading | Paused) {
                    return Ok(());
                }
            }
            let task = DownloadTask::new(self.app.clone(), comic)
                .context(format!("Failed to create download task with id `{id}`",))?;
            tauri::async_runtime::spawn(task.clone().process(true));
            tasks.insert(id, task);
        }
        self.persist_queue();
        Ok(())
    }

    pub fn pause_download_task(&self, id: i32) -> anyhow::Result<()> {
        {
            let tasks = self.download_tasks.read();
            let Some(task) = tasks.get(&id) else {
                return Err(anyhow!("Can't find download task with id `{id}`"));
            };
            task.set_state(DownloadTaskState::Paused);
        }
        self.persist_queue();
        Ok(())
    }

    pub fn resume_download_task(&self, id: i32) -> anyhow::Result<()> {
        use DownloadTaskState::{Cancelled, Completed, Failed, Pending};
        let comic = {
            let tasks = self.download_tasks.read();
            let Some(task) = tasks.get(&id) else {
                return Err(anyhow!("Can't find download task with id `{id}`"));
            };
            let task_state = *task.state_sender.borrow();

            if matches!(task_state, Failed | Cancelled | Completed) {
                // If the task state is `Failed`, `Cancelled`, or `Completed`, get the comic to recreate the download task
                Some(task.comic.as_ref().clone())
            } else {
                task.set_state(Pending);
                None
            }
        };
        // If comic is not None, recreate the download task
        if let Some(comic) = comic {
            self.create_download_task(comic)
                .context(format!("Failed to recreate download task with id `{id}`"))?;
        } else {
            self.persist_queue();
        }
        Ok(())
    }

    pub fn cancel_download_task(&self, id: i32) -> anyhow::Result<()> {
        {
            let tasks = self.download_tasks.read();
            let Some(task) = tasks.get(&id) else {
                return Err(anyhow!("Can't find download task with id `{id}`"));
            };
            task.set_state(DownloadTaskState::Cancelled);
        }
        self.persist_queue();
        Ok(())
    }

    #[allow(clippy::cast_precision_loss)]
    async fn emit_download_speed_loop(self) {
        let mut interval = tokio::time::interval(Duration::from_secs(1));

        loop {
            interval.tick().await;
            let byte_per_sec = self.byte_per_sec.swap(0, Ordering::Relaxed);
            let mega_byte_per_sec = byte_per_sec as f64 / 1024.0 / 1024.0;
            let speed = format!("{mega_byte_per_sec:.2} MB/s");

            let _ = DownloadSpeedEvent { speed }.emit(&self.app);
        }
    }
}

#[derive(Clone)]
struct DownloadTask {
    app: AppHandle,
    download_manager: DownloadManager,
    comic: Arc<Comic>,
    state_sender: watch::Sender<DownloadTaskState>,
    downloaded_img_count: Arc<AtomicU32>,
    total_img_count: Arc<AtomicU32>,
    download_format: DownloadFormat,
}

impl DownloadTask {
    pub fn new(app: AppHandle, mut comic: Comic) -> anyhow::Result<Self> {
        comic.update_dir_name_fields_by_fmt(&app).context(format!(
            "Failed to update directory name fields by fmt of `{}`",
            comic.title
        ))?;

        let download_manager = app.state::<DownloadManager>().inner().clone();
        let download_format = app.state::<RwLock<Config>>().read().download_format;
        #[allow(clippy::cast_possible_truncation)]
        let total = comic.files.len() as u32;

        Ok(Self::new_with_manager(
            app,
            download_manager,
            comic,
            DownloadTaskState::Pending,
            0,
            total,
            download_format,
        ))
    }

    fn new_with_manager(
        app: AppHandle,
        download_manager: DownloadManager,
        comic: Comic,
        initial_state: DownloadTaskState,
        downloaded_img_count: u32,
        total_img_count: u32,
        download_format: DownloadFormat,
    ) -> Self {
        let (state_sender, _) = watch::channel(initial_state);

        Self {
            app,
            download_manager,
            comic: Arc::new(comic),
            state_sender,
            downloaded_img_count: Arc::new(AtomicU32::new(downloaded_img_count)),
            total_img_count: Arc::new(AtomicU32::new(total_img_count)),
            download_format,
        }
    }

    async fn process(self, emit_create: bool) {
        if emit_create {
            self.emit_download_task_create_event();
        }

        let download_comic_task = self.download_comic();
        tokio::pin!(download_comic_task);

        let mut state_receiver = self.state_sender.subscribe();
        state_receiver.mark_changed();
        let mut permit = None;
        loop {
            let state_is_downloading = *state_receiver.borrow() == DownloadTaskState::Downloading;
            let state_is_pending = *state_receiver.borrow() == DownloadTaskState::Pending;
            tokio::select! {
                () = &mut download_comic_task, if state_is_downloading && permit.is_some() => break,
                control_flow = self.acquire_comic_permit(&mut permit), if state_is_pending => {
                    match control_flow {
                        ControlFlow::Continue(()) => continue,
                        ControlFlow::Break(()) => break,
                    }
                },
                _ = state_receiver.changed() => {
                    match self.handle_state_change(&mut permit, &mut state_receiver) {
                        ControlFlow::Continue(()) => continue,
                        ControlFlow::Break(()) => break,
                    }
                }
            }
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    async fn download_comic(&self) {
        let id = self.comic.id;
        let comic_title = &self.comic.title;
        // Get the url of each image of this comic
        let Some(img_urls) = self.get_img_urls().await else {
            return;
        };
        // the total number of images that need to be downloaded
        self.total_img_count
            .store(img_urls.len() as u32, Ordering::Relaxed);
        // create temporary download directory
        let Some(temp_download_dir) = self.create_temp_download_dir() else {
            return;
        };
        // get the download format from the config
        let download_format = self.app.state::<RwLock<Config>>().read().download_format;
        // image download paths
        let save_paths: Vec<PathBuf> = img_urls
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let extension = download_format.to_extension();
                temp_download_dir.join(format!("{:04}.{extension}", i + 1))
            })
            .collect();
        // delete files in the temporary download directory that do not match `config.download_format`
        if let Err(err) = self.clean_temp_download_dir(&temp_download_dir, &save_paths) {
            let err_title =
                format!("Failed to clean temporary download directory of `{comic_title}`");
            let string_chain = err.to_string_chain();
            tracing::error!(err_title, message = string_chain);

            self.set_state(DownloadTaskState::Failed);
            self.emit_download_task_update_event();

            return;
        }

        // Reset counter so already-downloaded files in temp dir are counted exactly once
        // as each DownloadImgTask checks `save_path.exists()`.
        self.downloaded_img_count.store(0, Ordering::Relaxed);

        let mut join_set = JoinSet::new();
        // create download tasks one by one
        for (i, url) in img_urls.into_iter().enumerate() {
            let url = url.clone();
            let temp_download_dir = temp_download_dir.clone();
            let download_img_task = DownloadImgTask::new(self, url, temp_download_dir, i);
            // create download task
            join_set.spawn(download_img_task.process());
        }
        // wait for all download tasks to complete
        join_set.join_all().await;
        if *self.state_sender.borrow() == DownloadTaskState::Cancelled {
            return;
        }
        tracing::trace!(id, comic_title, "All images downloaded");
        // check if all images of this comic are downloaded successfully
        let downloaded_img_count = self.downloaded_img_count.load(Ordering::Relaxed);
        let total_img_count = self.total_img_count.load(Ordering::Relaxed);
        if downloaded_img_count != total_img_count {
            // not all images of this comic are downloaded successfully
            let err_title = format!("`{comic_title}` download incomplete");
            let err_msg = format!(
                "There are `{total_img_count}` images in total, but only `{downloaded_img_count}` images are downloaded"
            );
            tracing::error!(err_title, message = err_msg);

            self.set_state(DownloadTaskState::Failed);
            self.download_manager.persist_queue();
            self.emit_download_task_update_event();

            return;
        }
        // all images of this comic are downloaded successfully, pack directly into `{id} <name>.cbz` on a blocking thread
        let comic_for_pack = self.comic.clone();
        let temp_dir_for_pack = temp_download_dir.clone();
        let pack_result = tokio::task::spawn_blocking(move || {
            pack_to_cbz_blocking(&comic_for_pack, &temp_dir_for_pack)
        })
        .await
        .context("CBZ packing task panicked")
        .and_then(|res| res);

        if let Err(err) = pack_result {
            let err_title = format!("Failed to pack CBZ for `{comic_title}`");
            let string_chain = err.to_string_chain();
            tracing::error!(err_title, message = string_chain);

            self.set_state(DownloadTaskState::Failed);
            self.download_manager.persist_queue();
            self.emit_download_task_update_event();

            return;
        }
        if let Err(err) = self.app.state::<DownloadHistory>().upsert(&self.comic) {
            tracing::warn!("Failed to record download history for `{comic_title}`: {err}");
        }
        tracing::info!(id, comic_title, "Comic downloaded and packed to CBZ successfully");

        self.set_state(DownloadTaskState::Completed);
        self.download_manager.persist_queue();
        self.emit_download_task_update_event();
    }

    async fn get_img_urls(&self) -> Option<Vec<String>> {
        let id = self.comic.id;
        let comic_title = &self.comic.title;

        let get_img_urls_task = self.comic.files.iter().map(|file| {
            let ext = match self.download_format {
                DownloadFormat::Webp => Ext::Webp,
                DownloadFormat::Avif => Ext::Avif,
            };
            image_url_from_image(id, file, ext)
        });
        let img_urls = match futures::future::try_join_all(get_img_urls_task).await {
            Ok(img_urls) => img_urls,
            Err(err) => {
                let err_title = format!("Failed to get image urls of `{comic_title}`");
                let string_chain = err.to_string_chain();
                tracing::error!(err_title, message = string_chain);
                return None;
            }
        };
        Some(img_urls)
    }

    fn create_temp_download_dir(&self) -> Option<PathBuf> {
        let id = self.comic.id;
        let comic_title = &self.comic.title;

        let temp_download_dir = match self.comic.get_temp_download_dir() {
            Ok(temp_download_dir) => temp_download_dir,
            Err(err) => {
                let err_title = format!("Failed to get temp download directory of `{comic_title}`");
                let string_chain = err.to_string_chain();
                tracing::error!(err_title, message = string_chain);

                self.set_state(DownloadTaskState::Failed);
                self.emit_download_task_update_event();

                return None;
            }
        };

        if let Err(err) = std::fs::create_dir_all(&temp_download_dir).map_err(anyhow::Error::from) {
            let err_title = format!(
                "Failed to create directory of `{comic_title}`: `{}`",
                temp_download_dir.display()
            );
            let string_chain = err.to_string_chain();
            tracing::error!(err_title, message = string_chain);

            self.set_state(DownloadTaskState::Failed);
            self.emit_download_task_update_event();

            return None;
        }

        tracing::trace!(
            id,
            comic_title,
            "Create temporary download directory `{}` successfully",
            temp_download_dir.display()
        );

        Some(temp_download_dir)
    }

    /// Delete files in the temporary download directory that do not match `config.download_format`
    fn clean_temp_download_dir(
        &self,
        temp_download_dir: &Path,
        save_paths: &[PathBuf],
    ) -> anyhow::Result<()> {
        let id = self.comic.id;
        let comic_title = &self.comic.title;

        let entries = std::fs::read_dir(temp_download_dir).context(format!(
            "Failed to read temporary download directory `{}`",
            temp_download_dir.display()
        ))?;

        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            if !save_paths.contains(&path) {
                std::fs::remove_file(&path)
                    .context(format!("Failed to delete file `{}`", path.display()))?;
            }
        }

        tracing::trace!(
            id,
            comic_title,
            "Clean temporary download directory `{}` successfully",
            temp_download_dir.display()
        );

        Ok(())
    }

    async fn acquire_comic_permit(
        &self,
        permit: &mut Option<OwnedSemaphorePermit>,
    ) -> ControlFlow<()> {
        let id = self.comic.id;
        let comic_title = &self.comic.title;

        tracing::debug!(id, comic_title, "Comic is pending");

        self.emit_download_task_update_event();

        *permit = match permit.take() {
            // If there is a permit, use it directly
            Some(permit) => Some(permit),
            // If there is no permit, get the permit
            None => {
                let sem = self.download_manager.comic_sem.read().clone();
                match sem.acquire_owned().await.map_err(anyhow::Error::from) {
                    Ok(permit) => Some(permit),
                    Err(err) => {
                        let err_title = format!(
                            "Failed to get the permit to download the comic `{comic_title}`"
                        );
                        let string_chain = err.to_string_chain();
                        tracing::error!(err_title, message = string_chain);

                        self.set_state(DownloadTaskState::Failed);
                        self.emit_download_task_update_event();

                        return ControlFlow::Break(());
                    }
                }
            }
        };
        // If the current task state is not `Pending`, the task state will not be set to `Downloading`
        if *self.state_sender.borrow() != DownloadTaskState::Pending {
            return ControlFlow::Continue(());
        }
        // Set the task state to `Downloading`
        if let Err(err) = self
            .state_sender
            .send(DownloadTaskState::Downloading)
            .map_err(anyhow::Error::from)
        {
            let err_title = format!("Failed to send state `Downloading` to `{comic_title}`");
            let string_chain = err.to_string_chain();
            tracing::error!(err_title, message = string_chain);
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    }

    fn handle_state_change(
        &self,
        permit: &mut Option<OwnedSemaphorePermit>,
        state_receiver: &mut watch::Receiver<DownloadTaskState>,
    ) -> ControlFlow<()> {
        let id = self.comic.id;
        let comic_title = &self.comic.title;

        self.emit_download_task_update_event();
        let state = *state_receiver.borrow();
        match state {
            DownloadTaskState::Paused => {
                tracing::debug!(id, comic_title, "Comic is paused");
                if let Some(permit) = permit.take() {
                    drop(permit);
                }
                ControlFlow::Continue(())
            }
            DownloadTaskState::Cancelled => {
                tracing::debug!(id, comic_title, "Comic is cancelled");
                if let Ok(temp_dir) = self.comic.get_temp_download_dir() {
                    let _ = std::fs::remove_dir_all(temp_dir);
                }
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        }
    }

    fn set_state(&self, state: DownloadTaskState) {
        let comic_title = &self.comic.title;
        if let Err(err) = self.state_sender.send(state).map_err(anyhow::Error::from) {
            let err_title = format!("Failed to send state `{state:?}` to `{comic_title}`");
            let string_chain = err.to_string_chain();
            tracing::error!(err_title, message = string_chain);
        }
    }

    fn emit_download_task_update_event(&self) {
        let _ = DownloadTaskEvent::Update {
            comic_id: self.comic.id,
            state: *self.state_sender.borrow(),
            downloaded_img_count: self.downloaded_img_count.load(Ordering::Relaxed),
            total_img_count: self.total_img_count.load(Ordering::Relaxed),
        }
        .emit(&self.app);
    }

    fn emit_download_task_create_event(&self) {
        let _ = DownloadTaskEvent::Create {
            state: *self.state_sender.borrow(),
            comic: Box::new(self.comic.as_ref().clone()),
            downloaded_img_count: self.downloaded_img_count.load(Ordering::Relaxed),
            total_img_count: self.total_img_count.load(Ordering::Relaxed),
        }
        .emit(&self.app);
    }

}

/// Pack downloaded temp images and `ComicInfo.xml` into a `.cbz` archive (Stored, streamed),
/// then remove the temporary image directory so only the `.cbz` file remains.
fn pack_to_cbz_blocking(comic: &Comic, temp_download_dir: &Path) -> anyhow::Result<()> {
    let comic_title = &comic.title;
    let cbz_path = comic
        .comic_download_dir
        .clone()
        .context("`comic_download_dir` is None")?;

    let parent = cbz_path.parent().context(format!(
        "Failed to get parent directory of `{}`",
        cbz_path.display()
    ))?;
    std::fs::create_dir_all(parent).context(format!(
        "Failed to create directory `{}`",
        parent.display()
    ))?;

    let packing_path = parent.join(format!(".packing-{}.cbz", comic.id));

    let pack_result = (|| -> anyhow::Result<()> {
        let zip_file = std::fs::File::create(&packing_path).context(format!(
            "Failed to create `{}`",
            packing_path.display()
        ))?;
        let mut zip_writer = ZipWriter::new(zip_file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

        let cfg = yaserde::ser::Config {
            perform_indent: true,
            ..Default::default()
        };
        let comic_info = ComicInfo::from(comic.clone());
        let comic_info_xml =
            yaserde::ser::to_string_with_config(&comic_info, &cfg).map_err(|err_msg| {
                anyhow!("`{comic_title}` failed to serialize `ComicInfo.xml`: {err_msg}")
            })?;

        zip_writer
            .start_file("ComicInfo.xml", options)
            .context("Failed to start `ComicInfo.xml` entry in CBZ")?;
        zip_writer
            .write_all(comic_info_xml.as_bytes())
            .context("Failed to write `ComicInfo.xml` into CBZ")?;

        let mut image_paths: Vec<PathBuf> = std::fs::read_dir(temp_download_dir)
            .context(format!(
                "Failed to read temp download directory `{}`",
                temp_download_dir.display()
            ))?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect();

        image_paths.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

        for img_path in image_paths {
            let file_name = img_path
                .file_name()
                .and_then(|n| n.to_str())
                .context(format!("Invalid file name `{}`", img_path.display()))?;
            zip_writer
                .start_file(file_name, options)
                .context(format!("Failed to add `{file_name}` to CBZ"))?;
            let mut file = std::fs::File::open(&img_path)
                .context(format!("Failed to open `{}`", img_path.display()))?;
            std::io::copy(&mut file, &mut zip_writer)
                .context(format!("Failed to copy `{file_name}` into CBZ"))?;
        }

        zip_writer
            .finish()
            .context("Failed to finalize CBZ archive")?;
        Ok(())
    })();

    if let Err(err) = pack_result {
        let _ = std::fs::remove_file(&packing_path);
        return Err(err);
    }

    if cbz_path.exists() {
        std::fs::remove_file(&cbz_path)
            .context(format!("Failed to remove existing `{}`", cbz_path.display()))?;
    }

    std::fs::rename(&packing_path, &cbz_path).context(format!(
        "Failed to rename `{}` to `{}`",
        packing_path.display(),
        cbz_path.display()
    ))?;

    if let Err(err) = std::fs::remove_dir_all(temp_download_dir) {
        tracing::warn!(
            "Failed to remove temp download directory `{}` after packing CBZ: {err}",
            temp_download_dir.display()
        );
    }

    Ok(())
}

#[derive(Clone)]
struct DownloadImgTask {
    app: AppHandle,
    download_manager: DownloadManager,
    download_task: DownloadTask,
    url: String,
    temp_download_dir: PathBuf,
    index: usize,
}

impl DownloadImgTask {
    pub fn new(
        download_task: &DownloadTask,
        url: String,
        temp_download_dir: PathBuf,
        index: usize,
    ) -> Self {
        Self {
            app: download_task.app.clone(),
            download_manager: download_task.download_manager.clone(),
            download_task: download_task.clone(),
            url,
            temp_download_dir,
            index,
        }
    }

    async fn process(self) {
        let download_img_task = self.download_img();
        tokio::pin!(download_img_task);

        let mut state_receiver = self.download_task.state_sender.subscribe();
        state_receiver.mark_changed();
        let mut permit = None;

        loop {
            let state_is_downloading = *state_receiver.borrow() == DownloadTaskState::Downloading;
            tokio::select! {
                () = &mut download_img_task, if state_is_downloading && permit.is_some() => break,
                control_flow = self.acquire_img_permit(&mut permit), if state_is_downloading && permit.is_none() => {
                    match control_flow {
                        ControlFlow::Continue(()) => continue,
                        ControlFlow::Break(()) => break,
                    }
                },
                _ = state_receiver.changed() => {
                    match self.handle_state_change(&mut permit, &mut state_receiver) {
                        ControlFlow::Continue(()) => continue,
                        ControlFlow::Break(()) => break,
                    }
                }
            }
        }
    }

    async fn download_img(&self) {
        let url = &self.url;
        let id = self.download_task.comic.id;
        let comic_title = &self.download_task.comic.title;

        tracing::trace!(id, comic_title, url, "Start downloading images");

        let extension = self.download_task.download_format.to_extension();
        let save_path = self
            .temp_download_dir
            .join(format!("{:04}.{extension}", self.index + 1));
        if save_path.exists() {
            // If the image already exists, skip it
            self.download_task
                .downloaded_img_count
                .fetch_add(1, Ordering::Relaxed);

            self.download_task.emit_download_task_update_event();

            tracing::trace!(id, comic_title, url, "Image already exists, skip download");
            return;
        }
        // download image
        let img_data = match self.hitomi_client().get_img_data(url).await {
            Ok(img_data) => img_data,
            Err(err) => {
                let err_title = format!("Failed to download image `{url}`");
                let string_chain = err.to_string_chain();
                tracing::error!(err_title, message = string_chain);
                return;
            }
        };

        tracing::trace!(id, comic_title, url, "Image downloaded to memory");
        // save image asynchronously so Tokio worker threads stay responsive
        if let Err(err) = tokio::fs::write(&save_path, &img_data)
            .await
            .map_err(anyhow::Error::from)
        {
            let err_title = format!("Failed to save image `{}`", save_path.display());
            let string_chain = err.to_string_chain();
            tracing::error!(err_title, message = string_chain);
            return;
        }

        tracing::trace!(
            id,
            url,
            comic_title,
            "Image successfully saved to `{}`",
            save_path.display()
        );
        // Record the number of bytes downloaded
        self.download_manager
            .byte_per_sec
            .fetch_add(img_data.len() as u64, Ordering::Relaxed);

        self.download_task
            .downloaded_img_count
            .fetch_add(1, Ordering::Relaxed);

        self.download_task.emit_download_task_update_event();
    }

    async fn acquire_img_permit(
        &self,
        permit: &mut Option<OwnedSemaphorePermit>,
    ) -> ControlFlow<()> {
        let url = &self.url;
        let id = self.download_task.comic.id;
        let comic_title = &self.download_task.comic.title;

        tracing::trace!(id, comic_title, url, "Image is pending");

        *permit = match permit.take() {
            // If there is a permit, use it directly
            Some(permit) => Some(permit),
            // If there is no permit, get the permit
            None => {
                let sem = self.download_manager.img_sem.read().clone();
                match sem.acquire_owned().await.map_err(anyhow::Error::from) {
                    Ok(permit) => Some(permit),
                    Err(err) => {
                        let err_title = format!(
                            "Failed to get the permit to download the image `{comic_title}`"
                        );
                        let string_chain = err.to_string_chain();
                        tracing::error!(err_title, message = string_chain);
                        return ControlFlow::Break(());
                    }
                }
            }
        };
        ControlFlow::Continue(())
    }

    fn handle_state_change(
        &self,
        permit: &mut Option<OwnedSemaphorePermit>,
        state_receiver: &mut watch::Receiver<DownloadTaskState>,
    ) -> ControlFlow<()> {
        let url = &self.url;
        let id = self.download_task.comic.id;
        let comic_title = &self.download_task.comic.title;

        let state = *state_receiver.borrow();
        match state {
            DownloadTaskState::Paused => {
                tracing::trace!(id, comic_title, url, "Image is paused");
                if let Some(permit) = permit.take() {
                    drop(permit);
                }
                ControlFlow::Continue(())
            }
            DownloadTaskState::Cancelled => {
                tracing::trace!(id, comic_title, url, "Image is cancelled");
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        }
    }

    fn hitomi_client(&self) -> HitomiClient {
        self.app.state::<HitomiClient>().inner().clone()
    }
}

#[derive(Default, Debug, PartialEq, Clone, Serialize, Deserialize, Type)]
pub struct DirFmtParams {
    id: i32,
    title: String,
    language: String,
    language_localname: String,
    #[serde(rename = "type")]
    type_field: String,
    artists: String,
}

impl Comic {
    /// Update the `comic_download_dir` fields based on the fmt
    fn update_dir_name_fields_by_fmt(&mut self, app: &AppHandle) -> anyhow::Result<()> {
        let comic_title = &self.title;

        let fmt_params = DirFmtParams {
            id: self.id,
            title: self.title.clone(),
            language: self.language.clone(),
            language_localname: self.language_localname.clone(),
            type_field: self.type_field.clone(),
            artists: self.artists.join(", "),
        };
        let comic_download_dir = Comic::get_comic_download_dir_by_fmt(app, &fmt_params).context(
            format!("Failed to get download directory by fmt of `{comic_title}`"),
        )?;
        self.comic_download_dir = Some(comic_download_dir);

        Ok(())
    }

    fn get_comic_download_dir_by_fmt(
        app: &AppHandle,
        fmt_params: &DirFmtParams,
    ) -> anyhow::Result<PathBuf> {
        use strfmt::strfmt;

        let json_value = serde_json::to_value(fmt_params)
            .context("Failed to convert DirFmtParams to serde_json::Value")?;

        let json_map = json_value
            .as_object()
            .context("DirFmtParams is not a JSON object")?;

        let vars: HashMap<String, String> = json_map
            .into_iter()
            .map(|(k, v)| {
                let key = k.clone();
                let value = match v {
                    serde_json::Value::String(s) => s.clone(),
                    _ => v.to_string(),
                };
                (key, value)
            })
            .collect();

        let (download_dir, dir_fmt) = {
            let config = app.state::<RwLock<Config>>();
            let config = config.read();
            (config.download_dir.clone(), config.dir_fmt.clone())
        };

        let dir_fmt_parts: Vec<&str> = dir_fmt.split('/').collect();

        let mut dir_names = Vec::new();
        for fmt in dir_fmt_parts {
            let dir_name = strfmt(fmt, &vars).context("Failed to format directory name")?;
            let dir_name = filename_filter(&dir_name);
            if !dir_name.is_empty() {
                dir_names.push(dir_name);
            }
        }

        if dir_names.is_empty() {
            let fallback = filename_filter(&fmt_params.title);
            dir_names.push(if fallback.is_empty() {
                fmt_params.id.to_string()
            } else {
                fallback
            });
        }

        let mut base_name = dir_names.pop().unwrap();
        let id_prefix = format!("{{{}}}", fmt_params.id);
        if !base_name.starts_with(&id_prefix) {
            base_name = format!("{id_prefix} {base_name}");
        }
        if !base_name.to_lowercase().ends_with(".cbz") {
            base_name.push_str(".cbz");
        }

        // Join the formatted directory names and final `{id} <name>.cbz` file name
        let mut cbz_path = download_dir;
        for dir_name in dir_names {
            cbz_path = cbz_path.join(dir_name);
        }
        cbz_path = cbz_path.join(base_name);

        Ok(cbz_path)
    }
}
