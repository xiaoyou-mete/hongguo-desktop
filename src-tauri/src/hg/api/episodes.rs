// Full episode list fetching across edge hosts.

use super::request::{
    build_player_signed, build_v5_signed, detail_params, execute_json, gzip_bytes,
    is_valid_numeric_id, value_to_id_string,
};
use super::{EpisodeItem, SeriesEpisodes, BEST_DETAIL_HOST_IDX, DETAIL_EDGE_HOSTS};
use crate::hg::device::DeviceManager;
use crate::hg::v5::DEFAULT_V5_FIELD21;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::Ordering;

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

