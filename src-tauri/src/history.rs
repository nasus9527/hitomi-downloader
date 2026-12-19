use std::path::PathBuf;

use anyhow::Context;
use chrono::Local;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::types::Comic;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DownloadHistoryRecord {
    pub id: i32,
    pub title: String,
    pub artists: Vec<String>,
    #[serde(rename = "type")]
    pub type_field: String,
    pub language_localname: String,
    pub page_count: usize,
    pub cover_url: String,
    pub downloaded_at: String,
    pub cbz_path: Option<String>,
}

pub struct DownloadHistory {
    file_path: PathBuf,
    records: Mutex<Vec<DownloadHistoryRecord>>,
}

impl DownloadHistory {
    pub fn new(app: &AppHandle) -> anyhow::Result<Self> {
        let app_data_dir = app
            .path()
            .app_data_dir()
            .context("Failed to get app_data_dir for download history")?;
        let file_path = app_data_dir.join("download_history.json");

        let records = if file_path.exists() {
            match std::fs::read_to_string(&file_path) {
                Ok(content) => match serde_json::from_str::<Vec<DownloadHistoryRecord>>(&content) {
                    Ok(list) => list,
                    Err(err) => {
                        tracing::warn!(
                            "Failed to parse download history `{}`: {err}; starting empty",
                            file_path.display()
                        );
                        Vec::new()
                    }
                },
                Err(err) => {
                    tracing::warn!(
                        "Failed to read download history `{}`: {err}; starting empty",
                        file_path.display()
                    );
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        Ok(Self {
            file_path,
            records: Mutex::new(records),
        })
    }

    pub fn get_all(&self) -> Vec<DownloadHistoryRecord> {
        self.records.lock().clone()
    }

    pub fn contains_id(&self, id: i32) -> bool {
        self.records.lock().iter().any(|r| r.id == id)
    }

    pub fn get_existing_cbz_path(&self, id: i32) -> Option<PathBuf> {
        let records = self.records.lock();
        let record = records.iter().find(|r| r.id == id)?;
        let path_str = record.cbz_path.as_ref()?;
        let path = PathBuf::from(path_str);
        if path.exists() {
            Some(path)
        } else {
            None
        }
    }

    pub fn upsert(&self, comic: &Comic) -> anyhow::Result<DownloadHistoryRecord> {
        let record = DownloadHistoryRecord {
            id: comic.id,
            title: comic.title.clone(),
            artists: comic.artists.clone(),
            type_field: comic.type_field.clone(),
            language_localname: comic.language_localname.clone(),
            page_count: comic.files.len(),
            cover_url: comic.cover_url.clone(),
            downloaded_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            cbz_path: comic
                .comic_download_dir
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
        };

        let mut records = self.records.lock();
        records.retain(|r| r.id != comic.id);
        records.insert(0, record.clone());
        self.persist_locked(&records)?;
        Ok(record)
    }

    pub fn remove(&self, id: i32) -> anyhow::Result<()> {
        let mut records = self.records.lock();
        records.retain(|r| r.id != id);
        self.persist_locked(&records)
    }

    fn persist_locked(&self, records: &[DownloadHistoryRecord]) -> anyhow::Result<()> {
        if let Some(parent) = self.file_path.parent() {
            std::fs::create_dir_all(parent).context(format!(
                "Failed to create directory `{}`",
                parent.display()
            ))?;
        }

        let json = serde_json::to_string_pretty(records)
            .context("Failed to serialize download history")?;
        let tmp_path = self.file_path.with_extension("json.tmp");
        std::fs::write(&tmp_path, json).context(format!(
            "Failed to write temp download history `{}`",
            tmp_path.display()
        ))?;
        std::fs::rename(&tmp_path, &self.file_path).context(format!(
            "Failed to replace download history `{}`",
            self.file_path.display()
        ))?;
        Ok(())
    }
}
