// SPDX-License-Identifier: GPL-3.0-only
// Cloud watch progress sync and watch history list/delete endpoints.

use super::client::{
    is_valid_numeric_id, pick_id_field, send_account_request, send_account_request_with_hosts,
};
use super::sign_v3::now_ms;
use super::{
    CloudProgress, CloudWatchHistoryItem, CloudWatchHistorySnapshot, DeleteHistoryResult,
    ACCOUNT_READ_HOSTS,
};
use crate::hg::device::DeviceManager;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub async fn upload_cloud_progress(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
    vid: &str,
    vid_index: u32,
    current_sec: f64,
    duration_sec: f64,
    episode_count: u32,
) -> Result<(), String> {
    if !duration_sec.is_finite() || duration_sec <= 0.0 || !current_sec.is_finite() || current_sec < 0.0 {
        return Ok(());
    }
    let time_ms = (current_sec.min(duration_sec) * 1000.0).round() as u64;
    let total_ms = (duration_sec * 1000.0).round() as u64;
    if total_ms == 0 {
        return Ok(());
    }
    let rate = (time_ms as f64) / (total_ms as f64);
    let ts_ms = now_ms();
    let payload = json!({
        "books": [{
            "book_id": series_id,
            "item_id": vid,
            "vid_index": vid_index,
            "current_play_time": time_ms,
            "current_total_time": total_ms,
            "episode_count": episode_count,
            "read_timestamp_ms": ts_ms,
            "book_type": 2,
            "progress_rate": rate.to_string(),
            "player_cumulative_total_duration": time_ms,
        }],
        "write_mode": 1,
    });
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    send_account_request(
        client,
        devices,
        "/reading/bookapi/read_progress/upload/v1/",
        &[],
        Some(body),
        cookie,
    )
    .await?;

    if let Ok(history_body) = build_history_upsert_payload(series_id, vid, vid_index, time_ms, ts_ms, ts_ms) {
        match send_account_request(
            client,
            devices,
            "/reading/bookapi/read_history/update/v1/",
            &[],
            Some(history_body),
            cookie,
        )
        .await
        {
            Ok(_) => {
                eprintln!("[CloudSync] read_history/update ok sid={series_id} ep={vid_index}");
            }
            Err(err) => {
                eprintln!("[CloudSync] read_history/update warn sid={series_id} ep={vid_index} err={err}");
            }
        }
    }
    Ok(())
}

pub(super) fn is_deleted_history_row(row: &Value) -> bool {
    let flag = |key: &str| match row.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_u64() == Some(1),
        Some(Value::String(s)) => matches!(s.trim(), "1" | "true" | "TRUE"),
        _ => false,
    };
    flag("is_delete") || flag("is_deleted") || flag("delete_status")
}

pub(super) fn clean_text_field(row: &Value, keys: &[&str]) -> String {
    for &key in keys {
        if let Some(s) = row.get(key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

pub(super) fn clean_cover_field(row: &Value, keys: &[&str]) -> String {
    for &key in keys {
        if let Some(s) = row.get(key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

pub(super) fn parse_watch_history_rows(rows: &[Value]) -> Vec<CloudWatchHistoryItem> {
    let mut parsed = Vec::with_capacity(rows.len());
    for row in rows {
        if is_deleted_history_row(row) {
            continue;
        }
        let sid = pick_id_field(row, &["book_id_str", "book_id", "series_id_str", "series_id"], 1);
        if sid.is_empty() {
            continue;
        }
        let vid_raw = pick_id_field(row, &["vid", "item_id"], 1);
        let vid = if !vid_raw.is_empty() {
            vid_raw
        } else {
            row.get("vid")
                .or_else(|| row.get("item_id"))
                .and_then(|v| v.as_str().map(str::trim).map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())))
                .filter(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
                .unwrap_or_default()
        };
        if vid.is_empty() {
            continue;
        }
        let vid_index = row.get("vid_index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let pos_ms = row
            .get("current_play_position")
            .or_else(|| row.get("current_play_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let dur_ms = row
            .get("duration")
            .or_else(|| row.get("current_total_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let raw_ts = row
            .get("read_timestamp_ms")
            .or_else(|| row.get("last_watch_time"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let updated_at = if raw_ts > 0 && raw_ts < 10_000_000_000 {
            raw_ts * 1000
        } else {
            raw_ts
        };
        let total = row
            .get("episode_cnt")
            .or_else(|| row.get("episode_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        parsed.push(CloudWatchHistoryItem {
            series_id: sid,
            series_title: clean_text_field(row, &["series_title", "book_name", "title"]),
            cover: clean_cover_field(row, &["series_cover_url", "thumb_url", "cover"]),
            vid,
            vid_index,
            current_time: (pos_ms / 1000.0).max(0.0),
            duration: (dur_ms / 1000.0).max(0.0),
            updated_at,
            total,
        });
    }
    parsed.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let mut seen = HashSet::new();
    parsed.retain(|item| seen.insert(item.series_id.clone()));
    parsed
}

pub(super) fn parse_read_history_payload(payload: &Value) -> Result<(Vec<CloudWatchHistoryItem>, bool), String> {
    let data = payload
        .get("data")
        .filter(|v| v.is_object())
        .ok_or_else(|| "APP 观看记录格式已变化".to_string())?;
    let rows = data
        .get("data_list")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "APP 观看记录格式已变化".to_string())?;
    let has_more = data
        .get("has_more")
        .or_else(|| payload.get("has_more"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok((parse_watch_history_rows(rows), has_more))
}

pub(super) fn parse_read_progress_history_payload(payload: &Value) -> Result<Vec<CloudWatchHistoryItem>, String> {
    let rows = payload
        .get("data")
        .and_then(|d| d.get("video_data").or_else(|| d.get("data_list")))
        .or_else(|| payload.get("video_data"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| "APP 播放进度格式已变化".to_string())?;
    Ok(parse_watch_history_rows(rows))
}

pub(super) fn merge_cloud_watch_history(
    history_rows: Option<Vec<CloudWatchHistoryItem>>,
    progress_rows: Option<Vec<CloudWatchHistoryItem>>,
) -> Vec<CloudWatchHistoryItem> {
    let history_readable = history_rows.is_some();
    let mut by_series: HashMap<String, CloudWatchHistoryItem> = HashMap::new();
    if let Some(rows) = history_rows {
        for row in rows {
            by_series.insert(row.series_id.clone(), row);
        }
    }
    if let Some(rows) = progress_rows {
        for row in rows {
            if history_readable {
                // Only enrich entries still present in read_history; do not resurrect deleted history rows.
                if let Some(existing) = by_series.get_mut(&row.series_id) {
                    if row.updated_at >= existing.updated_at {
                        let series_title = if !existing.series_title.is_empty() {
                            existing.series_title.clone()
                        } else {
                            row.series_title
                        };
                        let cover = if !existing.cover.is_empty() {
                            existing.cover.clone()
                        } else {
                            row.cover
                        };
                        let total = if row.total > 0 { row.total } else { existing.total };
                        *existing = CloudWatchHistoryItem {
                            series_title,
                            cover,
                            total,
                            ..row
                        };
                    }
                }
            } else {
                match by_series.get(&row.series_id) {
                    Some(old) if old.updated_at > row.updated_at => {}
                    Some(old) => {
                        let series_title = if !old.series_title.is_empty() {
                            old.series_title.clone()
                        } else {
                            row.series_title
                        };
                        let cover = if !old.cover.is_empty() {
                            old.cover.clone()
                        } else {
                            row.cover
                        };
                        let total = if row.total > 0 { row.total } else { old.total };
                        by_series.insert(
                            row.series_id.clone(),
                            CloudWatchHistoryItem {
                                series_title,
                                cover,
                                total,
                                ..row
                            },
                        );
                    }
                    None => {
                        by_series.insert(row.series_id.clone(), row);
                    }
                }
            }
        }
    }
    let mut all: Vec<CloudWatchHistoryItem> = by_series.into_values().collect();
    all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    all
}

pub(super) fn build_history_upsert_payload(
    series_id: &str,
    vid: &str,
    vid_index: u32,
    play_ms: u64,
    read_ms: u64,
    update_ms: u64,
) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(series_id, 1, 30) {
        return Err("无效的剧集编号".to_string());
    }
    let vid_clean = if is_valid_numeric_id(vid, 1, 30) { vid } else { "0" };
    let safe_index = vid_index.max(1);
    let safe_play_ms = play_ms.max(1000);
    let safe_read_ms = if read_ms > 0 { read_ms } else { update_ms };
    let raw = format!(
        r#"{{"update_datas":[{{"book_id":{series_id},"book_type":2,"vid":{vid_clean},"vid_index":{safe_index},"current_play_position":{safe_play_ms},"player_accumulate_total_time":{safe_play_ms},"read_timestamp_ms":{safe_read_ms},"update_timestamp_ms":{update_ms},"is_delete":false}}]}}"#
    );
    Ok(raw.into_bytes())
}

pub(super) struct HistoryDeleteEntry {
    pub(super) series_id: String,
    pub(super) vid: String,
    pub(super) vid_index: u32,
    pub(super) current_time: f64,
    pub(super) updated_at: u64,
}

pub(super) fn build_history_delete_payload(entries: &[HistoryDeleteEntry], update_ms: u64) -> Result<Vec<u8>, String> {
    let mut serialized = Vec::new();
    let mut seen = HashSet::new();
    for item in entries {
        let sid = item.series_id.trim();
        if !is_valid_numeric_id(sid, 1, 30) || !seen.insert(sid.to_string()) {
            continue;
        }
        let vid_trim = item.vid.trim();
        let vid_clean = if is_valid_numeric_id(vid_trim, 1, 30) {
            vid_trim
        } else {
            "0"
        };
        let play_ms = if item.current_time.is_finite() && item.current_time > 0.0 {
            (item.current_time * 1000.0).round() as u64
        } else {
            0
        };
        let read_ms = if item.updated_at > 0 {
            item.updated_at
        } else {
            update_ms
        };
        serialized.push(format!(
            r#"{{"book_id":{sid},"book_type":2,"vid":{vid_clean},"vid_index":{},"current_play_position":{play_ms},"player_accumulate_total_time":{play_ms},"read_timestamp_ms":{read_ms},"update_timestamp_ms":{update_ms},"is_delete":true,"use_soft_delete":true}}"#,
            item.vid_index
        ));
    }
    if serialized.is_empty() {
        return Err("请选择要删除的云端观看记录".to_string());
    }
    Ok(format!(r#"{{"update_datas":[{}]}}"#, serialized.join(",")).into_bytes())
}

struct InternalWatchHistory {
    items: Vec<CloudWatchHistoryItem>,
    cloud_history_rows: Vec<CloudWatchHistoryItem>,
    history_readable: bool,
    history_complete: bool,
    warning: Option<String>,
}

async fn fetch_cloud_watch_history_internal(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<InternalWatchHistory, String> {
    let history_fut = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/read_history/list/v1/",
        &[
            ("book_type", "2"),
            ("limit", "0"),
            ("offset", "0"),
            ("last_min_read_timestamp_ms", "0"),
            ("full_field", "true"),
            ("is_first_load", "true"),
            ("query_soft_deleted", "false"),
        ],
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    );
    let progress_fut = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/read_progress/list/v1/",
        &[("book_types", "2"), ("limit", "50")],
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    );
    let (hist_res, prog_res) = tokio::join!(history_fut, progress_fut);

    let parsed_hist = match hist_res {
        Ok(val) => parse_read_history_payload(&val),
        Err(e) => Err(e.message),
    };
    let parsed_prog = match prog_res {
        Ok(val) => parse_read_progress_history_payload(&val),
        Err(e) => Err(e.message),
    };

    if let (Err(h_err), Err(_p_err)) = (&parsed_hist, &parsed_prog) {
        return Err(h_err.clone());
    }

    let (history_rows_opt, history_readable, history_complete, cloud_history_rows) = match parsed_hist {
        Ok((rows, has_more)) => (Some(rows.clone()), true, !has_more, rows),
        Err(err) => {
            eprintln!("[CloudSync] read_history/list failed: {err}");
            (None, false, false, Vec::new())
        }
    };
    let progress_rows_opt = match parsed_prog {
        Ok(rows) => Some(rows),
        Err(err) => {
            eprintln!("[CloudSync] read_progress/list failed: {err}");
            None
        }
    };

    let warning = if !history_readable {
        Some("观看历史暂时无法读取，已展示播放进度记录".to_string())
    } else if progress_rows_opt.is_none() {
        Some("最新播放进度暂时无法读取".to_string())
    } else {
        None
    };

    let mut merged = merge_cloud_watch_history(history_rows_opt, progress_rows_opt);
    merged.truncate(100);
    Ok(InternalWatchHistory {
        items: merged,
        cloud_history_rows,
        history_readable,
        history_complete,
        warning,
    })
}

pub async fn fetch_cloud_watch_history(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<CloudWatchHistorySnapshot, String> {
    let internal = fetch_cloud_watch_history_internal(client, devices, cookie).await?;
    Ok(CloudWatchHistorySnapshot {
        signed_in: true,
        items: internal.items,
        warning: internal.warning,
    })
}

pub async fn delete_cloud_watch_history(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_ids: &[String],
) -> DeleteHistoryResult {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for raw in series_ids {
        let sid = raw.trim();
        if is_valid_numeric_id(sid, 1, 30) && seen.insert(sid.to_string()) {
            ids.push(sid.to_string());
            if ids.len() >= 50 {
                break;
            }
        }
    }
    if ids.is_empty() {
        return DeleteHistoryResult {
            ok: false,
            signed_in: true,
            confirmed: false,
            deleted_ids: Vec::new(),
            remaining_ids: Vec::new(),
            items: Vec::new(),
            error: Some("请选择要删除的云端观看记录".to_string()),
        };
    }

    let before_map: HashMap<String, CloudWatchHistoryItem> =
        match fetch_cloud_watch_history_internal(client, devices, cookie).await {
            Ok(snap) => snap
                .items
                .into_iter()
                .map(|row| (row.series_id.clone(), row))
                .collect(),
            Err(_) => HashMap::new(),
        };

    let entries: Vec<HistoryDeleteEntry> = ids
        .iter()
        .map(|sid| {
            if let Some(row) = before_map.get(sid) {
                HistoryDeleteEntry {
                    series_id: sid.clone(),
                    vid: row.vid.clone(),
                    vid_index: row.vid_index,
                    current_time: row.current_time,
                    updated_at: row.updated_at,
                }
            } else {
                HistoryDeleteEntry {
                    series_id: sid.clone(),
                    vid: "0".to_string(),
                    vid_index: 0,
                    current_time: 0.0,
                    updated_at: 0,
                }
            }
        })
        .collect();

    let payload = match build_history_delete_payload(&entries, now_ms()) {
        Ok(bytes) => bytes,
        Err(err) => {
            return DeleteHistoryResult {
                ok: false,
                signed_in: true,
                confirmed: false,
                deleted_ids: Vec::new(),
                remaining_ids: ids,
                items: Vec::new(),
                error: Some(err),
            };
        }
    };

    let write_err = send_account_request(
        client,
        devices,
        "/reading/bookapi/read_history/update/v1/",
        &[],
        Some(payload),
        cookie,
    )
    .await
    .err();

    if let Some(ref err) = write_err {
        eprintln!("[CloudSync] delete_cloud_watch_history write failed: {err}");
    }

    let after = match fetch_cloud_watch_history_internal(client, devices, cookie).await {
        Ok(snap) => snap,
        Err(err) => {
            return DeleteHistoryResult {
                ok: false,
                signed_in: true,
                confirmed: false,
                deleted_ids: Vec::new(),
                remaining_ids: ids,
                items: Vec::new(),
                error: Some(write_err.unwrap_or(err)),
            };
        }
    };

    let remaining_set: HashSet<&str> = if after.history_readable {
        after
            .cloud_history_rows
            .iter()
            .map(|r| r.series_id.as_str())
            .collect()
    } else {
        HashSet::new()
    };
    let remaining_ids: Vec<String> = if after.history_readable {
        ids.iter()
            .filter(|id| remaining_set.contains(id.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let deleted_ids: Vec<String> = if after.history_complete {
        ids.iter()
            .filter(|id| !remaining_set.contains(id.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let confirmed = write_err.is_none() && after.history_complete && remaining_ids.is_empty();
    let effective_ok = confirmed || (write_err.is_none() && after.history_readable && remaining_ids.is_empty());

    DeleteHistoryResult {
        ok: effective_ok,
        signed_in: true,
        confirmed,
        deleted_ids: if effective_ok && deleted_ids.is_empty() {
            ids.clone()
        } else {
            deleted_ids
        },
        remaining_ids: remaining_ids.clone(),
        items: after.items,
        error: if effective_ok {
            None
        } else {
            Some(write_err.unwrap_or_else(|| {
                if !remaining_ids.is_empty() {
                    "云端观看记录未确认删除，请刷新后重试".to_string()
                } else {
                    "读取云端观看记录不完整，未确认删除".to_string()
                }
            }))
        },
    }
}

pub async fn fetch_cloud_progress_list(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<Vec<CloudProgress>, String> {
    let json = send_account_request(
        client,
        devices,
        "/reading/bookapi/read_progress/list/v1/",
        &[("book_types", "2"), ("limit", "50")],
        None,
        cookie,
    )
    .await?;

    let rows = json
        .get("data")
        .and_then(|d| d.get("video_data").or_else(|| d.get("data_list")))
        .or_else(|| json.get("video_data"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for row in rows {
        let sid = row
            .get("book_id_str")
            .or_else(|| row.get("book_id"))
            .or_else(|| row.get("series_id"))
            .and_then(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        let vid = row
            .get("vid")
            .or_else(|| row.get("item_id"))
            .and_then(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        if sid.is_empty() || vid.is_empty() {
            continue;
        }
        let vid_index = row.get("vid_index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let pos_ms = row
            .get("current_play_position")
            .or_else(|| row.get("current_play_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let dur_ms = row
            .get("duration")
            .or_else(|| row.get("current_total_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let raw_ts = row
            .get("read_timestamp_ms")
            .or_else(|| row.get("last_watch_time"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let updated_at = if raw_ts > 0 && raw_ts < 10_000_000_000 {
            raw_ts * 1000
        } else {
            raw_ts
        };
        out.push(CloudProgress {
            series_id: sid,
            vid,
            vid_index,
            current_time: (pos_ms / 1000.0).max(0.0),
            duration: (dur_ms / 1000.0).max(0.0),
            updated_at,
        });
    }
    Ok(out)
}

