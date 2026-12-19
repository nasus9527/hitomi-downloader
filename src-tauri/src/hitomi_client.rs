use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context};
use bytes::Bytes;
use parking_lot::RwLock;
use reqwest::{Client, StatusCode};
use reqwest_middleware::ClientWithMiddleware;
use reqwest_retry::{policies::ExponentialBackoff, Jitter, RetryTransientMiddleware};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{
    config::Config,
    extensions::AnyhowErrorToStringChain,
    hitomi::{self, GalleryFiles, Suggestion},
    types::{Comic, ProxyMode, SearchResult},
    utils::get_app_handle,
};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResp {
    pub ret: bool,
    pub html: String,
}

#[derive(Clone)]
pub struct HitomiClient {
    app: AppHandle,
    api_client: Arc<RwLock<ClientWithMiddleware>>,
    img_client: Arc<RwLock<ClientWithMiddleware>>,
    cover_client: Arc<RwLock<Client>>,
}

impl HitomiClient {
    pub fn new(app: AppHandle) -> Self {
        let api_client = create_api_client(&app);
        let api_client = Arc::new(RwLock::new(api_client));

        let img_client = create_img_client(&app);
        let img_client = Arc::new(RwLock::new(img_client));

        let cover_client = create_cover_client(&app);
        let cover_client = Arc::new(RwLock::new(cover_client));

        Self {
            app,
            api_client,
            img_client,
            cover_client,
        }
    }

    pub fn get_api_client() -> Arc<RwLock<ClientWithMiddleware>> {
        let app = get_app_handle();
        let hitomi_client = app.state::<HitomiClient>();
        hitomi_client.api_client.clone()
    }

    pub fn reload_client(&self) {
        let api_client = create_api_client(&self.app);
        *self.api_client.write() = api_client;

        let img_client = create_img_client(&self.app);
        *self.img_client.write() = img_client;

        let cover_client = create_cover_client(&self.app);
        *self.cover_client.write() = cover_client;
    }

    pub async fn search(
        &self,
        query: &str,
        page_num: usize,
        sort_by_popularity: bool,
    ) -> anyhow::Result<SearchResult> {
        let ids = hitomi::do_search(query.to_string(), sort_by_popularity).await?;

        let search_result = self.get_page(ids.into_iter().collect(), page_num).await?;

        Ok(search_result)
    }

    pub async fn get_page(&self, ids: Vec<i32>, page_num: usize) -> anyhow::Result<SearchResult> {
        const PAGE_SIZE: usize = 25;

        // Calculate total pages by ceiling division
        let total_page = ids.len().div_ceil(PAGE_SIZE);

        let get_gallery_info_tasks = ids
            .iter()
            .skip((page_num - 1) * PAGE_SIZE)
            .take(PAGE_SIZE)
            .map(|id| async move {
                hitomi::get_gallery_info(*id)
                    .await
                    .context(format!("Failed to get gallery info for `{id}`"))
            });
        let gallery_infos = futures::future::try_join_all(get_gallery_info_tasks).await?;

        let search_result =
            SearchResult::from_gallery_infos(&self.app, gallery_infos, page_num, total_page, ids)
                .await?;

        Ok(search_result)
    }

    pub async fn get_comic(&self, id: i32) -> anyhow::Result<Comic> {
        let gallery = hitomi::get_gallery_info(id)
            .await
            .context(format!("Failed to get gallery info for `{id}`"))?;

        let comic = Comic::from_gallery_info(&self.app, gallery).await?;
        Ok(comic)
    }

    pub async fn get_img_data(&self, url: &str) -> anyhow::Result<Bytes> {
        let request = self
            .img_client
            .read()
            .get(url)
            .header("referer", "https://hitomi.la/");
        let http_resp = request.send().await?;
        // check http response status code
        let status = http_resp.status();
        if status == StatusCode::SERVICE_UNAVAILABLE {
            return Err(anyhow!("Failed after multiple retries, try again later"));
        } else if status != StatusCode::OK {
            let body = http_resp.text().await?;
            return Err(anyhow!("Unexpected status code({status}): {body}"));
        }
        // get image data
        let img_data = http_resp.bytes().await?;
        Ok(img_data)
    }

    pub async fn get_search_suggestions(&self, query: &str) -> anyhow::Result<Vec<Suggestion>> {
        let suggestion = hitomi::get_suggestions_for_query(query).await?;
        Ok(suggestion)
    }

    pub async fn get_cover_data(&self, cover_url: &str) -> anyhow::Result<Bytes> {
        let client = self.cover_client.read().clone();
        let request = client.get(cover_url).header("referer", "https://hitomi.la/");
        let http_resp = request.send().await?;
        // check http response status code
        let status = http_resp.status();
        if status != StatusCode::OK {
            let body = http_resp.text().await?;
            return Err(anyhow!("Unexpected status code({status}): {body}"));
        }
        let cover_data = http_resp.bytes().await?;
        Ok(cover_data)
    }

    pub async fn get_preview_image_data(
        &self,
        gallery_id: i32,
        file: &GalleryFiles,
        thumbnail: bool,
    ) -> anyhow::Result<Bytes> {
        if thumbnail {
            let mut last_err: Option<anyhow::Error> = None;

            for dir in ["webpsmalltn", "webpbigtn"] {
                match hitomi::url_from_url_from_hash(
                    gallery_id,
                    file,
                    Some(dir),
                    Some("webp"),
                    Some("tn"),
                )
                .await
                {
                    Ok(url) => match self.get_cover_data(&url).await {
                        Ok(data) => return Ok(data),
                        Err(err) => {
                            tracing::debug!(
                                "Thumbnail fallback `{dir}` failed for gallery `{gallery_id}`: {err}"
                            );
                            last_err = Some(err);
                        }
                    },
                    Err(err) => {
                        last_err = Some(err);
                    }
                }
            }

            let full_url = hitomi::image_url_from_image(gallery_id, file, hitomi::Ext::Webp)
                .await
                .context("Failed to get fallback preview image url")?;
            return self
                .get_cover_data(&full_url)
                .await
                .or_else(|err| Err(last_err.unwrap_or(err)));
        }

        let webp_url = hitomi::image_url_from_image(gallery_id, file, hitomi::Ext::Webp)
            .await
            .context("Failed to get preview image url")?;
        match self.get_cover_data(&webp_url).await {
            Ok(data) => Ok(data),
            Err(webp_err) => {
                if file.hasavif != 0 {
                    let avif_url =
                        hitomi::image_url_from_image(gallery_id, file, hitomi::Ext::Avif)
                            .await
                            .context("Failed to get avif preview image url")?;
                    self.get_cover_data(&avif_url).await
                } else {
                    Err(webp_err)
                }
            }
        }
    }

    pub async fn fetch_tag_translation_db(&self) -> anyhow::Result<String> {
        const URLS: [&str; 3] = [
            "https://github.com/EhTagTranslation/Database/releases/latest/download/db.text.json",
            "https://ghp.ci/https://github.com/EhTagTranslation/Database/releases/latest/download/db.text.json",
            "https://hub.gitmirror.com/https://github.com/EhTagTranslation/Database/releases/latest/download/db.text.json",
        ];

        let client = self.cover_client.read().clone();
        let mut last_err: Option<anyhow::Error> = None;

        for url in URLS {
            let resp = match client.get(url).timeout(Duration::from_secs(20)).send().await {
                Ok(resp) => resp,
                Err(err) => {
                    tracing::warn!("Failed to request tag translation db from `{url}`: {err}");
                    last_err = Some(err.into());
                    continue;
                }
            };

            let status = resp.status();
            if status != StatusCode::OK {
                tracing::warn!(
                    "Unexpected status code `{status}` when fetching tag translation db from `{url}`"
                );
                last_err = Some(anyhow!("Unexpected status code ({status}) from `{url}`"));
                continue;
            }

            let body = match resp.text().await {
                Ok(body) => body,
                Err(err) => {
                    tracing::warn!("Failed to read tag translation db body from `{url}`: {err}");
                    last_err = Some(err.into());
                    continue;
                }
            };

            let is_valid = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("data").map(|d| d.is_array()))
                .unwrap_or(false);

            if is_valid {
                return Ok(body);
            }

            tracing::warn!("Invalid tag translation db format received from `{url}`");
            last_err = Some(anyhow!("Invalid tag translation db format from `{url}`"));
        }

        Err(last_err.unwrap_or_else(|| anyhow!("Failed to fetch tag translation db from all mirrors")))
    }
}

fn create_api_client(app: &AppHandle) -> ClientWithMiddleware {
    let retry_policy = ExponentialBackoff::builder()
        .base(1)
        .jitter(Jitter::Bounded)
        .build_with_total_retry_duration(Duration::from_secs(5));

    let client = reqwest::ClientBuilder::new()
        .set_proxy(app, "api_client")
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();

    reqwest_middleware::ClientBuilder::new(client)
        .with(RetryTransientMiddleware::new_with_policy(retry_policy))
        .build()
}

fn create_img_client(app: &AppHandle) -> ClientWithMiddleware {
    let retry_policy = ExponentialBackoff::builder()
        .base(2)
        .retry_bounds(Duration::from_millis(300), Duration::from_secs(5))
        .jitter(Jitter::Bounded)
        .build_with_max_retries(15);

    let client = reqwest::ClientBuilder::new()
        .set_proxy(app, "img_client")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .tcp_nodelay(true)
        .pool_max_idle_per_host(24)
        .build()
        .unwrap();

    reqwest_middleware::ClientBuilder::new(client)
        .with(RetryTransientMiddleware::new_with_policy(retry_policy))
        .build()
}

fn create_cover_client(app: &AppHandle) -> Client {
    reqwest::ClientBuilder::new()
        .set_proxy(app, "cover_client")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .tcp_nodelay(true)
        .pool_max_idle_per_host(16)
        .build()
        .unwrap()
}

trait ClientBuilderExt {
    fn set_proxy(self, app: &AppHandle, client_name: &str) -> Self;
}

impl ClientBuilderExt for reqwest::ClientBuilder {
    fn set_proxy(self, app: &AppHandle, client_name: &str) -> reqwest::ClientBuilder {
        let proxy_mode = app.state::<RwLock<Config>>().read().proxy_mode;
        match proxy_mode {
            ProxyMode::System => self,
            ProxyMode::NoProxy => self.no_proxy(),
            ProxyMode::Custom => {
                let config = app.state::<RwLock<Config>>();
                let config = config.read();
                let proxy_host = &config.proxy_host;
                let proxy_port = &config.proxy_port;
                let proxy_url = format!("http://{proxy_host}:{proxy_port}");

                match reqwest::Proxy::all(&proxy_url).map_err(anyhow::Error::from) {
                    Ok(proxy) => self.proxy(proxy),
                    Err(err) => {
                        let err_title =
                            format!("{client_name} failed to set proxy `{proxy_url}`, use system proxy instead");
                        let string_chain = err.to_string_chain();
                        tracing::error!(err_title, message = string_chain);
                        self
                    }
                }
            }
        }
    }
}
