// SPDX-License-Identifier: GPL-3.0-only
// Native Rust Hongguo App API client: episode list + play URL resolution + Spade URL decryption.

use super::device::{DeviceIdentity, DeviceManager};
use super::mp4_decrypt::derive_content_key;
use super::signature::sign_player;
use super::v5::{encode_query, sign_playback_v5, DEFAULT_V5_FIELD21};
use aes::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use flate2::{write::GzEncoder, Compression};
use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest as _, Sha512};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

static BEST_DETAIL_HOST_IDX: AtomicUsize = AtomicUsize::new(0);
static BEST_PLAY_HOST_IDX: AtomicUsize = AtomicUsize::new(0);

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

const SPADE_CONSTANTS_HEX: &str = "4dd4c2e6b83162090e52b3c7a6733ba41cb2462b829ab58a196b39db57177524f49baf7f08e8d68d26a72e37c1a95a2f1f05a51892aef2949732b62a38aadd58";
const VIDEO_UA: &str = "com.phoenix.read/71332 (Linux; U; Android 16; zh_CN; 25053RT47C; Build/BP2A.250605.031.A3; Cronet/TTNetVersion:04657795 2026-01-23 QuicVersion:c67e9834 2025-09-08)";
const PLAYBACK_UA: &str = "com.phoenix.read/74332 (Linux; U; Android 16; zh_CN; 25053RT47C; Build/BP2A.250605.031.A3; Cronet/TTNetVersion:04657795 2026-01-23 QuicVersion:c67e9834 2025-09-08)";

const DETAIL_EDGE_HOSTS: &[&str] = &[
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlinec.fqnovel.com",
    "api5-normal-hl.fqnovel.com",
    "api5-normal-lf.fqnovel.com",
    "api3-normal-hl.fqnovel.com",
    "api3-normal-lq.fqnovel.com",
];

const PRELOAD_EDGE_HOSTS: &[&str] = &[
    "reading.snssdk.com",
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-hl.fqnovel.com",
    "api5-normal-lf.fqnovel.com",
];

const PLAY_EDGE_HOSTS: &[&str] = &[
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlinec.fqnovel.com",
    "api5-normal-hl.fqnovel.com",
    "api5-normal-lf.fqnovel.com",
];

const ALLOWED_MEDIA_DOMAINS: &[&str] = &["qznovelvod.com", "fqnovelvod.com", "douyinvod.com"];

#[derive(Debug, Clone, Serialize)]
pub struct EpisodeItem {
    pub vid: String,
    pub vid_index: u32,
    pub title: String,
    pub duration: u64,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeriesEpisodes {
    pub ok: bool,
    pub series_id: String,
    pub series_title: String,
    pub cover: String,
    pub total: usize,
    pub episodes: Vec<EpisodeItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QualityOption {
    pub id: String,
    pub label: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct MediaVariant {
    pub url: String,
    pub content_key: Option<[u8; 16]>,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub user_agent: String,
}

#[derive(Debug, Clone)]
pub struct QualityTier {
    pub id: String,
    pub label: String,
    pub pixels: u32,
    pub primary: MediaVariant,
    pub variants: Vec<MediaVariant>,
}

#[derive(Debug, Clone)]
pub struct PlayInfo {
    pub tiers: Vec<QualityTier>,
}

impl PlayInfo {
    pub fn available_qualities(&self) -> Vec<QualityOption> {
        self.tiers
            .iter()
            .map(|t| QualityOption {
                id: t.id.clone(),
                label: t.label.clone(),
                codec: t.primary.codec.clone(),
                width: t.primary.width,
                height: t.primary.height,
            })
            .collect()
    }

    pub fn select_tier(&self, requested: &str) -> Option<&QualityTier> {
        if self.tiers.is_empty() {
            return None;
        }
        let norm = normalize_quality_id(requested);
        if norm == "auto" {
            return self.tiers.first();
        }
        if let Some(exact) = self.tiers.iter().find(|t| t.id == norm) {
            return Some(exact);
        }
        let target_px = quality_id_to_pixels(&norm);
        if target_px > 0 {
            if let Some(lower_or_eq) = self.tiers.iter().find(|t| t.pixels <= target_px) {
                return Some(lower_or_eq);
            }
            return self.tiers.last();
        }
        self.tiers.first()
    }

    pub fn best_pixels(&self) -> u32 {
        self.tiers.first().map(|t| t.pixels).unwrap_or(0)
    }

    fn merge_from(&mut self, other: PlayInfo) {
        for tier in other.tiers {
            if let Some(existing) = self.tiers.iter_mut().find(|t| t.id == tier.id) {
                let mut seen: HashSet<String> = existing
                    .variants
                    .iter()
                    .map(|v| format!("{}:{:?}", v.url, v.content_key))
                    .collect();
                for v in tier.variants {
                    let key = format!("{}:{:?}", v.url, v.content_key);
                    if seen.insert(key) {
                        existing.variants.push(v);
                    }
                }
            } else {
                self.tiers.push(tier);
            }
        }
        self.tiers.sort_by(|a, b| b.pixels.cmp(&a.pixels));
    }
}

pub fn normalize_quality_id(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "" | "auto" => "auto".to_string(),
        "1080" | "1080p" => "1080p".to_string(),
        "720" | "720p" => "720p".to_string(),
        "540" | "540p" => "540p".to_string(),
        "480" | "480p" => "480p".to_string(),
        "360" | "360p" => "360p".to_string(),
        _ => "auto".to_string(),
    }
}

fn quality_id_to_pixels(id: &str) -> u32 {
    match id {
        "1080p" => 1080,
        "720p" => 720,
        "540p" => 540,
        "480p" => 480,
        "360p" => 360,
        _ => 0,
    }
}

fn canonical_tier_from_pixels(pixels: u32) -> (&'static str, &'static str, u32) {
    if pixels >= 1000 {
        ("1080p", "1080P", 1080)
    } else if pixels >= 680 {
        ("720p", "720P", 720)
    } else if pixels >= 500 {
        ("540p", "540P", 540)
    } else if pixels >= 420 {
        ("480p", "480P", 480)
    } else if pixels > 0 {
        ("360p", "360P", 360)
    } else {
        ("720p", "高清", 720)
    }
}

pub fn is_valid_numeric_id(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed.len() <= 30 && trimmed.bytes().all(|b| b.is_ascii_digit())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1_700_000_000_000)
}

fn gzip_bytes(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw).map_err(|e| e.to_string())?;
    enc.finish().map_err(|e| e.to_string())
}

fn value_to_id_string(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    } else if let Some(n) = v.as_u64() {
        return Some(n.to_string());
    } else if let Some(n) = v.as_i64() {
        if n > 0 {
            return Some(n.to_string());
        }
    }
    None
}

fn clean_url(value: &str) -> String {
    value
        .trim()
        .replace("\\/", "/")
        .replace("\\u0026", "&")
        .replace("&amp;", "&")
}

fn checked_media_url(raw: &str) -> Result<String, String> {
    let parsed = Url::parse(raw).map_err(|_| "片源地址格式无效".to_string())?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("片源协议不受支持".to_string());
    }
    if let Some(port) = parsed.port() {
        if port != 443 {
            return Err("片源端口不受支持".to_string());
        }
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let allowed = ALLOWED_MEDIA_DOMAINS
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")));
    if !allowed {
        return Err(format!("片源域名不在允许列表: {host}"));
    }
    Ok(parsed.to_string())
}

pub fn decrypt_spade_url(encoded: &str, seed: &[u8]) -> Result<String, String> {
    let trimmed = encoded.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let raw = BASE64
        .decode(trimmed.as_bytes())
        .map_err(|e| format!("spade URL base64 失败: {e}"))?;
    if raw.len() < 5 || raw[0] != 0xa8 || raw[2] != 0x01 || raw[3] != 0x00 {
        return Err("spade URL 头格式无效".to_string());
    }
    let cipher_len = ((raw.len() - 4) / 16) * 16;
    if cipher_len == 0 {
        return Err("spade URL 密文长度不足".to_string());
    }
    let constants = hex::decode(SPADE_CONSTANTS_HEX).expect("valid constants");
    let h1 = Sha512::digest(seed);
    let mut h2_in = Vec::with_capacity(h1.len() + constants.len());
    h2_in.extend_from_slice(&h1);
    h2_in.extend_from_slice(&constants);
    let h2 = Sha512::digest(&h2_in);

    let key: [u8; 16] = h2[0..16].try_into().unwrap();
    let iv: [u8; 16] = h2[16..32].try_into().unwrap();
    let mut buf = raw[4..4 + cipher_len].to_vec();
    Aes128CbcDec::new(&key.into(), &iv.into())
        .decrypt_padded_mut::<NoPadding>(&mut buf)
        .map_err(|e| format!("spade URL 解密失败: {e}"))?;

    if let Some(&pad) = buf.last() {
        let pad_len = pad as usize;
        if (1..=16).contains(&pad_len) && pad_len <= buf.len() {
            buf.truncate(buf.len() - pad_len);
        }
    }
    while buf.last() == Some(&0) {
        buf.pop();
    }
    String::from_utf8(buf).map_err(|e| format!("spade URL UTF-8 无效: {e}"))
}

struct SignedRequest {
    url: String,
    method: &'static str,
    headers: HashMap<String, String>,
    body: Option<Vec<u8>>,
}

fn build_player_signed(
    base: &str,
    mut params: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    method: &'static str,
    user_agent: String,
) -> SignedRequest {
    let ticket = now_ms();
    let khronos = ticket / 1000;
    params.push(("ts".into(), khronos.to_string()));
    params.push(("_rticket".into(), ticket.to_string()));
    let query = encode_query(&params);
    let sig = sign_player(&query, body.as_deref(), khronos);

    let mut headers = HashMap::new();
    headers.insert("User-Agent".into(), user_agent);
    headers.insert(
        "Accept".into(),
        "application/json; charset=utf-8,application/x-protobuf".into(),
    );
    headers.insert("sdk-version".into(), "2".into());
    headers.insert("x-xs-from-web".into(), "0".into());
    headers.insert("passport-sdk-version".into(), "5051452".into());
    headers.insert("x-ss-dp".into(), "8662".into());
    headers.insert("Content-Type".into(), "application/json; charset=UTF-8".into());
    if body.is_some() {
        headers.insert("Content-Encoding".into(), "gzip".into());
    }
    for (k, v) in sig {
        headers.insert(k, v);
    }

    SignedRequest {
        url: format!("{base}?{query}"),
        method,
        headers,
        body,
    }
}

fn build_v5_signed(
    base: &str,
    params: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    method: &'static str,
    user_agent: String,
    field21: i64,
) -> Result<SignedRequest, String> {
    let signed = sign_playback_v5(base, &params, body.as_deref(), now_ms(), field21)?;
    let mut headers = signed.headers;
    headers.insert("User-Agent".into(), user_agent);
    headers.insert("Accept".into(), "application/json".into());
    if body.is_some() {
        headers.insert("Content-Type".into(), "application/json; charset=utf-8".into());
        headers.insert("Content-Encoding".into(), "gzip".into());
    }
    Ok(SignedRequest {
        url: signed.url,
        method,
        headers,
        body,
    })
}

async fn execute_json(client: &Client, req: SignedRequest, timeout_secs: u64) -> Result<Value, String> {
    let mut builder = if req.method == "POST" {
        client.post(&req.url)
    } else {
        client.get(&req.url)
    };
    builder = builder.timeout(Duration::from_secs(timeout_secs));
    for (k, v) in &req.headers {
        builder = builder.header(k.as_str(), v.as_str());
    }
    if let Some(body) = req.body {
        builder = builder.body(body);
    }

    let resp = builder
        .send()
        .await
        .map_err(|e| format!("上游请求失败: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP_{}", status.as_u16()));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| format!("读取上游响应失败: {e}"))?;
    if text.trim().is_empty() {
        return Err("EMPTY_RESPONSE".to_string());
    }
    serde_json::from_str(&text).map_err(|e| format!("解析上游 JSON 失败: {e}"))
}

fn detail_params(identity: &DeviceIdentity) -> Vec<(String, String)> {
    vec![
        ("aid".into(), "8662".into()),
        ("app_name".into(), "novelread".into()),
        ("version_code".into(), "74532".into()),
        ("version_name".into(), "7.4.5.32".into()),
        ("update_version_code".into(), "74532".into()),
        ("manifest_version_code".into(), "74532".into()),
        ("os".into(), "android".into()),
        ("ssmix".into(), "a".into()),
        ("channel".into(), "update_64".into()),
        ("device_platform".into(), "android".into()),
        ("device_type".into(), identity.profile.device_model.into()),
        ("device_brand".into(), identity.profile.device_brand.into()),
        ("os_version".into(), identity.profile.os_version.into()),
        ("os_api".into(), identity.profile.os_api.to_string()),
        ("ac".into(), "wifi".into()),
        ("language".into(), "zh".into()),
        ("host_abi".into(), "arm64-v8a".into()),
        ("iid".into(), identity.iid.clone()),
        ("cdid".into(), identity.cdid.clone()),
        ("device_id".into(), identity.device_id.clone()),
    ]
}

pub async fn fetch_episode_list(
    client: &Client,
    devices: &DeviceManager,
    series_id: &str,
) -> Result<SeriesEpisodes, String> {
    if !is_valid_numeric_id(series_id) {
        return Err("无效的短剧 ID".to_string());
    }

    let payload = json!({
        "series_id": series_id,
        "biz_param": {
            "caller_scene": "single_col",
            "detail_page_version": 0,
            "from_video_id": "",
            "need_all_video_definition": false,
            "need_mp4_align": false,
            "source": 4,
            "video_id_type": 1,
        }
    });
    let gz_body = gzip_bytes(&serde_json::to_vec(&payload).map_err(|e| e.to_string())?)?;

    let mut response_json: Option<Value> = None;
    let mut last_err = String::from("拉取全集目录失败");

    let start_idx = BEST_DETAIL_HOST_IDX.load(Ordering::Relaxed) % DETAIL_EDGE_HOSTS.len();
    for attempt in 0..DETAIL_EDGE_HOSTS.len() {
        let host_idx = (start_idx + attempt) % DETAIL_EDGE_HOSTS.len();
        let host = DETAIL_EDGE_HOSTS[host_idx];
        let identity = devices.get_or_register(client).await?;
        let base = format!("https://{host}/novel/player/video_detail/v1/");
        let params = detail_params(&identity);
        let ua = identity.user_agent("74532");

        let req = if attempt < 4 {
            build_player_signed(&base, params, Some(gz_body.clone()), "POST", ua)
        } else {
            build_v5_signed(&base, params, Some(gz_body.clone()), "POST", ua, DEFAULT_V5_FIELD21)?
        };

        match execute_json(client, req, 10).await {
            Ok(json) => {
                let code = json
                    .get("code")
                    .or_else(|| json.get("Code"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(-1);
                if code == 0 {
                    BEST_DETAIL_HOST_IDX.store(host_idx, Ordering::Relaxed);
                    response_json = Some(json);
                    break;
                }
                last_err = format!("App 详情接口拒绝请求 (code={code})");
                if code == 110001 {
                    let _ = devices.rotate(client).await;
                }
            }
            Err(err) => {
                if err == "EMPTY_RESPONSE" {
                    let _ = devices.rotate(client).await;
                }
                last_err = err;
            }
        }
    }

    let json = response_json.ok_or(last_err)?;
    let vd = json
        .get("data")
        .and_then(|d| d.get("video_data"))
        .ok_or_else(|| "App 详情缺少 video_data".to_string())?;
    let returned_sid = vd.get("series_id").and_then(value_to_id_string).unwrap_or_default();
    if returned_sid != series_id {
        return Err("App 详情返回的剧集与请求不一致".to_string());
    }

    let rows = vd
        .get("video_list")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "App 详情分集列表为空".to_string())?;
    if rows.is_empty() {
        return Err("App 详情分集列表为空".to_string());
    }

    let series_title = vd
        .get("series_title")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("红果短剧")
        .to_string();
    let cover = vd
        .get("series_cover")
        .or_else(|| vd.get("cover_url"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut episodes = Vec::with_capacity(rows.len());
    let mut seen = HashSet::new();
    for (idx, item) in rows.iter().enumerate() {
        let Some(vid) = item.get("vid").and_then(value_to_id_string) else {
            continue;
        };
        if !is_valid_numeric_id(&vid) || !seen.insert(vid.clone()) {
            continue;
        }
        let vid_index = item
            .get("vid_index")
            .and_then(|v| v.as_u64())
            .filter(|&n| n > 0)
            .map(|n| n as u32)
            .unwrap_or((idx + 1) as u32);
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("第 {vid_index} 集"));
        let duration = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
        let locked = item
            .get("disable_play")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        episodes.push(EpisodeItem {
            vid,
            vid_index,
            title,
            duration,
            locked,
        });
    }

    episodes.sort_by_key(|e| e.vid_index);
    let total = episodes.len();
    Ok(SeriesEpisodes {
        ok: true,
        series_id: series_id.to_string(),
        series_title,
        cover,
        total,
        episodes,
    })
}

fn build_video_tab_v5_request(
    identity: &DeviceIdentity,
    vid: &str,
    host: &str,
    use_os_player: bool,
) -> Result<SignedRequest, String> {
    let base = format!("https://{host}/reading/bookapi/video_tab/multi_video_model/v1/");
    let mut params = detail_params(identity);
    params.extend([
        ("video_id".into(), vid.to_string()),
        ("video_id_type".into(), "0".into()),
        ("device_level".into(), "1".into()),
        ("need_all_video_definition".into(), "1".into()),
        ("need_mp4_align".into(), "0".into()),
        (
            "use_os_player".into(),
            if use_os_player { "1" } else { "0" }.into(),
        ),
        ("video_platform".into(), "1024".into()),
        ("source".into(), "0".into()),
        ("from_video_id".into(), String::new()),
    ]);
    build_v5_signed(
        &base,
        params,
        None,
        "GET",
        identity.user_agent("74532"),
        DEFAULT_V5_FIELD21,
    )
}

fn build_preload_request(
    identity: &DeviceIdentity,
    vid: &str,
    host: &str,
) -> Result<SignedRequest, String> {
    let payload = json!({
        "biz_param": {
            "detail_page_version": 0,
            "device_level": 2,
            "disable_digg_stat": false,
            "disable_video_relate_book": false,
            "need_all_video_definition": true,
            "need_mp4_align": false,
            "use_os_player": false,
            "use_server_dns": false,
            "video_platform": 1024,
        },
        "mixed_video_id_map": { "1004": [vid] },
        "dr_scene": "preload",
    });
    let body = gzip_bytes(&serde_json::to_vec(&payload).map_err(|e| e.to_string())?)?;
    build_v5_signed(
        &format!("https://{host}/novel/player/multi_video_model/preload/v1"),
        detail_params(identity),
        Some(body),
        "POST",
        identity.user_agent("74532"),
        DEFAULT_V5_FIELD21,
    )
}

fn build_player_v5_request(
    identity: &DeviceIdentity,
    vid: &str,
    host: &str,
) -> Result<SignedRequest, String> {
    let payload = json!({
        "biz_param": {
            "detail_page_version": 0,
            "device_level": 2,
            "disable_digg_stat": false,
            "disable_video_relate_book": false,
            "need_all_video_definition": true,
            "need_mp4_align": false,
            "use_os_player": false,
            "use_server_dns": false,
            "video_platform": 1024,
        },
        "mixed_video_id_map": { "1004": [vid] },
        "dr_scene": "preload",
    });
    let body = gzip_bytes(&serde_json::to_vec(&payload).map_err(|e| e.to_string())?)?;
    build_v5_signed(
        &format!("https://{host}/novel/player/multi_video_model/player/v1"),
        detail_params(identity),
        Some(body),
        "POST",
        identity.user_agent("74532"),
        DEFAULT_V5_FIELD21,
    )
}

fn parse_fallback_url(value: &Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        if let Ok(parsed) = serde_json::from_str::<Value>(s) {
            if let Some(inner) = parsed.get("fallback_api").and_then(|v| v.as_str()) {
                return Some(inner.trim().to_string());
            }
        }
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    } else if let Some(arr) = value.as_array() {
        if let Some(first) = arr.first().and_then(|v| v.as_str()) {
            return Some(first.trim().to_string());
        }
    } else if let Some(inner) = value.get("fallback_api").and_then(|v| v.as_str()) {
        return Some(inner.trim().to_string());
    }
    None
}

fn extract_u32(v: Option<&Value>) -> u32 {
    let Some(val) = v else { return 0 };
    if let Some(n) = val.as_u64() {
        n as u32
    } else if let Some(s) = val.as_str() {
        s.trim().parse::<u32>().unwrap_or(0)
    } else {
        0
    }
}

fn parse_play_model(info: &Value, inline: bool) -> Result<PlayInfo, String> {
    let video_list = info
        .get("video_list")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "App 接口未返回 video_list".to_string())?;

    struct CandidateRow<'a> {
        item: &'a Value,
        codec: String,
        codec_rank: u8,
        pixels: u32,
        def_pixels: u32,
        bitrate: u64,
        width: u32,
        height: u32,
    }

    let mut rows = Vec::new();
    let mut skipped_codecs: Vec<String> = Vec::new();
    for item in video_list.values() {
        if !item.is_object() {
            continue;
        }
        let has_url = item.get("main_url").and_then(|v| v.as_str()).is_some()
            || item.get("backup_url").and_then(|v| v.as_str()).is_some()
            || item
                .get("backup_url_list")
                .and_then(|v| v.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
        if !has_url {
            continue;
        }
        let meta = item.get("video_meta");
        let raw_codec = item
            .get("codec_type")
            .or_else(|| meta.and_then(|m| m.get("codec_type")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        let is_h264 = matches!(raw_codec.as_str(), "h264" | "avc" | "avc1" | "h.264");
        let is_hevc = matches!(
            raw_codec.as_str(),
            "hevc" | "h265" | "h.265" | "hvc1" | "hev1" | "bytevc1"
        );
        if !is_h264 && !is_hevc {
            // Skip bytevc2 or unknown codecs not supported by native WKWebView/WebView2 hardware decode.
            skipped_codecs.push(if raw_codec.is_empty() {
                "<empty>".to_string()
            } else {
                raw_codec
            });
            continue;
        }
        let codec_rank = if is_h264 { 0 } else { 1 };
        let norm_codec = if is_hevc {
            "hevc".to_string()
        } else {
            "h264".to_string()
        };

        let mut width = extract_u32(item.get("vwidth"));
        let mut height = extract_u32(item.get("vheight"));
        if width == 0 || height == 0 {
            width = extract_u32(item.get("width"));
            height = extract_u32(item.get("height"));
        }
        if (width == 0 || height == 0) && meta.is_some() {
            width = extract_u32(meta.and_then(|m| m.get("vwidth")).or_else(|| meta.and_then(|m| m.get("width"))));
            height = extract_u32(meta.and_then(|m| m.get("vheight")).or_else(|| meta.and_then(|m| m.get("height"))));
        }

        let quality = item
            .get("quality_desc")
            .or_else(|| item.get("definition"))
            .or_else(|| meta.and_then(|m| m.get("definition")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let pixels = if width > 0 && height > 0 {
            width.min(height)
        } else {
            quality
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(0)
        };
        let def_pixels = quality
            .to_ascii_lowercase()
            .split('p')
            .next()
            .and_then(|s| s.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<String>().chars().rev().collect::<String>().parse::<u32>().ok())
            .unwrap_or(0);
        let bitrate = item
            .get("bitrate")
            .or_else(|| item.get("real_bitrate"))
            .or_else(|| meta.and_then(|m| m.get("bitrate")))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        rows.push(CandidateRow {
            item,
            codec: norm_codec,
            codec_rank,
            pixels,
            def_pixels,
            bitrate,
            width,
            height,
        });
    }

    if rows.is_empty() {
        eprintln!(
            "[hg-api] parse_play_model(inline={inline}) NO_COMPATIBLE_SOURCE; skipped_codecs={skipped_codecs:?}"
        );
        return Err("NO_COMPATIBLE_SOURCE".to_string());
    }

    // Highest resolution first; on equal resolution prefer H.264 then HEVC, then higher bitrate.
    rows.sort_by(|a, b| {
        b.pixels
            .cmp(&a.pixels)
            .then_with(|| a.codec_rank.cmp(&b.codec_rank))
            .then_with(|| b.def_pixels.cmp(&a.def_pixels))
            .then_with(|| b.bitrate.cmp(&a.bitrate))
    });

    let key_seed = info
        .get("key_seed")
        .and_then(|v| v.as_str())
        .and_then(|s| BASE64.decode(s.trim().as_bytes()).ok());

    let mut tiers: Vec<QualityTier> = Vec::new();
    let mut tier_seen: HashMap<String, HashSet<String>> = HashMap::new();

    for row in &rows {
        let spade = row
            .item
            .get("spade_a")
            .or_else(|| row.item.get("encrypt_info").and_then(|e| e.get("spade_a")))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty());

        let content_key = match spade {
            Some(s) => match derive_content_key(s) {
                Ok(k) => Some(k),
                Err(_) => continue,
            },
            None => None,
        };

        let mut raw_urls = Vec::new();
        for key_name in ["main_url", "backup_url", "backup_url_1"] {
            if let Some(u) = row.item.get(key_name).and_then(|v| v.as_str()) {
                if !u.trim().is_empty() {
                    raw_urls.push(u.to_string());
                }
            }
        }
        if let Some(list) = row.item.get("backup_url_list").and_then(|v| v.as_array()) {
            for u in list.iter().filter_map(|v| v.as_str()) {
                if !u.trim().is_empty() {
                    raw_urls.push(u.to_string());
                }
            }
        }

        let (tier_id, tier_label, tier_px) = canonical_tier_from_pixels(row.pixels);
        let seen = tier_seen.entry(tier_id.to_string()).or_default();

        for candidate in raw_urls {
            let media_url = match &key_seed {
                Some(seed) => match decrypt_spade_url(&candidate, seed) {
                    Ok(u) => u,
                    Err(_) => continue,
                },
                None => clean_url(&candidate),
            };
            let Ok(checked) = checked_media_url(&media_url) else {
                continue;
            };
            let identity = format!("{checked}:{:?}", content_key);
            if !seen.insert(identity) {
                continue;
            }
            let variant = MediaVariant {
                url: checked,
                content_key,
                codec: row.codec.clone(),
                width: row.width,
                height: row.height,
                user_agent: if inline {
                    PLAYBACK_UA.to_string()
                } else {
                    VIDEO_UA.to_string()
                },
            };

            if let Some(existing) = tiers.iter_mut().find(|t| t.id == tier_id) {
                existing.variants.push(variant);
            } else {
                tiers.push(QualityTier {
                    id: tier_id.to_string(),
                    label: tier_label.to_string(),
                    pixels: tier_px,
                    primary: variant.clone(),
                    variants: vec![variant],
                });
            }
        }
    }

    if tiers.is_empty() {
        return Err("本集片源地址或密钥无法解析".to_string());
    }
    tiers.sort_by(|a, b| b.pixels.cmp(&a.pixels));
    Ok(PlayInfo { tiers })
}

async fn read_fallback_model(
    client: &Client,
    fallback_raw: &str,
    codec: Option<&str>,
    force_codec: Option<&str>,
) -> Result<Value, String> {
    let mut url = Url::parse(fallback_raw).map_err(|_| "fallback_api 地址无效".to_string())?;
    if let Some(c) = codec {
        let mut pairs: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(k, _)| k != "codec_type" && k != "force_codec")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        pairs.push(("codec_type".into(), c.into()));
        if let Some(fc) = force_codec {
            pairs.push(("force_codec".into(), fc.into()));
        }
        url.query_pairs_mut().clear().extend_pairs(pairs);
    }

    let resp = client
        .get(url.as_str())
        .timeout(Duration::from_secs(10))
        .header("User-Agent", VIDEO_UA)
        .send()
        .await
        .map_err(|e| format!("备用片源请求失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("备用片源 HTTP {}", resp.status()));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| format!("读取备用片源响应失败: {e}"))?;
    let outer: Value =
        serde_json::from_str(&text).map_err(|e| format!("解析备用片源 JSON 失败: {e}"))?;
    outer
        .get("video_info")
        .and_then(|vi| vi.get("data"))
        .cloned()
        .ok_or_else(|| "备用片源缺少 video_info.data".to_string())
}

async fn try_fallback_codecs(client: &Client, fb: &str) -> Result<PlayInfo, String> {
    let mut last_err = String::from("NO_COMPATIBLE_SOURCE");
    for (codec, force) in [
        (Some("1"), None),
        (Some("0"), Some("h264")),
        (Some("0"), None),
        (None, None),
    ] {
        match read_fallback_model(client, fb, codec, force).await {
            Ok(info) => match parse_play_model(&info, false) {
                Ok(parsed) => return Ok(parsed),
                Err(e) => last_err = e,
            },
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

async fn resolve_model_to_play_info(client: &Client, model: &Value) -> Result<PlayInfo, String> {
    let has_inline = model
        .get("video_list")
        .and_then(|v| v.as_object())
        .map(|m| !m.is_empty())
        .unwrap_or(false);
    let fallback_api = model.get("fallback_api").and_then(parse_fallback_url);

    if !has_inline {
        let fb = fallback_api.ok_or_else(|| "App 接口未返回本集片源地址".to_string())?;
        return try_fallback_codecs(client, &fb).await;
    }

    match parse_play_model(model, true) {
        Ok(mut parsed) => {
            // If inline stream is below 1080p, merge upgraded tiers from fallback_api.
            if parsed.best_pixels() < 1080 {
                if let Some(fb) = &fallback_api {
                    for (codec, force) in [(Some("1"), None), (Some("0"), Some("h264"))] {
                        if let Ok(info) = read_fallback_model(client, fb, codec, force).await {
                            if let Ok(upgraded) = parse_play_model(&info, false) {
                                parsed.merge_from(upgraded);
                                if parsed.best_pixels() >= 1080 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            Ok(parsed)
        }
        Err(err) => {
            if let Some(fb) = &fallback_api {
                if let Ok(parsed) = try_fallback_codecs(client, fb).await {
                    return Ok(parsed);
                }
            }
            Err(err)
        }
    }
}

pub async fn fetch_play_url(
    client: &Client,
    devices: &DeviceManager,
    vid: &str,
) -> Result<PlayInfo, String> {
    if !is_valid_numeric_id(vid) {
        return Err("无效的分集 ID".to_string());
    }

    let mut last_err = String::from("未能获取本集片源模型");

    // 1. Primary route: preload (V5 Medusa) starting from fastest remembered edge host
    let play_start = BEST_PLAY_HOST_IDX.load(Ordering::Relaxed) % PRELOAD_EDGE_HOSTS.len();
    for idx in 0..3 {
        let host_idx = (play_start + idx) % PRELOAD_EDGE_HOSTS.len();
        let host = PRELOAD_EDGE_HOSTS[host_idx];
        let identity = devices.get_or_register(client).await?;
        let req = build_preload_request(&identity, vid, host)?;
        match execute_json(client, req, 8).await {
            Ok(json) => {
                if let Some(m) = extract_video_model(&json, vid) {
                    BEST_PLAY_HOST_IDX.store(host_idx, Ordering::Relaxed);
                    match resolve_model_to_play_info(client, &m).await {
                        Ok(parsed) => return Ok(parsed),
                        Err(err) => {
                            last_err = err;
                            // Got a valid model from preload but no compatible codec (e.g. ByteVC2-only);
                            // break out of edge retries and try video_tab / os-player fallback routes below.
                            break;
                        }
                    }
                }
                last_err = "preload 未返回有效分集模型".to_string();
            }
            Err(err) => {
                if err == "EMPTY_RESPONSE" && idx == 0 {
                    let _ = devices.rotate(client).await;
                }
                last_err = err;
            }
        }
    }

    // 2. Fallback routes: video_tab (V5, standard + use_os_player=1) and player (V5)
    let identity = devices.get_or_register(client).await?;
    let fallback_reqs: Vec<Result<SignedRequest, String>> = vec![
        build_video_tab_v5_request(&identity, vid, PLAY_EDGE_HOSTS[0], false),
        build_video_tab_v5_request(&identity, vid, PLAY_EDGE_HOSTS[1], true),
        build_player_v5_request(&identity, vid, PLAY_EDGE_HOSTS[0]),
        build_player_v5_request(&identity, vid, PLAY_EDGE_HOSTS[1]),
    ];
    for req_res in fallback_reqs {
        let Ok(req) = req_res else { continue };
        match execute_json(client, req, 8).await {
            Ok(json) => {
                if let Some(m) = extract_video_model(&json, vid) {
                    match resolve_model_to_play_info(client, &m).await {
                        Ok(parsed) => return Ok(parsed),
                        Err(err) => last_err = err,
                    }
                }
            }
            Err(err) => last_err = err,
        }
    }

    Err(last_err)
}

fn extract_video_model(json: &Value, vid: &str) -> Option<Value> {
    let code = json
        .get("Code")
        .or_else(|| json.get("code"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if code != 0 {
        return None;
    }
    let data = json.get("data")?;
    let entries = data
        .get("1004")
        .or_else(|| data.get("1001"))
        .or_else(|| data.get("video_model_data"))
        .unwrap_or(data);
    let entry = entries.get(vid)?;
    let raw_model = entry.get("video_model")?;
    if let Some(s) = raw_model.as_str() {
        serde_json::from_str::<Value>(s).ok().filter(|v| v.is_object())
    } else if raw_model.is_object() {
        Some(raw_model.clone())
    } else {
        None
    }
}
