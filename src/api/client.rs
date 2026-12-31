use crate::api::{
    error::{GameBananaError, Result},
    models::*,
};
use futures_util::{StreamExt, stream};
use reqwest::{Client, Response, StatusCode, Url, header};
use serde::de::DeserializeOwned;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    fs::File as TokioFile,
    io::{AsyncSeekExt, AsyncWriteExt},
    sync::Mutex,
};

const PARALLEL_DOWNLOAD_THRESHOLD: u64 = 8 * 1024 * 1024;
const PARALLEL_DOWNLOADS: usize = 5;
const DOWNLOAD_ATTEMPTS: u32 = 5;

#[derive(Clone, Debug)]
pub struct GameBananaConfig {
    pub base_url: String,
    pub game_id: u64,
    pub counts_url: String,
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub user_agent: String,
}

impl Default for GameBananaConfig {
    fn default() -> Self {
        Self {
            base_url: "https://gamebanana.com/apiv11".into(),
            game_id: 8694,
            counts_url: "https://api.gamebanana.com/Core/Item/Data".into(),
            connect_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(60),
            user_agent: "FunkinLauncher".into(),
        }
    }
}
fn endpoint(base: &str, suffix: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        suffix.trim_start_matches('/')
    )
}

#[derive(Clone, Debug)]
pub struct GameBananaClient {
    http: Client,
    config: Arc<GameBananaConfig>,
}
impl Default for GameBananaClient {
    fn default() -> Self {
        Self::new()
    }
}
impl GameBananaClient {
    pub fn new() -> Self {
        Self::with_config(GameBananaConfig::default()).unwrap_or_else(|_| Self {
            http: Client::new(),
            config: Arc::new(GameBananaConfig::default()),
        })
    }
    pub fn with_config(config: GameBananaConfig) -> Result<Self> {
        let http = Client::builder()
            .connect_timeout(config.connect_timeout)
            .read_timeout(config.request_timeout)
            .user_agent(&config.user_agent)
            .build()
            .map_err(GameBananaError::Network)?;
        Ok(Self {
            http,
            config: Arc::new(config),
        })
    }
    pub fn config(&self) -> &GameBananaConfig {
        &self.config
    }

    async fn get<T: DeserializeOwned>(&self, url: String, query: &[(&str, String)]) -> Result<T> {
        tracing::debug!(endpoint=%url, "GameBanana request");
        let mut parsed =
            Url::parse(&url).map_err(|e| GameBananaError::InvalidResponse(e.to_string()))?;
        parsed
            .query_pairs_mut()
            .extend_pairs(query.iter().map(|(key, value)| (*key, value.as_str())));
        let request = self.http.get(parsed).timeout(self.config.request_timeout);
        let response = request.send().await.map_err(|e| {
            if e.is_timeout() {
                GameBananaError::Timeout(e)
            } else {
                GameBananaError::Network(e)
            }
        })?;
        tracing::debug!(status=%response.status(), "GameBanana response");
        if !response.status().is_success() {
            return Err(GameBananaError::Http {
                status: response.status(),
            });
        }
        response.json().await.map_err(|e| {
            tracing::warn!(error=%e, "GameBanana JSON decode failed");
            GameBananaError::Json(e)
        })
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    pub async fn list_fnf_mods(&self, page: u32, sort: &str, name: &str) -> Result<SearchResponse> {
        let mut query = vec![
            ("_nPage", page.to_string()),
            ("_nPerpage", "24".into()),
            ("_sSort", sort.into()),
            ("_aFilters[Generic_Game]", self.config.game_id.to_string()),
        ];
        if !name.is_empty() {
            query.push(("_aFilters[Generic_Name]", format!("contains,{name}")));
        }
        self.get(endpoint(&self.config.base_url, "Mod/Index"), &query)
            .await
    }

    pub async fn download_counts(&self, ids: &[u64]) -> Result<Vec<(u64, u64)>> {
        let mut query = Vec::with_capacity(ids.len() * 3);
        for id in ids {
            query.push(("itemtype[]", "Mod".to_string()));
            query.push(("itemid[]", id.to_string()));
            query.push(("fields[]", "downloads".to_string()));
        }
        let rows: Vec<serde_json::Value> = self.get(self.config.counts_url.clone(), &query).await?;
        Ok(ids
            .iter()
            .zip(rows)
            .filter_map(|(id, row)| Some((*id, row.get(0)?.as_u64()?)))
            .collect())
    }

    pub async fn get_mod(&self, id: u64) -> Result<Mod> {
        self.get(
            endpoint(&self.config.base_url, &format!("Mod/{id}/ProfilePage")),
            &[],
        )
        .await
    }

    pub async fn get_mod_data(&self, id: u64) -> Result<Mod> {
        self.get(
            endpoint(&self.config.base_url, &format!("Mod/{id}/Data")),
            &[],
        )
        .await
    }

    pub async fn get_mod_categories(&self) -> Result<Vec<Category>> {
        self.get(endpoint(&self.config.base_url, "ModCategory/Index"), &[])
            .await
    }

    pub async fn get_subcategories(&self, id: u64) -> Result<Vec<Category>> {
        self.get(
            endpoint(
                &self.config.base_url,
                &format!("ModCategory/{id}/SubCategories"),
            ),
            &[],
        )
        .await
    }

    pub async fn list_category_mods(&self, id: u64, page: u32) -> Result<SearchResponse> {
        self.get(
            endpoint(&self.config.base_url, &format!("Mod/ByCategory/{id}")),
            &[("_nPage", page.to_string())],
        )
        .await
    }

    pub async fn get_mod_files(&self, id: u64) -> Result<Vec<File>> {
        self.get(
            endpoint(&self.config.base_url, &format!("Mod/{id}/Files")),
            &[],
        )
        .await
    }

    pub async fn download_file<F>(
        &self,
        url: &str,
        destination: impl AsRef<Path>,
        progress: F,
    ) -> Result<u64>
    where
        F: FnMut(u64, Option<u64>) -> bool + Send,
    {
        let dest = destination.as_ref();
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let parsed = Url::parse(url).map_err(|e| GameBananaError::Download(e.to_string()))?;
        let temp = dest.with_extension(format!(
            "{}.part",
            dest.extension()
                .and_then(|x| x.to_str())
                .unwrap_or("download")
        ));

        let probe = send_with_retries(&self.http, parsed.clone(), Some("bytes=0-0")).await?;
        let result = if probe.status() == StatusCode::OK {
            save_stream(probe, &temp, dest, progress).await
        } else if probe.status() == StatusCode::PARTIAL_CONTENT
            && let Some((0, 0, total)) = content_range(&probe)
            && total >= PARALLEL_DOWNLOAD_THRESHOLD
        {
            drop(probe);
            self.download_ranges(parsed, &temp, dest, total, progress)
                .await
        } else if !probe.status().is_success() {
            Err(GameBananaError::Http {
                status: probe.status(),
            })
        } else {
            drop(probe);
            match send_with_retries(&self.http, parsed, None).await {
                Ok(response) => save_stream(response, &temp, dest, progress).await,
                Err(error) => Err(error),
            }
        };

        match result {
            Ok(written) => {
                tracing::info!(bytes = written, "GameBanana download complete");
                Ok(written)
            }
            Err(error) => {
                let _ = tokio::fs::remove_file(&temp).await;
                Err(error)
            }
        }
    }

    async fn download_ranges<F>(
        &self,
        url: Url,
        temp: &Path,
        dest: &Path,
        total: u64,
        progress: F,
    ) -> Result<u64>
    where
        F: FnMut(u64, Option<u64>) -> bool + Send,
    {
        let file = Arc::new(Mutex::new(TokioFile::create(temp).await?));
        file.lock().await.set_len(total).await?;
        let progress = Arc::new(Mutex::new((0_u64, progress)));
        let cancelled = Arc::new(AtomicBool::new(false));
        let chunk_size = total.div_ceil(PARALLEL_DOWNLOADS as u64);
        let mut ranges = Vec::new();
        let mut start = 0;
        while start < total {
            let end = start
                .saturating_add(chunk_size)
                .saturating_sub(1)
                .min(total - 1);
            ranges.push((start, end));
            start = end + 1;
        }

        let http = &self.http;
        let mut downloads = stream::iter(ranges)
            .map(|(start, end)| {
                let url = url.clone();
                let file = file.clone();
                let progress = progress.clone();
                let cancelled = cancelled.clone();
                download_range(http, url, file, progress, cancelled, start, end, total)
            })
            .buffer_unordered(PARALLEL_DOWNLOADS);
        while let Some(result) = downloads.next().await {
            result?;
        }
        drop(downloads);

        let written = progress.lock().await.0;
        if written != total {
            return Err(GameBananaError::Download(
                "download ended before all byte ranges completed".into(),
            ));
        }
        file.lock().await.flush().await?;
        drop(file);
        tokio::fs::rename(temp, dest).await?;
        Ok(written)
    }
}

fn request_error(error: reqwest::Error) -> GameBananaError {
    if error.is_timeout() {
        GameBananaError::Timeout(error)
    } else {
        GameBananaError::Network(error)
    }
}

async fn download_range<F>(
    http: &Client,
    url: Url,
    file: Arc<Mutex<TokioFile>>,
    progress: Arc<Mutex<(u64, F)>>,
    cancelled: Arc<AtomicBool>,
    start: u64,
    end: u64,
    total: u64,
) -> Result<()>
where
    F: FnMut(u64, Option<u64>) -> bool + Send,
{
    let size = end - start + 1;
    let mut received = 0_u64;
    let mut last_error = None;

    for attempt in 0..DOWNLOAD_ATTEMPTS {
        if cancelled.load(Ordering::Relaxed) {
            return Err(GameBananaError::Download("cancelled".into()));
        }
        let range_start = start + received;
        let range = format!("bytes={range_start}-{end}");
        let response = match send_once(http, url.clone(), Some(&range)).await {
            Ok(response) => response,
            Err(error) if attempt + 1 < DOWNLOAD_ATTEMPTS => {
                last_error = Some(error);
                tokio::time::sleep(retry_delay(attempt)).await;
                continue;
            }
            Err(error) => return Err(error),
        };

        if retryable_status(response.status()) {
            let status = response.status();
            if attempt + 1 == DOWNLOAD_ATTEMPTS {
                return Err(GameBananaError::Http { status });
            }
            last_error = Some(GameBananaError::Http { status });
            drop(response);
            tokio::time::sleep(retry_delay(attempt)).await;
            continue;
        }
        if response.status() != StatusCode::PARTIAL_CONTENT
            || content_range(&response) != Some((range_start, end, total))
        {
            return Err(GameBananaError::Download(
                "server returned an invalid byte range".into(),
            ));
        }

        let expected = end - range_start + 1;
        let mut body = response.bytes_stream();
        let mut received_this_try = 0_u64;
        let mut interrupted = false;
        while let Some(chunk) = body.next().await {
            if cancelled.load(Ordering::Relaxed) {
                return Err(GameBananaError::Download("cancelled".into()));
            }
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(error) => {
                    last_error = Some(GameBananaError::Download(error.to_string()));
                    interrupted = true;
                    break;
                }
            };
            let length = chunk.len() as u64;
            if received_this_try.saturating_add(length) > expected {
                return Err(GameBananaError::Download(
                    "server returned too much data for a byte range".into(),
                ));
            }
            {
                let mut file = file.lock().await;
                file.seek(std::io::SeekFrom::Start(range_start + received_this_try))
                    .await?;
                file.write_all(&chunk).await?;
            }
            received_this_try += length;
            received += length;

            let mut progress = progress.lock().await;
            progress.0 += length;
            let done = progress.0;
            if !(progress.1)(done, Some(total)) {
                cancelled.store(true, Ordering::Relaxed);
                return Err(GameBananaError::Download("cancelled".into()));
            }
        }
        if received == size {
            return Ok(());
        }
        if !interrupted {
            last_error = Some(GameBananaError::Download(
                "server returned an incomplete byte range".into(),
            ));
        }
        if attempt + 1 < DOWNLOAD_ATTEMPTS {
            tokio::time::sleep(retry_delay(attempt)).await;
        }
    }

    Err(last_error
        .unwrap_or_else(|| GameBananaError::Download("byte range did not complete".into())))
}

async fn send_once(http: &Client, url: Url, range: Option<&str>) -> Result<Response> {
    let request = http.get(url);
    let request = if let Some(range) = range {
        request.header(header::RANGE, range)
    } else {
        request
    };
    request.send().await.map_err(request_error)
}

async fn send_with_retries(http: &Client, url: Url, range: Option<&str>) -> Result<Response> {
    for attempt in 0..DOWNLOAD_ATTEMPTS {
        match send_once(http, url.clone(), range).await {
            Ok(response) if retryable_status(response.status()) => {
                let status = response.status();
                if attempt + 1 == DOWNLOAD_ATTEMPTS {
                    return Err(GameBananaError::Http { status });
                }
                drop(response);
            }
            Ok(response) => return Ok(response),
            Err(error) if attempt + 1 == DOWNLOAD_ATTEMPTS => return Err(error),
            Err(_) => {}
        }
        tokio::time::sleep(retry_delay(attempt)).await;
    }
    unreachable!("download request attempts always return or retry")
}

fn retryable_status(status: StatusCode) -> bool {
    status == StatusCode::REQUEST_TIMEOUT
        || status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
}

fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs(1_u64 << attempt.min(4))
}

fn content_range(response: &Response) -> Option<(u64, u64, u64)> {
    let value = response
        .headers()
        .get(header::CONTENT_RANGE)?
        .to_str()
        .ok()?;
    let (unit, range) = value.split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range, total) = range.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, total.parse().ok()?))
}

async fn save_stream<F>(
    response: Response,
    temp: &Path,
    dest: &Path,
    mut progress: F,
) -> Result<u64>
where
    F: FnMut(u64, Option<u64>) -> bool,
{
    let total = response.content_length();
    let mut file = TokioFile::create(temp).await?;
    let mut stream = response.bytes_stream();
    let mut written = 0_u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| GameBananaError::Download(error.to_string()))?;
        file.write_all(&chunk).await?;
        written += chunk.len() as u64;
        if !progress(written, total) {
            return Err(GameBananaError::Download("cancelled".into()));
        }
    }
    if total.is_some_and(|total| total != written) {
        return Err(GameBananaError::Download(
            "download ended before all bytes arrived".into(),
        ));
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(temp, dest).await?;
    Ok(written)
}
