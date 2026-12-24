// Play URL resolution, model parsing, and fallback codec/API negotiation.

use super::request::{
    build_v5_signed, checked_media_url, clean_url, decrypt_spade_url, detail_params, execute_json,
    gzip_bytes, is_valid_numeric_id, SignedRequest,
};
use super::{
    canonical_tier_from_pixels, MediaVariant, PlayInfo, QualityTier, BEST_PLAY_HOST_IDX,
    PLAYBACK_UA, PLAY_EDGE_HOSTS, PRELOAD_EDGE_HOSTS, VIDEO_UA,
};
use crate::hg::device::{DeviceIdentity, DeviceManager};
use crate::hg::mp4_decrypt::derive_content_key;
use crate::hg::v5::DEFAULT_V5_FIELD21;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Duration;
use url::Url;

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
