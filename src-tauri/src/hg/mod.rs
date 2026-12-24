// SPDX-License-Identifier: GPL-3.0-only
// Native pure-Rust Hongguo full-episode playback engine (zero Node.js / zero FFmpeg).

pub mod account;
pub mod api;
pub mod danmaku;
pub mod device;
pub mod mp4_decrypt;
pub mod signature;
pub mod sm3;
pub mod stream_server;
pub mod v5;

mod buffer_cache;
mod parallel_fetch;
mod progressive;

#[cfg(test)]
mod tests;

pub use progressive::{EpisodeStream, ProgressiveEpisode};
use buffer_cache::{BufferCache, CachedValue};
use parallel_fetch::{download_media_parallel, fetch_range_bytes, parse_total_from_content_range};

use account::{
    delete_cloud_watch_history, fetch_cloud_progress_list, fetch_cloud_watch_history,
    get_series_reaction_status, set_account_favorite, set_series_like, upload_cloud_progress,
    AccountReactionStatus, CloudProgress, CloudWatchHistorySnapshot, DeleteHistoryResult,
    ReactionActionResult,
};
use api::{
    fetch_episode_list, fetch_play_url, is_valid_numeric_id, normalize_quality_id, PlayInfo,
    QualityOption, SeriesEpisodes,
};
use danmaku::{DanmakuManager, DanmakuResponse};
use device::DeviceManager;
use std::path::PathBuf;
use mp4_decrypt::{
    decrypt_mp4_buffer, inspect_moov_prefix, MoovPrefixStatus, StreamingDecryptPlan,
};
use rand::RngCore;
use reqwest::Client;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, Mutex, Semaphore};

const EPISODE_TTL: Duration = Duration::from_secs(300);
const PLAY_INFO_TTL: Duration = Duration::from_secs(600);
const MAX_EPISODE_CACHE: usize = 32;
const MAX_PLAY_CACHE: usize = 64;
pub(super) const MAX_BUFFER_ITEMS: usize = 8;
pub(super) const MAX_BUFFER_TOTAL_BYTES: usize = 128 * 1024 * 1024;
pub(super) const MAX_SINGLE_MEDIA_BYTES: usize = 160 * 1024 * 1024;
const STREAM_PROBE_CHUNK: usize = 256 * 1024;
const STREAM_CHUNK_SIZE: usize = 512 * 1024;
const STREAM_CONCURRENCY: usize = 3;
pub(super) const PARALLEL_PROBE_CHUNK: usize = 512 * 1024;
pub(super) const PARALLEL_MIN_TOTAL: usize = 1_200_000;
pub(super) const PARALLEL_WORKERS: usize = 4;

#[derive(Debug, Clone, Serialize)]
pub struct BridgeStatus {
    pub ready: bool,
    pub port: Option<u16>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedStream {
    pub ok: bool,
    pub series_id: String,
    pub vid: String,
    pub codec: String,
    pub quality: String,
    pub requested_quality: String,
    pub available_qualities: Vec<QualityOption>,
    pub width: u32,
    pub height: u32,
    pub encrypted: bool,
    pub stream_url: String,
}


pub struct HgEngine {
    client: Client,
    devices: DeviceManager,
    danmaku: DanmakuManager,
    token: String,
    port: OnceLock<u16>,
    init_error: OnceLock<String>,
    episode_cache: Mutex<HashMap<String, CachedValue<SeriesEpisodes>>>,
    play_cache: Mutex<HashMap<String, CachedValue<PlayInfo>>>,
    in_flight_play_info: Mutex<HashMap<String, broadcast::Sender<Result<PlayInfo, String>>>>,
    buffer_cache: Mutex<BufferCache>,
    active_streams: Mutex<HashMap<String, Arc<ProgressiveEpisode>>>,
    in_flight_opens: Mutex<HashMap<String, broadcast::Sender<Result<EpisodeStream, String>>>>,
}

impl HgEngine {
    #[allow(dead_code)]
    pub fn start() -> Arc<Self> {
        Self::start_with_config_dir(None)
    }

    pub fn start_with_config_dir(config_dir: Option<PathBuf>) -> Arc<Self> {
        let mut token_bytes = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut token_bytes);
        let token = hex::encode(token_bytes);

        let client = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(30))
            .build()
            .expect("failed to build reqwest client");

        let engine = Arc::new(Self {
            client,
            devices: DeviceManager::new(),
            danmaku: DanmakuManager::new(config_dir),
            token,
            port: OnceLock::new(),
            init_error: OnceLock::new(),
            episode_cache: Mutex::new(HashMap::new()),
            play_cache: Mutex::new(HashMap::new()),
            in_flight_play_info: Mutex::new(HashMap::new()),
            buffer_cache: Mutex::new(BufferCache::new()),
            active_streams: Mutex::new(HashMap::new()),
            in_flight_opens: Mutex::new(HashMap::new()),
        });

        let eng_for_server = engine.clone();
        tauri::async_runtime::spawn(async move {
            match stream_server::start_stream_server(eng_for_server.clone()).await {
                Ok(port) => {
                    let _ = eng_for_server.port.set(port);
                }
                Err(err) => {
                    eprintln!("[HgEngine] {err}");
                    let _ = eng_for_server.init_error.set(err);
                }
            }
        });

        // Pre-warm anonymous playback device identity at startup so first drama click has zero registration wait.
        let eng_for_warm = engine.clone();
        tauri::async_runtime::spawn(async move {
            let _ = eng_for_warm.devices.get_or_register(&eng_for_warm.client).await;
        });

        engine
    }

    pub fn verify_token(&self, provided: &str) -> bool {
        if provided.len() != self.token.len() {
            return false;
        }
        let mut diff = 0u8;
        for (a, b) in provided.bytes().zip(self.token.bytes()) {
            diff |= a ^ b;
        }
        diff == 0
    }

    pub fn status(&self) -> BridgeStatus {
        BridgeStatus {
            ready: self.port.get().is_some(),
            port: self.port.get().copied(),
            error: self.init_error.get().cloned(),
        }
    }

    async fn wait_port(&self) -> Result<u16, String> {
        for _ in 0..50 {
            if let Some(&port) = self.port.get() {
                return Ok(port);
            }
            if let Some(err) = self.init_error.get() {
                return Err(err.clone());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Err("本地原生流服务尚未就绪".to_string())
    }

    pub async fn fetch_danmaku(
        &self,
        series_id: &str,
        vid: &str,
        fresh: bool,
    ) -> DanmakuResponse {
        self.danmaku.fetch(series_id, vid, fresh).await
    }

    pub async fn fetch_episodes(&self, series_id: &str) -> Result<SeriesEpisodes, String> {
        let sid = series_id.trim();
        if !is_valid_numeric_id(sid) {
            return Err("无效的短剧 ID".to_string());
        }

        {
            let guard = self.episode_cache.lock().await;
            if let Some(hit) = guard.get(sid) {
                if hit.expires_at > Instant::now() {
                    return Ok(hit.data.clone());
                }
            }
        }

        let fetched = fetch_episode_list(&self.client, &self.devices, sid).await?;
        {
            let mut guard = self.episode_cache.lock().await;
            if guard.len() >= MAX_EPISODE_CACHE {
                let oldest = guard
                    .iter()
                    .min_by_key(|(_, v)| v.expires_at)
                    .map(|(k, _)| k.clone());
                if let Some(k) = oldest {
                    guard.remove(&k);
                }
            }
            guard.insert(
                sid.to_string(),
                CachedValue {
                    data: fetched.clone(),
                    expires_at: Instant::now() + EPISODE_TTL,
                },
            );
        }
        Ok(fetched)
    }

    async fn resolve_play_info(&self, series_id: &str, vid: &str) -> Result<PlayInfo, String> {
        let key = format!("{series_id}:{vid}");
        {
            let guard = self.play_cache.lock().await;
            if let Some(hit) = guard.get(&key) {
                if hit.expires_at > Instant::now() {
                    return Ok(hit.data.clone());
                }
            }
        }

        let (rx_opt, tx_opt) = {
            let mut map = self.in_flight_play_info.lock().await;
            if let Some(sender) = map.get(&key) {
                (Some(sender.subscribe()), None)
            } else {
                let (tx, _) = broadcast::channel(8);
                map.insert(key.clone(), tx.clone());
                (None, Some(tx))
            }
        };

        if let Some(mut rx) = rx_opt {
            return rx
                .recv()
                .await
                .map_err(|_| "等待片源地址解析被中断".to_string())?;
        }

        let tx = tx_opt.expect("leader has tx");
        let result = fetch_play_url(&self.client, &self.devices, vid).await;
        if let Ok(ref fetched) = result {
            let mut guard = self.play_cache.lock().await;
            if guard.len() >= MAX_PLAY_CACHE {
                let oldest = guard
                    .iter()
                    .min_by_key(|(_, v)| v.expires_at)
                    .map(|(k, _)| k.clone());
                if let Some(k) = oldest {
                    guard.remove(&k);
                }
            }
            guard.insert(
                key.clone(),
                CachedValue {
                    data: fetched.clone(),
                    expires_at: Instant::now() + PLAY_INFO_TTL,
                },
            );
        }
        {
            let mut map = self.in_flight_play_info.lock().await;
            map.remove(&key);
        }
        let _ = tx.send(result.clone());
        result
    }

    pub async fn sync_cloud_progress(
        &self,
        cookie: &str,
        series_id: &str,
        vid: &str,
        vid_index: u32,
        current_sec: f64,
        duration_sec: f64,
        episode_count: u32,
    ) -> Result<(), String> {
        let sid = series_id.trim();
        let epid = vid.trim();
        if !is_valid_numeric_id(sid) || !is_valid_numeric_id(epid) {
            return Err("无效的剧集或分集 ID".to_string());
        }
        upload_cloud_progress(
            &self.client,
            &self.devices,
            cookie,
            sid,
            epid,
            vid_index,
            current_sec,
            duration_sec,
            episode_count,
        )
        .await
    }

    pub async fn get_cloud_progress(
        &self,
        cookie: &str,
        series_id: &str,
    ) -> Result<Option<CloudProgress>, String> {
        let sid = series_id.trim();
        if !is_valid_numeric_id(sid) {
            return Ok(None);
        }
        let list = fetch_cloud_progress_list(&self.client, &self.devices, cookie).await?;
        Ok(list.into_iter().find(|item| item.series_id == sid))
    }

    pub async fn get_cloud_watch_history(
        &self,
        cookie: &str,
    ) -> Result<CloudWatchHistorySnapshot, String> {
        fetch_cloud_watch_history(&self.client, &self.devices, cookie).await
    }

    pub async fn delete_cloud_watch_history(
        &self,
        cookie: &str,
        series_ids: &[String],
    ) -> DeleteHistoryResult {
        delete_cloud_watch_history(&self.client, &self.devices, cookie, series_ids).await
    }

    pub async fn get_reaction_status(
        &self,
        cookie: &str,
        series_id: &str,
    ) -> Result<AccountReactionStatus, String> {
        let sid = series_id.trim();
        if !is_valid_numeric_id(sid) {
            return Err("无效的剧集 ID".to_string());
        }
        Ok(get_series_reaction_status(&self.client, &self.devices, cookie, sid).await)
    }

    pub async fn set_like(
        &self,
        cookie: &str,
        series_id: &str,
        video_id: Option<&str>,
        liked: bool,
    ) -> Result<(), String> {
        let sid = series_id.trim();
        if !is_valid_numeric_id(sid) {
            return Err("无效的剧集 ID".to_string());
        }
        let vid = video_id
            .map(str::trim)
            .filter(|v| is_valid_numeric_id(v));
        set_series_like(&self.client, &self.devices, cookie, sid, vid, liked).await
    }

    pub async fn set_favorite(
        &self,
        cookie: &str,
        series_id: &str,
        favorite: bool,
    ) -> ReactionActionResult {
        let sid = series_id.trim();
        if !is_valid_numeric_id(sid) {
            return ReactionActionResult {
                ok: false,
                signed_in: true,
                active: !favorite,
                confirmed: false,
                error: Some("无效的剧集 ID".to_string()),
            };
        }
        set_account_favorite(&self.client, &self.devices, cookie, sid, favorite).await
    }

    pub fn prefetch_series_bg(self: &Arc<Self>, series_id: String) {
        let sid = series_id.trim().to_string();
        if !is_valid_numeric_id(&sid) {
            return;
        }
        let eng = self.clone();
        tauri::async_runtime::spawn(async move {
            let _ = eng.fetch_episodes(&sid).await;
        });
    }

    pub async fn resolve_stream(
        self: &Arc<Self>,
        series_id: &str,
        vid: &str,
        quality: Option<&str>,
        next_vid: Option<&str>,
        next_vid_2: Option<&str>,
    ) -> Result<ResolvedStream, String> {
        let sid = series_id.trim();
        let epid = vid.trim();
        if !is_valid_numeric_id(sid) || !is_valid_numeric_id(epid) {
            return Err("无效的剧集或分集 ID".to_string());
        }

        let requested_quality = normalize_quality_id(quality.unwrap_or("auto"));
        let port = self.wait_port().await?;
        let play_info = self.resolve_play_info(sid, epid).await?;
        let available_qualities = play_info.available_qualities();
        let tier = play_info
            .select_tier(&requested_quality)
            .ok_or_else(|| "当前分集无可用清晰度档位".to_string())?;
        let actual_quality = tier.id.clone();

        // Warm current episode buffer at chosen quality and prefetch next 2 episodes at user preference.
        let eng = self.clone();
        let sid_owned = sid.to_string();
        let vid_owned = epid.to_string();
        let actual_q_owned = actual_quality.clone();
        let pref_q_owned = requested_quality.clone();
        let next_list: Vec<String> = [next_vid, next_vid_2]
            .into_iter()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| is_valid_numeric_id(s))
            .collect();
        tokio::spawn(async move {
            if let Ok(stream) = eng
                .open_episode_stream(&sid_owned, &vid_owned, &actual_q_owned)
                .await
            {
                // Wait until current episode finishes buffering before prefetching next episodes
                // so the first episode gets 100% of network bandwidth for instant startup.
                if stream.wait_complete().await.is_ok() {
                    for nv in next_list {
                        let _ = eng.load_episode_buffer(&sid_owned, &nv, &pref_q_owned).await;
                    }
                }
            }
        });

        let stream_url = format!(
            "http://127.0.0.1:{port}/stream?series_id={sid}&vid={epid}&quality={actual_quality}&token={}",
            self.token
        );

        Ok(ResolvedStream {
            ok: true,
            series_id: sid.to_string(),
            vid: epid.to_string(),
            codec: tier.primary.codec.clone(),
            quality: actual_quality,
            requested_quality,
            available_qualities,
            width: tier.primary.width,
            height: tier.primary.height,
            encrypted: tier.primary.content_key.is_some(),
            stream_url,
        })
    }

    /// Preloads a single upcoming episode's play info & opens its local stream
    /// so a standby `<video>` element can immediately buffer and pre-decode frame 0.
    pub async fn prepare_episode_stream(
        self: &Arc<Self>,
        series_id: &str,
        vid: &str,
        quality: Option<&str>,
    ) -> Result<ResolvedStream, String> {
        let sid = series_id.trim();
        let epid = vid.trim();
        if !is_valid_numeric_id(sid) || !is_valid_numeric_id(epid) {
            return Err("无效的剧集或分集 ID".to_string());
        }

        let requested_quality = normalize_quality_id(quality.unwrap_or("auto"));
        let port = self.wait_port().await?;
        let play_info = self.resolve_play_info(sid, epid).await?;
        let available_qualities = play_info.available_qualities();
        let tier = play_info
            .select_tier(&requested_quality)
            .ok_or_else(|| "当前分集无可用清晰度档位".to_string())?;
        let actual_quality = tier.id.clone();

        // Ensure the stream is already cached or progressively pumping before returning the URL
        // so the standby `<video>` hits 127.0.0.1 with zero initial probe stall.
        let _ = self.open_episode_stream(sid, epid, &actual_quality).await?;

        let stream_url = format!(
            "http://127.0.0.1:{port}/stream?series_id={sid}&vid={epid}&quality={actual_quality}&token={}",
            self.token
        );

        Ok(ResolvedStream {
            ok: true,
            series_id: sid.to_string(),
            vid: epid.to_string(),
            codec: tier.primary.codec.clone(),
            quality: actual_quality,
            requested_quality,
            available_qualities,
            width: tier.primary.width,
            height: tier.primary.height,
            encrypted: tier.primary.content_key.is_some(),
            stream_url,
        })
    }

    /// Fire-and-forget background prefetch triggered after an instant standby swap,
    /// keeping upcoming episodes hot in `buffer_cache` without blocking playback.
    pub fn prefetch_episodes_bg(
        self: &Arc<Self>,
        series_id: String,
        current_vid: Option<String>,
        quality: Option<String>,
        next_vids: Vec<String>,
    ) {
        let sid = series_id.trim().to_string();
        if !is_valid_numeric_id(&sid) {
            return;
        }
        let pref_q = normalize_quality_id(quality.as_deref().unwrap_or("auto"));
        let cur_vid = current_vid
            .map(|s| s.trim().to_string())
            .filter(|s| is_valid_numeric_id(s));
        let next_list: Vec<String> = next_vids
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| is_valid_numeric_id(s))
            .take(3)
            .collect();
        if next_list.is_empty() {
            return;
        }
        let eng = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(cv) = cur_vid {
                if let Ok(stream) = eng.open_episode_stream(&sid, &cv, &pref_q).await {
                    let _ = stream.wait_complete().await;
                }
            }
            for nv in next_list {
                let _ = eng.load_episode_buffer(&sid, &nv, &pref_q).await;
            }
        });
    }

    pub async fn open_episode_stream(
        self: &Arc<Self>,
        series_id: &str,
        vid: &str,
        quality: &str,
    ) -> Result<EpisodeStream, String> {
        // Fast path: when exact quality is specified (all `/stream` requests), check
        // in-memory buffer and active progressive streams directly without touching `play_cache`.
        let req_q = normalize_quality_id(quality);
        if req_q != "auto" {
            let direct_key = format!("{series_id}:{vid}:{req_q}");
            {
                let mut guard = self.buffer_cache.lock().await;
                if let Some(hit) = guard.get(&direct_key) {
                    return Ok(EpisodeStream::Complete(hit));
                }
            }
            {
                let guard = self.active_streams.lock().await;
                if let Some(active) = guard.get(&direct_key) {
                    return Ok(EpisodeStream::Progressive(active.clone()));
                }
            }
        }

        let play_info = self.resolve_play_info(series_id, vid).await?;
        let tier = play_info
            .select_tier(quality)
            .ok_or_else(|| "当前分集无可用清晰度档位".to_string())?;
        let resolved_q = tier.id.clone();
        let cache_key = format!("{series_id}:{vid}:{resolved_q}");

        // 1. Completed in-memory cache hit (instant for prefetched episodes & replays)
        {
            let mut guard = self.buffer_cache.lock().await;
            if let Some(hit) = guard.get(&cache_key) {
                return Ok(EpisodeStream::Complete(hit));
            }
        }

        // 2. Active progressive stream hit (instant join for subsequent Range requests)
        {
            let guard = self.active_streams.lock().await;
            if let Some(active) = guard.get(&cache_key) {
                return Ok(EpisodeStream::Progressive(active.clone()));
            }
        }

        // 3. Deduplicate concurrent probes for the same episode + quality
        let (rx_opt, tx_opt) = {
            let mut map = self.in_flight_opens.lock().await;
            if let Some(sender) = map.get(&cache_key) {
                (Some(sender.subscribe()), None)
            } else {
                let (tx, _) = broadcast::channel(8);
                map.insert(cache_key.clone(), tx.clone());
                (None, Some(tx))
            }
        };

        if let Some(mut rx) = rx_opt {
            return rx
                .recv()
                .await
                .map_err(|_| "等待片源加载被中断".to_string())?;
        }

        let tx = tx_opt.expect("leader has tx");
        let variants = tier.variants.clone();
        let result = self.start_streaming_or_fallback(&cache_key, &variants).await;
        {
            let mut map = self.in_flight_opens.lock().await;
            map.remove(&cache_key);
        }
        let _ = tx.send(result.clone());
        result
    }

    pub async fn load_episode_buffer(
        self: &Arc<Self>,
        series_id: &str,
        vid: &str,
        quality: &str,
    ) -> Result<Arc<Vec<u8>>, String> {
        let stream = self.open_episode_stream(series_id, vid, quality).await?;
        stream.wait_complete().await
    }

    async fn start_streaming_or_fallback(
        self: &Arc<Self>,
        cache_key: &str,
        variants: &[api::MediaVariant],
    ) -> Result<EpisodeStream, String> {
        let mut last_err = String::from("视频流拉取失败");

        for variant in variants {
            match self.try_open_variant_stream(cache_key, variant).await {
                Ok(stream) => return Ok(stream),
                Err(e) => last_err = e,
            }
        }

        Err(last_err)
    }

    async fn try_open_variant_stream(
        self: &Arc<Self>,
        cache_key: &str,
        variant: &api::MediaVariant,
    ) -> Result<EpisodeStream, String> {
        let first_end = STREAM_PROBE_CHUNK - 1;
        let first_resp = self
            .client
            .get(&variant.url)
            .timeout(Duration::from_secs(20))
            .header("User-Agent", &variant.user_agent)
            .header("Range", format!("bytes=0-{first_end}"))
            .send()
            .await
            .map_err(|e| format!("连接片源 CDN 失败: {e}"))?;

        let status = first_resp.status();
        if status == reqwest::StatusCode::OK {
            if let Some(len) = first_resp.content_length() {
                if len as usize > MAX_SINGLE_MEDIA_BYTES {
                    return Err("片源体积超过上限".to_string());
                }
            }
            let raw = first_resp
                .bytes()
                .await
                .map_err(|e| format!("读取片源数据失败: {e}"))?
                .to_vec();
            if raw.is_empty() {
                return Err("媒体内容为空".to_string());
            }
            let final_bytes = match variant.content_key {
                Some(key) => tokio::task::spawn_blocking(move || decrypt_mp4_buffer(raw, &key))
                    .await
                    .map_err(|e| format!("解密任务异常: {e}"))??,
                None => raw,
            };
            let arc = Arc::new(final_bytes);
            self.buffer_cache
                .lock()
                .await
                .put(cache_key.to_string(), arc.clone());
            return Ok(EpisodeStream::Complete(arc));
        }

        if status != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(format!("片源 CDN 返回 HTTP {}", status.as_u16()));
        }

        let orig_total = first_resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_total_from_content_range)
            .ok_or_else(|| "片源 CDN 未返回有效 Content-Range".to_string())?;

        if orig_total > MAX_SINGLE_MEDIA_BYTES {
            return Err("片源体积超过上限".to_string());
        }

        let mut prefix = first_resp
            .bytes()
            .await
            .map_err(|e| format!("读取片源首块失败: {e}"))?
            .to_vec();
        if prefix.is_empty() {
            return Err("媒体内容为空".to_string());
        }

        // If the entire file fit inside the initial 256 KB probe, finish immediately.
        if prefix.len() >= orig_total {
            prefix.truncate(orig_total);
            let final_bytes = match variant.content_key {
                Some(key) => tokio::task::spawn_blocking(move || decrypt_mp4_buffer(prefix, &key))
                    .await
                    .map_err(|e| format!("解密任务异常: {e}"))??,
                None => prefix,
            };
            let arc = Arc::new(final_bytes);
            self.buffer_cache
                .lock()
                .await
                .put(cache_key.to_string(), arc.clone());
            return Ok(EpisodeStream::Complete(arc));
        }

        // Case A: Unencrypted stream — can start serving immediately from byte 0.
        if variant.content_key.is_none() {
            let initial_raw_end = prefix.len();
            let mut buf = vec![0u8; orig_total];
            buf[..initial_raw_end].copy_from_slice(&prefix);
            let ep = ProgressiveEpisode::new(orig_total, buf, initial_raw_end);
            self.active_streams
                .lock()
                .await
                .insert(cache_key.to_string(), ep.clone());
            self.spawn_progressive_pump(
                cache_key.to_string(),
                ep.clone(),
                variant.url.clone(),
                variant.user_agent.clone(),
                orig_total,
                initial_raw_end,
                None,
                0,
            );
            return Ok(EpisodeStream::Progressive(ep));
        }

        // Case B: Encrypted CENC MP4 — inspect moov prefix for progressive streaming.
        let key = variant.content_key.unwrap();
        let moov_status = inspect_moov_prefix(&prefix, orig_total);
        if let MoovPrefixStatus::NeedMore { moov_end } = moov_status {
            if let Ok(extra) = fetch_range_bytes(
                &self.client,
                &variant.url,
                &variant.user_agent,
                prefix.len(),
                moov_end - 1,
            )
            .await
            {
                prefix.extend_from_slice(&extra);
            }
        }

        if let Ok(plan) = StreamingDecryptPlan::from_prefix(&prefix, orig_total, &key) {
            let mut buf = vec![0u8; plan.out_total];
            let header_len = plan.header_prefix.len();
            buf[..header_len].copy_from_slice(&plan.header_prefix);

            let initial_raw_end = prefix.len().min(orig_total);
            let mut next_sample_idx = 0usize;
            let initial_ready = if initial_raw_end > plan.orig_moov_end {
                let tail_len = initial_raw_end - plan.orig_moov_end;
                let out_end = (header_len + tail_len).min(plan.out_total);
                let copy_len = out_end - header_len;
                buf[header_len..out_end]
                    .copy_from_slice(&prefix[plan.orig_moov_end..plan.orig_moov_end + copy_len]);
                plan.decrypt_available(&mut buf, out_end, &mut next_sample_idx)
                    .max(header_len)
            } else {
                header_len
            };

            let ep = ProgressiveEpisode::new(plan.out_total, buf, initial_ready);
            if initial_raw_end >= orig_total {
                if let Ok(arc) = ep.wait_complete().await {
                    self.buffer_cache
                        .lock()
                        .await
                        .put(cache_key.to_string(), arc.clone());
                    return Ok(EpisodeStream::Complete(arc));
                }
            }
            self.active_streams
                .lock()
                .await
                .insert(cache_key.to_string(), ep.clone());
            self.spawn_progressive_pump(
                cache_key.to_string(),
                ep.clone(),
                variant.url.clone(),
                variant.user_agent.clone(),
                orig_total,
                initial_raw_end,
                Some(plan),
                next_sample_idx,
            );
            return Ok(EpisodeStream::Progressive(ep));
        }

        // Case C: Non-fast-start MP4 (moov at end or external saio) — fall back to parallel full download.
        let raw = download_media_parallel(&self.client, &variant.url, &variant.user_agent).await?;
        let final_bytes = tokio::task::spawn_blocking(move || decrypt_mp4_buffer(raw, &key))
            .await
            .map_err(|e| format!("解密任务异常: {e}"))??;
        let arc = Arc::new(final_bytes);
        self.buffer_cache
            .lock()
            .await
            .put(cache_key.to_string(), arc.clone());
        Ok(EpisodeStream::Complete(arc))
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_progressive_pump(
        self: &Arc<Self>,
        cache_key: String,
        ep: Arc<ProgressiveEpisode>,
        url: String,
        user_agent: String,
        orig_total: usize,
        initial_raw_end: usize,
        plan: Option<StreamingDecryptPlan>,
        mut next_sample_idx: usize,
    ) {
        let engine = self.clone();
        tokio::spawn(async move {
            let (tx, mut rx) = mpsc::channel::<Result<(usize, Vec<u8>), String>>(STREAM_CONCURRENCY * 2);
            let sem = Arc::new(Semaphore::new(STREAM_CONCURRENCY));

            // Producer task: dispatches 512 KB chunks in ascending order with bounded concurrency.
            let prod_client = engine.client.clone();
            let prod_url = url.clone();
            let prod_ua = user_agent.clone();
            let producer = tokio::spawn(async move {
                let mut off = initial_raw_end;
                while off < orig_total {
                    let Ok(permit) = sem.clone().acquire_owned().await else {
                        break;
                    };
                    let start = off;
                    let end = (start + STREAM_CHUNK_SIZE - 1).min(orig_total - 1);
                    off = end + 1;

                    let c = prod_client.clone();
                    let u = prod_url.clone();
                    let ua = prod_ua.clone();
                    let tx_c = tx.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let mut res = fetch_range_bytes(&c, &u, &ua, start, end).await;
                        if res.is_err() {
                            res = fetch_range_bytes(&c, &u, &ua, start, end).await;
                        }
                        let _ = tx_c.send(res.map(|data| (start, data))).await;
                    });
                }
            });

            let mut raw_cursor = initial_raw_end;
            let mut pending: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
            let mut pump_err: Option<String> = None;

            while raw_cursor < orig_total {
                match rx.recv().await {
                    Some(Ok((start, data))) => {
                        pending.insert(start, data);
                        let mut advanced = false;
                        {
                            let mut guard = ep.inner.lock().await;
                            while let Some(chunk) = pending.remove(&raw_cursor) {
                                let chunk_len = chunk.len();
                                let out_start = match &plan {
                                    Some(p) => ((raw_cursor as i64) - p.delta) as usize,
                                    None => raw_cursor,
                                };
                                let out_end = (out_start + chunk_len).min(ep.out_total);
                                if out_end > out_start {
                                    guard.buf[out_start..out_end]
                                        .copy_from_slice(&chunk[..out_end - out_start]);
                                }
                                raw_cursor += chunk_len;
                                let new_ready = match &plan {
                                    Some(p) => p.decrypt_available(
                                        &mut guard.buf,
                                        out_end,
                                        &mut next_sample_idx,
                                    ),
                                    None => out_end,
                                };
                                if new_ready > guard.ready_end {
                                    guard.ready_end = new_ready;
                                }
                                advanced = true;
                            }
                        }
                        if advanced {
                            ep.notify.notify_waiters();
                        }
                    }
                    Some(Err(err)) => {
                        pump_err = Some(err);
                        break;
                    }
                    None => {
                        pump_err = Some("流式分片下载意外中断".to_string());
                        break;
                    }
                }
            }

            producer.abort();

            if let Some(err) = pump_err {
                ep.fail(err).await;
                engine.active_streams.lock().await.remove(&cache_key);
                return;
            }

            // Finalize: promote decrypted buffer into shared LRU cache and wake any waiters.
            let completed_arc = {
                let mut guard = ep.inner.lock().await;
                if let Some(ref p) = plan {
                    let out_total = ep.out_total;
                    let _ = p.decrypt_available(&mut guard.buf, out_total, &mut next_sample_idx);
                }
                guard.ready_end = ep.out_total;
                guard.done = true;
                let arc = Arc::new(std::mem::take(&mut guard.buf));
                guard.completed = Some(arc.clone());
                arc
            };
            ep.notify.notify_waiters();

            engine
                .buffer_cache
                .lock()
                .await
                .put(cache_key.clone(), completed_arc);
            engine.active_streams.lock().await.remove(&cache_key);
        });
    }
}

