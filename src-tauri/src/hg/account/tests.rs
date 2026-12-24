use super::client::check_account_payload_ok;
use super::history::{
    build_history_delete_payload, build_history_upsert_payload, merge_cloud_watch_history,
    parse_read_history_payload, parse_read_progress_history_payload, HistoryDeleteEntry,
};
use super::reactions::{
    build_folder_detail_payload, build_folder_remove_payload, build_series_like_payload,
    merge_favorite_entries, parse_folder_items, parse_liked_series_ids, parse_shelf_favorites,
};
use serde_json::{json, Value};

#[test]
fn builds_series_like_payload_matching_contract() {
    let bytes = build_series_like_payload("7412345678901234567", Some("7498765432109876543"), true).unwrap();
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["action_type"], 3);
    assert_eq!(v["object_type"], 6);
    assert_eq!(v["object_id"], "7498765432109876543");
    assert_eq!(v["book_id"], "7412345678901234567");
    assert_eq!(v["video_id"], "7498765432109876543");

    let unlike = build_series_like_payload("7412345678901234567", None, false).unwrap();
    let u: Value = serde_json::from_slice(&unlike).unwrap();
    assert_eq!(u["action_type"], 4);
    assert_eq!(u["object_id"], "7412345678901234567");
}

#[test]
fn preserves_19_digit_folder_id_in_raw_json_payloads() {
    let fid = "7456789012345678901";
    let detail = String::from_utf8(build_folder_detail_payload(fid, 20, 10).unwrap()).unwrap();
    assert!(detail.contains(&format!(r#""folder_id":{fid}"#)));
    assert!(!detail.contains(&format!(r#""folder_id":"{fid}""#)));

    let remove = String::from_utf8(
        build_folder_remove_payload("7411111111111111111", &[fid.to_string()], 4, 5).unwrap(),
    )
    .unwrap();
    assert!(remove.contains(&format!(r#""folder_id":{fid}"#)));
    assert!(remove.contains(r#""operate_type":2"#));
    assert!(remove.contains(r#""content_type":4"#));
    assert!(remove.contains(r#""book_type":5"#));
}

#[test]
fn parses_shelf_folders_and_likes_with_large_integers() {
    let shelf = json!({
        "code": 0,
        "data": {
            "video_shelf_info": [
                { "video_data": { "series_id": 7456789012345678901u64, "title": "测试剧" }, "book_type": 2, "content_type": 1 }
            ]
        }
    });
    let parsed_shelf = parse_shelf_favorites(&shelf).unwrap();
    assert_eq!(parsed_shelf.len(), 1);
    assert_eq!(parsed_shelf[0].series_id, "7456789012345678901");
    assert!(parsed_shelf[0].on_shelf);

    let empty_shelf = json!({ "code": 0, "data": { "video_shelf_info": null } });
    assert!(parse_shelf_favorites(&empty_shelf).unwrap().is_empty());

    let folder = json!({
        "code": 0,
        "data": {
            "items": [{
                "item_id": 7499999999999999999u64,
                "book_type": 5,
                "content_type": 4,
                "video_detail": {
                    "video_data": { "series_id": 7456789012345678901u64 }
                }
            }],
            "has_more": false
        }
    });
    let (items, has_more, _) = parse_folder_items(&folder, "7488888888888888888");
    assert!(!has_more);
    assert_eq!(items[0].series_id, "7456789012345678901");
    assert_eq!(items[0].item_id, "7499999999999999999");

    let merged = merge_favorite_entries(parsed_shelf, items);
    assert_eq!(merged.len(), 1);
    assert!(merged[0].on_shelf);
    assert_eq!(merged[0].folder_ids, vec!["7488888888888888888"]);
    assert_eq!(merged[0].memberships[0].content_type, 4);
    assert_eq!(merged[0].memberships[0].book_type, 5);

    let likes = json!({
        "code": 0,
        "data": {
            "mixed_data_list": [{
                "video_data": {
                    "video_detail": { "series_id_str": "7412345678901234567" }
                }
            }],
            "has_more": true,
            "next_offset": 100
        }
    });
    let (like_ids, more, next) = parse_liked_series_ids(&likes);
    assert_eq!(like_ids, vec!["7412345678901234567"]);
    assert!(more);
    assert_eq!(next, 100);
}

#[test]
fn checks_nested_data_error_code_and_message() {
    assert!(check_account_payload_ok(&json!({"code": 0, "data": {"error_code": 0}}), "/test").is_ok());
    assert!(check_account_payload_ok(&json!({"code": 0, "message": "请求成功", "data": {}}), "/test").is_ok());
    assert!(check_account_payload_ok(&json!({"message": "请求成功", "data": {}}), "/test").is_ok());
    assert!(check_account_payload_ok(&json!({"code": 0, "data": {"error_code": 1001}}), "/test").is_err());
    assert!(check_account_payload_ok(&json!({"code": 1002, "message": "未登录"}), "/test").is_err());
    assert!(check_account_payload_ok(&json!({"message": "error", "data": {"description": "未登录"}}), "/test").is_err());
}

#[test]
fn builds_and_merges_cloud_watch_history_correctly() {
    let sid = "7456789012345678901";
    let vid = "7498765432109876543";
    let upsert = String::from_utf8(
        build_history_upsert_payload(sid, vid, 5, 45_000, 1_700_000_000_000, 1_700_000_001_000).unwrap(),
    )
    .unwrap();
    assert!(upsert.contains(&format!(r#""book_id":{sid}"#)));
    assert!(upsert.contains(&format!(r#""vid":{vid}"#)));
    assert!(upsert.contains(r#""is_delete":false"#));

    let del = String::from_utf8(
        build_history_delete_payload(
            &[HistoryDeleteEntry {
                series_id: sid.to_string(),
                vid: vid.to_string(),
                vid_index: 5,
                current_time: 45.0,
                updated_at: 1_700_000_000_000,
            }],
            1_700_000_002_000,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(del.contains(&format!(r#""book_id":{sid}"#)));
    assert!(del.contains(r#""is_delete":true,"use_soft_delete":true"#));

    let hist_json = json!({
        "code": 0,
        "data": {
            "has_more": false,
            "data_list": [
                {
                    "book_id": 7456789012345678901u64,
                    "series_title": "测试短剧A",
                    "series_cover_url": "https://p3.douyinpic.com/a.jpg",
                    "vid": 7498765432109876543u64,
                    "vid_index": 3,
                    "current_play_position": 12000,
                    "duration": 90000,
                    "episode_cnt": 60,
                    "read_timestamp_ms": 1700000000000u64,
                    "is_delete": false
                },
                {
                    "book_id": 7456789012345678999u64,
                    "series_title": "已删剧集",
                    "vid": 7498765432109876999u64,
                    "vid_index": 1,
                    "is_delete": true
                }
            ]
        }
    });
    let (hist_rows, has_more) = parse_read_history_payload(&hist_json).unwrap();
    assert!(!has_more);
    assert_eq!(hist_rows.len(), 1);
    assert_eq!(hist_rows[0].series_id, sid);

    let prog_json = json!({
        "code": 0,
        "data": {
            "video_data": [
                {
                    "book_id": 7456789012345678901u64,
                    "vid": 7498765432109876544u64,
                    "vid_index": 4,
                    "current_play_position": 25000,
                    "duration": 95000,
                    "read_timestamp_ms": 1700000005000u64
                },
                {
                    "book_id": 7456789012345678999u64,
                    "vid": 7498765432109876999u64,
                    "vid_index": 1,
                    "current_play_position": 5000,
                    "read_timestamp_ms": 1700000009000u64
                }
            ]
        }
    });
    let prog_rows = parse_read_progress_history_payload(&prog_json).unwrap();
    let merged = merge_cloud_watch_history(Some(hist_rows), Some(prog_rows));
    // Deleted series 7456789012345678999 must not be resurrected; existing series gets newer ep 4 while preserving title/cover/total
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].series_id, sid);
    assert_eq!(merged[0].series_title, "测试短剧A");
    assert_eq!(merged[0].cover, "https://p3.douyinpic.com/a.jpg");
    assert_eq!(merged[0].vid_index, 4);
    assert_eq!(merged[0].total, 60);
    assert_eq!(merged[0].current_time, 25.0);
}
