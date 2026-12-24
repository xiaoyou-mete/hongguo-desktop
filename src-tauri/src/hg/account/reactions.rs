// SPDX-License-Identifier: GPL-3.0-only
// Account shelf favorites, custom folders, and series like/unlike endpoints.

use super::client::{
    fetch_passport_user_id, is_valid_numeric_id, pick_id_field, pick_positive_u32,
    send_account_request, send_account_request_with_hosts, AccountHttpError,
};
use super::sign_v3::now_ms;
use super::{
    AccountReactionStatus, ReactionActionResult, ACCOUNT_HOSTS, ACCOUNT_LIKE_HOSTS,
    ACCOUNT_READ_HOSTS,
};
use crate::hg::device::DeviceManager;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub(super) struct FolderMembership {
    folder_id: String,
    item_id: String,
    pub(super) content_type: u32,
    pub(super) book_type: u32,
}

#[derive(Debug, Clone)]
pub(super) struct FavoriteEntry {
    pub(super) series_id: String,
    pub(super) item_id: String,
    pub(super) on_shelf: bool,
    pub(super) folder_ids: Vec<String>,
    pub(super) memberships: Vec<FolderMembership>,
}

#[derive(Debug, Clone)]
struct FavoritesSnapshot {
    entries: Vec<FavoriteEntry>,
    shelf_ok: bool,
    complete: bool,
    warning: Option<String>,
}


pub(super) fn parse_shelf_favorites(payload: &Value) -> Result<Vec<FavoriteEntry>, String> {
    let Some(data) = payload.get("data").filter(|v| !v.is_null()) else {
        return Ok(Vec::new());
    };
    let Some(data_obj) = data.as_object() else {
        return Err("官方收藏数据格式已变化".to_string());
    };
    if !data_obj.contains_key("video_shelf_info") {
        return Err("官方收藏数据格式已变化".to_string());
    }
    let rows = match data_obj.get("video_shelf_info") {
        Some(Value::Array(arr)) => arr,
        Some(Value::Null) | None => return Ok(Vec::new()),
        _ => return Err("官方收藏数据格式已变化".to_string()),
    };

    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        let video = row
            .get("video_data")
            .filter(|v| v.is_object())
            .unwrap_or(row);
        let sid = pick_id_field(video, &["series_id_str", "series_id"], 1);
        let sid = if sid.is_empty() {
            pick_id_field(row, &["series_id_str", "series_id", "book_id_str", "book_id"], 1)
        } else {
            sid
        };
        if sid.is_empty() || !seen.insert(sid.clone()) {
            continue;
        }
        let item_id = pick_id_field(
            row,
            &["book_id_str", "book_id", "series_id_str", "series_id"],
            1,
        );
        entries.push(FavoriteEntry {
            item_id: if item_id.is_empty() { sid.clone() } else { item_id },
            series_id: sid,
            on_shelf: true,
            folder_ids: Vec::new(),
            memberships: Vec::new(),
        });
    }
    Ok(entries)
}

pub(super) fn parse_folder_ids(payload: &Value) -> (Vec<String>, bool, Option<u64>) {
    let Some(data) = payload.get("data").filter(|v| v.is_object()) else {
        return (Vec::new(), false, None);
    };
    let mut ids = Vec::new();
    if let Some(folders) = data.get("folders").and_then(|v| v.as_array()) {
        for row in folders {
            let fid = pick_id_field(row, &["folder_id_str", "folder_id"], 1);
            if !fid.is_empty() {
                ids.push(fid);
            }
        }
    }
    let has_more = data.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
    let next_offset = data.get("next_offset").and_then(|v| v.as_u64());
    (ids, has_more, next_offset)
}

pub(super) fn build_folder_detail_payload(folder_id: &str, offset: u64, limit: u64) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(folder_id, 1, 30) {
        return Err("收藏夹编号无效".to_string());
    }
    Ok(format!(
        r#"{{"folder_id":{folder_id},"offset":{offset},"limit":{limit},"has_detail":true}}"#
    )
    .into_bytes())
}

pub(super) fn parse_folder_items(payload: &Value, folder_id: &str) -> (Vec<FavoriteEntry>, bool, Option<u64>) {
    let Some(data) = payload.get("data").filter(|v| v.is_object()) else {
        return (Vec::new(), false, None);
    };
    let mut entries = Vec::new();
    if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
        for row in items {
            let video = row.get("video_detail").filter(|v| v.is_object());
            let video_data = video.and_then(|v| v.get("video_data")).filter(|v| v.is_object());
            let mut sid = video_data
                .map(|vd| pick_id_field(vd, &["series_id_str", "series_id", "book_id_str", "book_id"], 1))
                .unwrap_or_default();
            if sid.is_empty() {
                sid = video
                    .map(|v| pick_id_field(v, &["series_id_str", "series_id", "book_id_str", "book_id"], 1))
                    .unwrap_or_default();
            }
            if sid.is_empty() {
                sid = pick_id_field(row, &["series_id_str", "series_id", "book_id_str", "book_id"], 1);
            }
            if sid.is_empty() {
                continue;
            }
            let item_id = pick_id_field(row, &["item_id_str", "item_id", "book_id_str", "book_id"], 1);
            let item_id = if item_id.is_empty() { sid.clone() } else { item_id };
            let book_type = pick_positive_u32(row, &["book_type"])
                .max(video.map(|v| pick_positive_u32(v, &["book_type"])).unwrap_or(0))
                .max(2);
            let content_type = pick_positive_u32(row, &["content_type"])
                .max(video.map(|v| pick_positive_u32(v, &["content_type"])).unwrap_or(0))
                .max(1);
            entries.push(FavoriteEntry {
                series_id: sid,
                item_id: item_id.clone(),
                on_shelf: false,
                folder_ids: vec![folder_id.to_string()],
                memberships: vec![FolderMembership {
                    folder_id: folder_id.to_string(),
                    item_id,
                    content_type,
                    book_type,
                }],
            });
        }
    }
    let has_more = data.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
    let next_offset = data.get("next_offset").and_then(|v| v.as_u64());
    (entries, has_more, next_offset)
}

pub(super) fn merge_favorite_entries(shelf: Vec<FavoriteEntry>, folder_rows: Vec<FavoriteEntry>) -> Vec<FavoriteEntry> {
    let mut by_id: HashMap<String, FavoriteEntry> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for row in shelf.into_iter().chain(folder_rows.into_iter()) {
        if let Some(existing) = by_id.get_mut(&row.series_id) {
            if row.on_shelf {
                existing.on_shelf = true;
            }
            if existing.item_id.is_empty() && !row.item_id.is_empty() {
                existing.item_id = row.item_id;
            }
            for fid in row.folder_ids {
                if !existing.folder_ids.contains(&fid) {
                    existing.folder_ids.push(fid);
                }
            }
            for mem in row.memberships {
                if !existing
                    .memberships
                    .iter()
                    .any(|m| m.folder_id == mem.folder_id && m.item_id == mem.item_id)
                {
                    existing.memberships.push(mem);
                }
            }
        } else {
            order.push(row.series_id.clone());
            by_id.insert(row.series_id.clone(), row);
        }
    }
    order.into_iter().filter_map(|id| by_id.remove(&id)).collect()
}

pub(super) fn parse_liked_series_ids(payload: &Value) -> (Vec<String>, bool, u64) {
    let Some(data) = payload.get("data").filter(|v| v.is_object()) else {
        return (Vec::new(), false, 0);
    };
    let mut ids = Vec::new();
    if let Some(rows) = data.get("mixed_data_list").and_then(|v| v.as_array()) {
        for row in rows {
            let Some(video) = row.get("video_data").filter(|v| v.is_object()) else {
                continue;
            };
            let detail = video.get("video_detail").filter(|v| v.is_object());
            let mut sid = detail
                .map(|d| pick_id_field(d, &["series_id_str", "series_id"], 6))
                .unwrap_or_default();
            if sid.is_empty() {
                sid = pick_id_field(video, &["series_id_str", "series_id"], 6);
            }
            if !sid.is_empty() {
                ids.push(sid);
            }
        }
    }
    let has_more = data.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
    let next_offset = data.get("next_offset").and_then(|v| v.as_u64()).unwrap_or(0);
    (ids, has_more, next_offset)
}

pub(super) fn build_series_like_payload(series_id: &str, video_id: Option<&str>, liked: bool) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(series_id, 6, 30) {
        return Err("剧集编号无效".to_string());
    }
    let vid = video_id
        .map(str::trim)
        .filter(|v| is_valid_numeric_id(v, 6, 30))
        .unwrap_or(series_id);
    let payload = json!({
        "action_type": if liked { 3 } else { 4 },
        "object_type": 6,
        "object_id": vid,
        "book_id": series_id,
        "video_id": vid,
        "action_category": 0,
        "action_reason_remark": "",
        "has_aigc_content": false,
        "modify_count": 1,
        "business_param": {
            "shark_param": {
                "enter_from": "ShortSeriesDetailActivity",
                "previous_page": "MainFragmentActivity",
                "page_list": "MainFragmentActivity,ShortSeriesDetailActivity",
            }
        }
    });
    serde_json::to_vec(&payload).map_err(|e| e.to_string())
}

pub(super) fn build_favorite_update_payload(series_id: &str, favorite: bool, modify_time: u64) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(series_id, 1, 30) {
        return Err("红果收藏剧集编号无效".to_string());
    }
    let mut entry = json!({
        "book_id": series_id,
        "book_type": 2,
        "modify_time": modify_time,
        "video_shelf_operate_type": if favorite { 0 } else { 1 },
    });
    if !favorite {
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("group_name".to_string(), Value::String(String::new()));
        }
    }
    let payload = if favorite {
        json!({
            "is_cancelled": false,
            "shark_extra": {
                "enter_from": "MainFragmentActivity",
                "previous_page": "",
                "page_list": "MainFragmentActivity",
                "is_active_behavior": "true",
                "inactive_type": "0",
            },
            "update_bookshelf_video_list": [entry],
        })
    } else {
        json!({
            "is_cancelled": false,
            "update_bookshelf_video_list": [entry],
        })
    };
    serde_json::to_vec(&payload).map_err(|e| e.to_string())
}

pub(super) fn build_folder_remove_payload(
    item_id: &str,
    folder_ids: &[String],
    content_type: u32,
    book_type: u32,
) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(item_id, 1, 30) {
        return Err("收藏条目编号无效".to_string());
    }
    let item_json = serde_json::to_string(item_id).map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    let mut seen = HashSet::new();
    for fid in folder_ids {
        if is_valid_numeric_id(fid, 1, 30) && seen.insert(fid.as_str()) {
            ops.push(format!(
                r#"{{"operate_type":2,"item_id":{item_json},"folder_id":{fid},"book_type":{},"content_type":{}}}"#,
                book_type.max(1),
                content_type.max(1),
            ));
        }
    }
    if ops.is_empty() {
        return Err("未找到收藏夹成员关系".to_string());
    }
    Ok(format!(r#"{{"operators":[{}]}}"#, ops.join(",")).into_bytes())
}

async fn fetch_shelf_favorites(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    user_id: Option<&str>,
) -> Result<Vec<FavoriteEntry>, AccountHttpError> {
    let params_owned: Vec<(&str, &str)> = match user_id {
        Some(uid) if !uid.is_empty() => vec![("target_user_id", uid)],
        _ => vec![],
    };
    let list_res = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/bookshelf/video/list/v1/",
        &params_owned,
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    )
    .await;
    if let Ok(json) = list_res {
        if let Ok(entries) = parse_shelf_favorites(&json) {
            return Ok(entries);
        }
    }
    let info_json = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/bookshelf/video/info/v1/",
        &[],
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    )
    .await?;
    parse_shelf_favorites(&info_json).map_err(AccountHttpError::msg)
}

async fn fetch_folder_favorites(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> (Vec<FavoriteEntry>, bool, Option<String>) {
    let mut folder_ids = Vec::new();
    let mut offset: u64 = 0;
    let mut list_complete = false;
    let mut list_error: Option<AccountHttpError> = None;

    for _ in 0..50 {
        let payload = match serde_json::to_vec(&json!({
            "offset": offset,
            "count": 20,
            "preview_items_limit": 0,
            "has_detail": false,
        })) {
            Ok(b) => b,
            Err(e) => {
                list_error = Some(AccountHttpError::msg(e.to_string()));
                break;
            }
        };
        match send_account_request_with_hosts(
            client,
            devices,
            "/reading/distribution/bookshelf_folder/list/v1/",
            &[],
            Some(payload),
            cookie,
            ACCOUNT_HOSTS,
        )
        .await
        {
            Ok(json) => {
                let (page_ids, has_more, next_offset) = parse_folder_ids(&json);
                folder_ids.extend(page_ids);
                if !has_more {
                    list_complete = true;
                    break;
                }
                match next_offset {
                    Some(next) if next > offset => offset = next,
                    _ => {
                        list_error = Some(AccountHttpError::msg("收藏夹列表分页数据无效"));
                        break;
                    }
                }
            }
            Err(e) => {
                if matches!(e.status, Some(404 | 405)) {
                    // Server does not expose bookshelf folders; treat as empty cleanly.
                    return (Vec::new(), true, None);
                }
                list_error = Some(e);
                break;
            }
        }
    }

    if !list_complete {
        return (
            Vec::new(),
            false,
            Some(list_error.map(|e| e.message).unwrap_or_else(|| "收藏夹读取超时".to_string())),
        );
    }

    let mut all_items = Vec::new();
    let mut complete = true;
    let mut first_warning: Option<String> = None;
    for fid in folder_ids {
        let mut item_offset: u64 = 0;
        let mut limit: u64 = 20;
        let mut folder_ok = false;
        for _ in 0..200 {
            let payload = match build_folder_detail_payload(&fid, item_offset, limit) {
                Ok(b) => b,
                Err(e) => {
                    first_warning.get_or_insert(e);
                    break;
                }
            };
            match send_account_request_with_hosts(
                client,
                devices,
                "/reading/distribution/bookshelf_folder/detail/v1/",
                &[],
                Some(payload),
                cookie,
                ACCOUNT_HOSTS,
            )
            .await
            {
                Ok(json) => {
                    let (page_items, has_more, next_offset) = parse_folder_items(&json, &fid);
                    all_items.extend(page_items);
                    if !has_more {
                        folder_ok = true;
                        break;
                    }
                    match next_offset {
                        Some(next) if next > item_offset => item_offset = next,
                        _ => {
                            first_warning.get_or_insert_with(|| "收藏夹分页数据无效".to_string());
                            break;
                        }
                    }
                }
                Err(e) => {
                    if e.is_retryable() && limit > 5 {
                        limit = (limit / 2).max(5);
                        continue;
                    }
                    first_warning.get_or_insert(e.message);
                    break;
                }
            }
        }
        if !folder_ok {
            complete = false;
        }
    }

    (all_items, complete, first_warning)
}

async fn fetch_favorites_snapshot(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<FavoritesSnapshot, String> {
    let user_id = fetch_passport_user_id(client, cookie).await;
    let (shelf_res, folder_res) = tokio::join!(
        fetch_shelf_favorites(client, devices, cookie, user_id.as_deref()),
        fetch_folder_favorites(client, devices, cookie),
    );
    let (folder_rows, folder_complete, folder_warning) = folder_res;
    let (shelf_rows, shelf_warning) = match shelf_res {
        Ok(rows) => (rows, None),
        Err(e) => (Vec::new(), Some(e.message)),
    };
    let entries = merge_favorite_entries(shelf_rows, folder_rows);
    if entries.is_empty() {
        if let Some(ref err) = shelf_warning {
            return Err(err.clone());
        }
    }
    let warning = match (shelf_warning.as_ref(), folder_warning.as_ref()) {
        (Some(s), Some(f)) => Some(format!("{s}；{f}")),
        (Some(s), None) => Some(s.clone()),
        (None, Some(f)) => Some(f.clone()),
        (None, None) => None,
    };
    Ok(FavoritesSnapshot {
        entries,
        shelf_ok: shelf_warning.is_none(),
        complete: shelf_warning.is_none() && folder_complete,
        warning,
    })
}

async fn fetch_liked_series_ids(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    target_series_id: Option<&str>,
) -> Result<HashSet<String>, String> {
    let mut liked = HashSet::new();
    let mut offset: u64 = 0;
    for _ in 0..5 {
        let offset_str = offset.to_string();
        let json = send_account_request_with_hosts(
            client,
            devices,
            "/reading/ugc/action/mget/v",
            &[
                ("object_type_list", "6,15,10"),
                ("action_type", "3"),
                ("offset", &offset_str),
                ("count", "100"),
            ],
            None,
            cookie,
            ACCOUNT_LIKE_HOSTS,
        )
        .await
        .map_err(|e| e.message)?;
        let (page_ids, has_more, next_offset) = parse_liked_series_ids(&json);
        let found_target = target_series_id.is_some_and(|sid| page_ids.iter().any(|id| id == sid));
        liked.extend(page_ids);
        if found_target || !has_more || next_offset <= offset {
            break;
        }
        offset = next_offset;
    }
    Ok(liked)
}

pub async fn get_series_reaction_status(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
) -> AccountReactionStatus {
    let (fav_res, like_res) = tokio::join!(
        fetch_favorites_snapshot(client, devices, cookie),
        fetch_liked_series_ids(client, devices, cookie, Some(series_id)),
    );
    let mut warnings = Vec::new();
    let (favorited, on_shelf, folder_ids, favorite_known) = match fav_res {
        Ok(snap) => {
            if let Some(w) = snap.warning {
                warnings.push(w);
            }
            if let Some(entry) = snap.entries.into_iter().find(|e| e.series_id == series_id) {
                (true, entry.on_shelf, entry.folder_ids, true)
            } else {
                (false, false, Vec::new(), snap.complete)
            }
        }
        Err(e) => {
            warnings.push(format!("读取收藏状态失败: {e}"));
            (false, false, Vec::new(), false)
        }
    };
    let (liked, like_known) = match like_res {
        Ok(ids) => (ids.contains(series_id), true),
        Err(e) => {
            warnings.push(format!("读取点赞状态失败: {e}"));
            (false, false)
        }
    };
    AccountReactionStatus {
        signed_in: true,
        series_id: series_id.to_string(),
        liked,
        favorited,
        on_shelf,
        folder_ids,
        like_known,
        favorite_known,
        warning: if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("；"))
        },
    }
}

pub async fn set_series_like(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
    video_id: Option<&str>,
    liked: bool,
) -> Result<(), String> {
    let body = build_series_like_payload(series_id, video_id, liked)?;
    match send_account_request(
        client,
        devices,
        "/novel/articleapi/do_action/v1/",
        &[],
        Some(body),
        cookie,
    )
    .await
    {
        Ok(_) => {
            eprintln!("[CloudSync] set_series_like ok sid={series_id} vid={video_id:?} liked={liked}");
            Ok(())
        }
        Err(err) => {
            eprintln!("[CloudSync] set_series_like failed sid={series_id} vid={video_id:?} liked={liked} err={err}");
            Err(err)
        }
    }
}

pub async fn set_account_favorite(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
    favorite: bool,
) -> ReactionActionResult {
    if !is_valid_numeric_id(series_id, 1, 30) {
        return ReactionActionResult {
            ok: false,
            signed_in: true,
            active: !favorite,
            confirmed: false,
            error: Some("红果收藏剧集编号无效".to_string()),
        };
    }

    let before = match fetch_favorites_snapshot(client, devices, cookie).await {
        Ok(snap) => snap,
        Err(e) => {
            return ReactionActionResult {
                ok: false,
                signed_in: true,
                active: !favorite,
                confirmed: false,
                error: Some(e),
            };
        }
    };

    let existing = before.entries.iter().find(|e| e.series_id == series_id);
    if !favorite && !before.complete && !existing.is_some_and(|e| e.on_shelf) {
        eprintln!(
            "[CloudSync] set_account_favorite refused unfavorite sid={series_id}: incomplete read ({:?})",
            before.warning
        );
        return ReactionActionResult {
            ok: false,
            signed_in: true,
            active: true,
            confirmed: false,
            error: Some(
                before
                    .warning
                    .unwrap_or_else(|| "官方收藏读取不完整，未执行取消收藏".to_string()),
            ),
        };
    }

    if favorite && existing.is_some_and(|e| e.on_shelf) {
        return ReactionActionResult {
            ok: true,
            signed_in: true,
            active: true,
            confirmed: true,
            error: None,
        };
    }
    if !favorite && existing.is_none() {
        return ReactionActionResult {
            ok: true,
            signed_in: true,
            active: false,
            confirmed: true,
            error: None,
        };
    }

    let mut write_err: Option<String> = None;
    if favorite {
        match build_favorite_update_payload(series_id, true, now_ms()) {
            Ok(payload) => {
                if let Err(e) = send_account_request(
                    client,
                    devices,
                    "/reading/bookapi/bookshelf/video/update/v1/",
                    &[],
                    Some(payload),
                    cookie,
                )
                .await
                {
                    write_err = Some(e);
                }
            }
            Err(e) => write_err = Some(e),
        }
    } else if let Some(row) = existing {
        if row.on_shelf {
            match build_favorite_update_payload(series_id, false, now_ms()) {
                Ok(payload) => {
                    if let Err(e) = send_account_request(
                        client,
                        devices,
                        "/reading/bookapi/bookshelf/video/update/v1/",
                        &[],
                        Some(payload),
                        cookie,
                    )
                    .await
                    {
                        write_err = Some(e);
                    }
                }
                Err(e) => write_err = Some(e),
            }
        }
        // Group memberships by item_id so we remove from every folder carrying this series.
        let mut by_item: HashMap<String, (Vec<String>, u32, u32)> = HashMap::new();
        for mem in &row.memberships {
            let entry = by_item
                .entry(mem.item_id.clone())
                .or_insert_with(|| (Vec::new(), mem.content_type, mem.book_type));
            if !entry.0.contains(&mem.folder_id) {
                entry.0.push(mem.folder_id.clone());
            }
        }
        for (item_id, (folder_ids, content_type, book_type)) in by_item {
            match build_folder_remove_payload(&item_id, &folder_ids, content_type, book_type) {
                Ok(payload) => {
                    if let Err(e) = send_account_request(
                        client,
                        devices,
                        "/reading/distribution/bookshelf_folder/item/update/v1/",
                        &[],
                        Some(payload),
                        cookie,
                    )
                    .await
                    {
                        write_err.get_or_insert(e);
                    }
                }
                Err(e) => {
                    write_err.get_or_insert(e);
                }
            }
        }
    }

    let after = match fetch_favorites_snapshot(client, devices, cookie).await {
        Ok(snap) => snap,
        Err(e) => {
            return ReactionActionResult {
                ok: false,
                signed_in: true,
                active: !favorite,
                confirmed: false,
                error: Some(write_err.unwrap_or(e)),
            };
        }
    };

    let matched: Vec<&FavoriteEntry> = after
        .entries
        .iter()
        .filter(|e| e.series_id == series_id)
        .collect();
    let present = !matched.is_empty();
    let on_shelf = matched.iter().any(|e| e.on_shelf);
    let confirmed = after.complete && if favorite { on_shelf } else { !present };
    // For shelf-backed toggle operations, trust a clean shelf readback even if an unrelated folder timed out.
    let had_folders_before = before
        .entries
        .iter()
        .any(|e| e.series_id == series_id && !e.folder_ids.is_empty());
    let effective_ok = if favorite {
        on_shelf
    } else {
        confirmed || (write_err.is_none() && after.shelf_ok && !present && !had_folders_before)
    };
    let effective_active = if effective_ok {
        favorite
    } else if after.complete {
        present
    } else if favorite {
        present
    } else {
        true
    };
    if !effective_ok {
        eprintln!(
            "[CloudSync] set_account_favorite unconfirmed sid={series_id} favorite={favorite} write_err={write_err:?} after_complete={} shelf_ok={} present={present} on_shelf={on_shelf} warning={:?}",
            after.complete, after.shelf_ok, after.warning
        );
    }
    ReactionActionResult {
        ok: effective_ok,
        signed_in: true,
        active: effective_active,
        confirmed,
        error: if effective_ok {
            None
        } else {
            Some(write_err.unwrap_or_else(|| {
                if favorite {
                    "加入收藏结果未确认，请稍后重试".to_string()
                } else {
                    "取消收藏结果未确认，请稍后重试".to_string()
                }
            }))
        },
    }
}

