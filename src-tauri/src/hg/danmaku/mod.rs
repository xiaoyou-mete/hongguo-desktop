// SPDX-License-Identifier: GPL-3.0-only
// Official timeline danmaku signing & fetching client ported from
// hongguo-drama/src/native/danmaku-sign.js and danmaku.js.

mod comment_sign;
mod parse;

#[cfg(test)]
mod tests;

pub use comment_sign::{new_device_id, sign_comment_headers};
use comment_sign::build_query;
use parse::{clean_control, is_19_digits, is_valid_danmaku_id, now_ms, parse_page};
use rand::RngCore;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, Mutex};

static BEST_DANMAKU_HOST_IDX: AtomicUsize = AtomicUsize::new(0);

const DANMAKU_EDGE_HOSTS: &[&str] = &[
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlinec.fqnovel.com",
    "api5-normal-hl.fqnovel.com",
    "api5-normal-lf.fqnovel.com",
];
const USER_AGENT: &str = "com.phoenix.read/73532 (Linux; U; Android 16; zh_CN; 25053RT47C; Build/BP2A.250605.031.A3; Cronet/TTNetVersion:04657795 2026-01-23 QuicVersion:c67e9834 2025-09-08)";

pub(super) const MAX_TEXT_LEN: usize = 200;
pub(super) const MAX_TIME_SECONDS: f64 = 604_800.0;
const PAGE_COUNT: usize = 90;
const MAX_PAGES: usize = 40;
const MAX_ITEMS: usize = 3000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const EFFECTIVE_DURATION_MS: u64 = 3_600_000;
const MAX_DURATION_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_EMPTY_PAGES: usize = 2;
const PAGE_GAP_MS: u64 = 120;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const CACHE_TTL_OK: Duration = Duration::from_secs(5 * 60);
const CACHE_TTL_FAIL: Duration = Duration::from_secs(15);
const CACHE_MAX: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DanmakuItem {
    pub time: f64,
    pub text: String,
    pub color: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DanmakuResponse {
    pub success: bool,
    pub source: String,
    pub series_id: String,
    pub episode_id: String,
    pub items: Vec<DanmakuItem>,
    pub total: usize,
    pub truncated: bool,
    pub partial: bool,
    pub error: String,
    pub notice: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DanmakuIdentity {
    #[serde(rename = "deviceId")]
    device_id: String,
    #[serde(rename = "installId")]
    install_id: String,
}

struct CachedDanmaku {
    expires_at: Instant,
    response: DanmakuResponse,
}

pub struct DanmakuManager {
    client: Client,
    identity_file: Option<PathBuf>,
    identity: Mutex<Option<DanmakuIdentity>>,
    cache: Mutex<HashMap<String, CachedDanmaku>>,
    cache_order: Mutex<VecDeque<String>>,
    in_flight: Mutex<HashMap<String, broadcast::Sender<DanmakuResponse>>>,
}

impl DanmakuManager {
    pub fn new(config_dir: Option<PathBuf>) -> Self {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to build danmaku reqwest client");
        let identity_file = config_dir.map(|dir| dir.join("danmaku-identity.json"));
        Self {
            client,
            identity_file,
            identity: Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
            cache_order: Mutex::new(VecDeque::new()),
            in_flight: Mutex::new(HashMap::new()),
        }
    }

    async fn get_identity(&self) -> DanmakuIdentity {
        let mut guard = self.identity.lock().await;
        if let Some(ref existing) = *guard {
            return existing.clone();
        }
        let loaded = self.load_or_create_identity();
        *guard = Some(loaded.clone());
        loaded
    }

    fn load_or_create_identity(&self) -> DanmakuIdentity {
        if let Some(ref path) = self.identity_file {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(parsed) = serde_json::from_str::<DanmakuIdentity>(&raw) {
                    if is_19_digits(&parsed.device_id) && is_19_digits(&parsed.install_id) {
                        return parsed;
                    }
                }
            }
            let fresh = DanmakuIdentity {
                device_id: new_device_id(),
                install_id: new_device_id(),
            };
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string(&fresh) {
                let _ = fs::write(path, json);
            }
            return fresh;
        }
        DanmakuIdentity {
            device_id: new_device_id(),
            install_id: new_device_id(),
        }
    }

    pub async fn fetch(&self, series_id: &str, vid: &str, fresh: bool) -> DanmakuResponse {
        let sid = series_id.trim();
        let eid = vid.trim();
        if !is_valid_danmaku_id(sid) || !is_valid_danmaku_id(eid) {
            return finalize(sid, eid, Vec::new(), false, "仅红果来源的剧集支持弹幕");
        }

        let cache_key = format!("{sid}:{eid}");
        if !fresh {
            let guard = self.cache.lock().await;
            if let Some(hit) = guard.get(&cache_key) {
                if hit.expires_at > Instant::now() {
                    return hit.response.clone();
                }
            }
        }

        // Deduplicate concurrent requests for the same episode unless `fresh` is explicitly requested.
        let mut maybe_tx: Option<broadcast::Sender<DanmakuResponse>> = None;
        if !fresh {
            let mut inflight = self.in_flight.lock().await;
            if let Some(tx) = inflight.get(&cache_key) {
                let mut rx = tx.subscribe();
                drop(inflight);
                if let Ok(res) = rx.recv().await {
                    return res;
                }
            } else {
                let (tx, _) = broadcast::channel(4);
                inflight.insert(cache_key.clone(), tx.clone());
                maybe_tx = Some(tx);
            }
        }

        let identity = self.get_identity().await;
        let result = self.fetch_uncached(sid, eid, &identity).await;
        eprintln!(
            "[Danmaku] series={sid} vid={eid} -> success={} total={} truncated={} error={:?}",
            result.success, result.total, result.truncated, result.error
        );

        {
            let ttl = if result.success {
                CACHE_TTL_OK
            } else {
                CACHE_TTL_FAIL
            };
            let now = Instant::now();
            let mut cache = self.cache.lock().await;
            let preserve_existing_ok = !result.success
                && cache
                    .get(&cache_key)
                    .is_some_and(|existing| existing.response.success && existing.expires_at > now);
            if !preserve_existing_ok {
                let mut order = self.cache_order.lock().await;
                if !cache.contains_key(&cache_key) {
                    order.push_back(cache_key.clone());
                }
                cache.insert(
                    cache_key.clone(),
                    CachedDanmaku {
                        expires_at: now + ttl,
                        response: result.clone(),
                    },
                );
                while cache.len() > CACHE_MAX {
                    if let Some(oldest) = order.pop_front() {
                        cache.remove(&oldest);
                    } else {
                        break;
                    }
                }
            }
        }

        if let Some(tx) = maybe_tx {
            let mut inflight = self.in_flight.lock().await;
            inflight.remove(&cache_key);
            drop(inflight);
            let _ = tx.send(result.clone());
        }

        result
    }

    async fn fetch_uncached(
        &self,
        series_id: &str,
        vid: &str,
        identity: &DanmakuIdentity,
    ) -> DanmakuResponse {
        let mut collected: Vec<DanmakuItem> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut start: u64 = 0;
        let mut duration: u64 = EFFECTIVE_DURATION_MS;
        let mut empty_pages: usize = 0;
        let mut truncated = false;
        let mut failure = String::new();

        for page in 0..MAX_PAGES {
            if page > 0 {
                tokio::time::sleep(Duration::from_millis(PAGE_GAP_MS)).await;
            }

            let payload = match self
                .request_window(vid, series_id, start, duration, identity)
                .await
            {
                Ok(val) => val,
                Err(err) => {
                    failure = if !collected.is_empty() {
                        "后续弹幕加载中断，已保留已获取的部分".to_string()
                    } else {
                        err
                    };
                    break;
                }
            };

            let parsed = parse_page(&payload, vid);
            if !parsed.items.is_empty() {
                empty_pages = 0;
            } else {
                empty_pages += 1;
            }

            for raw in parsed.items {
                let Some(seconds) = raw.time_seconds else {
                    continue;
                };
                let text = clean_control(&raw.text);
                if text.is_empty() || text.chars().count() > MAX_TEXT_LEN {
                    continue;
                }
                let key = format!("{:.3}|{}", seconds, text);
                if !seen.insert(key) {
                    continue;
                }
                collected.push(DanmakuItem {
                    time: seconds,
                    text,
                    color: raw.color,
                    mode: raw.mode,
                });
                if collected.len() >= MAX_ITEMS {
                    break;
                }
            }

            if collected.len() >= MAX_ITEMS {
                truncated = true;
                break;
            }

            let Some(next_ms) = parsed.next_ms else {
                if parsed.has_more == Some(true) {
                    truncated = true;
                    if collected.is_empty() {
                        failure = "弹幕接口未返回有效分页，请稍后重试".to_string();
                    }
                }
                break;
            };

            if next_ms <= start
                || (next_ms as f64) > MAX_TIME_SECONDS * 1000.0
                || empty_pages >= MAX_EMPTY_PAGES
                || page == MAX_PAGES - 1
            {
                truncated = true;
                if collected.is_empty() {
                    failure = "弹幕接口未返回有效分页，请稍后重试".to_string();
                }
                break;
            }

            start = next_ms;
            duration = duration
                .max(start.saturating_add(EFFECTIVE_DURATION_MS))
                .min(MAX_DURATION_MS);
        }

        collected.sort_by(|a, b| a.time.total_cmp(&b.time));
        finalize(series_id, vid, collected, truncated, &failure)
    }

    async fn request_window(
        &self,
        vid: &str,
        book_id: &str,
        start: u64,
        duration: u64,
        identity: &DanmakuIdentity,
    ) -> Result<Value, String> {
        let start_idx = BEST_DANMAKU_HOST_IDX.load(Ordering::Relaxed) % DANMAKU_EDGE_HOSTS.len();
        let max_attempts = DANMAKU_EDGE_HOSTS.len().min(3);
        let mut last_err = "弹幕接口暂不可用，请稍后重试".to_string();

        for attempt in 0..max_attempts {
            let host_idx = (start_idx + attempt) % DANMAKU_EDGE_HOSTS.len();
            let host = DANMAKU_EDGE_HOSTS[host_idx];
            match self
                .request_window_on_host(host, vid, book_id, start, duration, identity)
                .await
            {
                Ok(payload) => {
                    BEST_DANMAKU_HOST_IDX.store(host_idx, Ordering::Relaxed);
                    return Ok(payload);
                }
                Err(err) => {
                    last_err = err;
                }
            }
        }
        // Advance host cursor so subsequent backoff retries hit remaining edge hosts instead of repeating the same failing subset.
        let next_idx = next_host_idx_after_failure(start_idx, max_attempts, DANMAKU_EDGE_HOSTS.len());
        BEST_DANMAKU_HOST_IDX.store(next_idx, Ordering::Relaxed);
        Err(last_err)
    }

    async fn request_window_on_host(
        &self,
        host: &str,
        vid: &str,
        book_id: &str,
        start: u64,
        duration: u64,
        identity: &DanmakuIdentity,
    ) -> Result<Value, String> {
        let stamp_ms = now_ms();
        let stamp = stamp_ms / 1000;
        let mut nonce = [0u8; 11];
        rand::thread_rng().fill_bytes(&mut nonce);

        let raw_query = build_query(stamp_ms, &identity.device_id, &identity.install_id);
        let url = format!("https://{host}/novel/commentapi/comment/list/{vid}/v1/?{raw_query}");
        let sig = sign_comment_headers(&raw_query, stamp, &nonce, "8662");

        let body = json!({
            "comment_source": 601,
            "server_channel": 1000,
            "group_id": vid,
            "group_type": 30,
            "comment_type": 20,
            "sort": 1,
            "count": PAGE_COUNT,
            "cursor": "",
            "aid": 8662,
            "compliance_status": 0,
            "business_param": {
                "book_id": book_id,
                "start_offset_time": start,
                "playlet_item_duration": duration,
                "need_danmaku_guide_type": [1, 3, 4, 2],
            }
        });

        let resp = self
            .client
            .post(&url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .header("X-XS-From-Web", "0")
            .header("Sdk-Version", "2")
            .header("Content-Type", "application/json; charset=utf-8")
            .header("Comment-Source", "601")
            .header("Server-Channel", "1000")
            .header("X-Gorgon", &sig.x_gorgon)
            .header("X-Khronos", &sig.x_khronos)
            .header("X-SS-Req-Ticket", &sig.x_ss_req_ticket)
            .header("X-SS-STUB", &sig.x_ss_stub)
            .header("X-Argus", &sig.x_argus)
            .header("X-Ladon", &sig.x_ladon)
            .body(body.to_string())
            .send()
            .await
            .map_err(|e| {
                eprintln!("[Danmaku] request error host={host} vid={vid}: {e:?}");
                if e.is_timeout() {
                    "弹幕接口响应超时，可稍后再试".to_string()
                } else {
                    "弹幕接口暂不可用，请稍后重试".to_string()
                }
            })?;

        let status = resp.status();
        if !status.is_success() {
            eprintln!("[Danmaku] HTTP {} host={host} vid={vid}", status.as_u16());
            return Err(format!(
                "弹幕接口不可用（HTTP {}），请稍后重试",
                status.as_u16()
            ));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| {
                eprintln!("[Danmaku] read body error host={host} vid={vid}: {e}");
                "弹幕响应读取失败，请稍后重试".to_string()
            })?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err("弹幕响应过大".to_string());
        }

        let payload: Value = serde_json::from_slice(&bytes).map_err(|e| {
            eprintln!("[Danmaku] JSON parse error host={host} vid={vid}: {e}");
            "弹幕接口返回了非 JSON 内容".to_string()
        })?;
        let code_ok = match payload.get("code") {
            Some(Value::Number(n)) => n.as_i64() == Some(0),
            Some(Value::String(s)) => s.trim() == "0",
            _ => false,
        };
        let list_ok = payload
            .get("data")
            .and_then(|d| d.get("data_list"))
            .and_then(|v| v.as_array())
            .is_some();
        if !code_ok || !list_ok {
            eprintln!(
                "[Danmaku] invalid payload host={host} vid={vid}: code={:?}, has_list={list_ok}",
                payload.get("code")
            );
            return Err("弹幕接口响应无效，请稍后重试".to_string());
        }
        Ok(payload)
    }
}

fn next_host_idx_after_failure(start_idx: usize, attempts: usize, host_count: usize) -> usize {
    if host_count == 0 {
        return 0;
    }
    (start_idx + attempts) % host_count
}

fn finalize(
    series_id: &str,
    vid: &str,
    items: Vec<DanmakuItem>,
    truncated: bool,
    error: &str,
) -> DanmakuResponse {
    let notice = if !error.is_empty() {
        error.to_string()
    } else if truncated {
        format!("弹幕较多，本次仅载入前 {} 条", items.len())
    } else if items.is_empty() {
        "本集暂无弹幕".to_string()
    } else {
        String::new()
    };
    let total = items.len();
    DanmakuResponse {
        success: error.is_empty(),
        source: "official".to_string(),
        series_id: series_id.to_string(),
        episode_id: vid.to_string(),
        items,
        total,
        truncated,
        partial: !error.is_empty() && total > 0,
        error: error.to_string(),
        notice,
    }
}

