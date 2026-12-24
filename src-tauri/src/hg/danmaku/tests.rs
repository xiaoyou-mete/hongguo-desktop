use super::comment_sign::{build_query, new_device_id};
use super::parse::{clean_control, normalize_color, parse_page};
use super::*;

#[test]
fn golden_sign_vectors_match_reference_byte_for_byte() {
    struct Vector<'a> {
        aid: &'a str,
        device_id: &'a str,
        install_id: &'a str,
        nonce_hex: &'a str,
        raw_query: &'a str,
        stamp: u64,
        stamp_ms: u64,
        x_argus: &'a str,
        x_gorgon: &'a str,
        x_khronos: &'a str,
        x_ladon: &'a str,
        x_ss_req_ticket: &'a str,
        x_ss_stub: &'a str,
    }

    let vectors = [
        Vector {
            aid: "8662",
            device_id: "1000000000000000001",
            install_id: "1000000000000000002",
            nonce_hex: "000102030405060708090a",
            raw_query: "_rticket=1760000000000&ac=wifi&aid=8662&app_name=novelread&channel=update_64&device_brand=Redmi&device_id=1000000000000000001&device_platform=android&device_type=25053RT47C&dpi=520&iid=1000000000000000002&language=zh&manifest_version_code=73532&os=android&os_api=36&os_version=16&resolution=1280%2A2772&ssmix=a&update_version_code=73532&version_code=73532&version_name=7.3.5.32",
            stamp: 1_760_000_000,
            stamp_ms: 1_760_000_000_000,
            x_argus: "PMxPj+JImxTKEfQuAsVmWpqWTSj7R16GjxCNw6yFwXz58GKP+HSxYu5VuI1vP9kqov5qlIXLiIdt0Xi6gzYWYn42PIWMmB1Eq+g5I5HBY1u/qVspZOiCnF3lb3NwSaf/5AVMwBUiPar9edA1dlgxB1+B7rlORSoCB0f92VPI2IehS/Pk1p5xtQ+NF8D5jYCLhlUKpHn0piEVcsuYT+1XAR0l",
            x_gorgon: "840420e10000ee52c7fcfe74163888622f1454edf8e8dae53a05",
            x_khronos: "1760000000",
            x_ladon: "AgMEBS29hQm9XaB7/y1OxfhGK1qUXoV+4yYWolKDMC0DpDXW",
            x_ss_req_ticket: "1760000000000",
            x_ss_stub: "",
        },
        Vector {
            aid: "8662",
            device_id: "1000000000000000001",
            install_id: "1000000000000000002",
            nonce_hex: "ffffffffffffffffffffff",
            raw_query: "_rticket=1760000001000&ac=wifi&aid=8662&app_name=novelread&channel=update_64&device_brand=Redmi&device_id=1000000000000000001&device_platform=android&device_type=25053RT47C&dpi=520&iid=1000000000000000002&language=zh&manifest_version_code=73532&os=android&os_api=36&os_version=16&resolution=1280%2A2772&ssmix=a&update_version_code=73532&version_code=73532&version_name=7.3.5.32",
            stamp: 1_760_000_001,
            stamp_ms: 1_760_000_001_000,
            x_argus: "PMxhgUKIXtho/6stSub0VASKJDoVY13IeJ5USEZ0fLHWQSNV6jZGdLK8DH8WjJFlgvQacqtv8U+BeivejDi50SA0Uu9ykghibgDv4dcAX63bc650wB5axKQzru8DuMpoP+vgjpGuQSfvk99/zSyJWtJPIvBq2d1rQ4bZNLmpiGgOkSIMCZJgAGS8I/KGEdD/CDE1r0HjhZLiAgORHb6easrYz469gXepb3mwKYnlu5Xwkw==",
            x_gorgon: "840480ef000032234e1a1d9a0de59c853b6eb322783462ae234a",
            x_khronos: "1760000001",
            x_ladon: "/////7G1jZs98FBscf/otWzYeEcnbYtXWmaqLP6kwG9zrBOb",
            x_ss_req_ticket: "1760000001000",
            x_ss_stub: "",
        },
        Vector {
            aid: "8662",
            device_id: "1000000000000000001",
            install_id: "1000000000000000002",
            nonce_hex: "deadbeefcafebabe001122",
            raw_query: "_rticket=1234567890123&ac=wifi&aid=8662&app_name=novelread&channel=update_64&device_brand=Redmi&device_id=1000000000000000001&device_platform=android&device_type=25053RT47C&dpi=520&iid=1000000000000000002&language=zh&manifest_version_code=73532&os=android&os_api=36&os_version=16&resolution=1280%2A2772&ssmix=a&update_version_code=73532&version_code=73532&version_name=7.3.5.32",
            stamp: 1_234_567_890,
            stamp_ms: 1_234_567_890_123,
            x_argus: "PMxhgUKIXtho/6stSub0VASKJDoVY13IeJ5USEZ0fLHWQWONMmiFfar3LbXzkvVTXoNAJEkEbNwQDtREHnW9lbGMIAv2bnNbcTHnNUHIAsvTWaR5BJbmcKcRWcAg55xvS13Son3BpTIC65Me/gxaAhZ9LEkXV6kSdh3tgmsDFg98RZ8jSITQFqO1h2wCQi0k8mZ0OCLY1ws0cOy0/CVQXJG6Ku6ZNq4wWfZwEpqJ9+KMRQ==",
            x_gorgon: "8404c0ed00006cb6a15163c4f9cae2c95e37a99fa63b92d530f6",
            x_khronos: "1234567890",
            x_ladon: "vu/K/pCLBNYcyp3ids3I6SkopCRHtQHeOEcUJvZBJJvXOMF3",
            x_ss_req_ticket: "1234567890000",
            x_ss_stub: "",
        },
    ];

    for v in &vectors {
        let query = build_query(v.stamp_ms, v.device_id, v.install_id);
        assert_eq!(query, v.raw_query, "raw_query mismatch for {}", v.stamp_ms);

        let nonce_vec = hex::decode(v.nonce_hex).unwrap();
        let nonce: [u8; 11] = nonce_vec.try_into().unwrap();
        let headers = sign_comment_headers(v.raw_query, v.stamp, &nonce, v.aid);

        assert_eq!(headers.x_gorgon, v.x_gorgon, "x_gorgon mismatch");
        assert_eq!(headers.x_ladon, v.x_ladon, "x_ladon mismatch");
        assert_eq!(headers.x_argus, v.x_argus, "x_argus mismatch");
        assert_eq!(headers.x_khronos, v.x_khronos);
        assert_eq!(headers.x_ss_req_ticket, v.x_ss_req_ticket);
        assert_eq!(headers.x_ss_stub, v.x_ss_stub);
    }
}

#[test]
fn device_id_is_19_digits_and_random() {
    let a = new_device_id();
    let b = new_device_id();
    assert!(is_19_digits(&a));
    assert!(is_19_digits(&b));
    assert_ne!(a, b);
}

#[test]
fn parse_page_filters_status_group_and_reads_cursor() {
    let payload = json!({
        "code": 0,
        "data": {
            "extra": {},
            "common_list_info": {
                "has_more": true,
                "cursor": "{\"end_offset_time\": 12500}"
            },
            "data_list": [
                {
                    "comment": {
                        "common": {
                            "group_id": "999888777",
                            "status": 1,
                            "content": { "text": "好看[笑哭]\n", "color": 16724787 }
                        },
                        "expand": { "offset_time": 4200 }
                    }
                },
                {
                    "comment": {
                        "common": {
                            "group_id": "999888777",
                            "status": 2,
                            "content": { "text": "待审核应丢弃" }
                        },
                        "expand": { "offset_time": 5000 }
                    }
                },
                {
                    "comment": {
                        "common": {
                            "group_id": "111222333",
                            "status": 1,
                            "content": { "text": "别集弹幕应丢弃" }
                        },
                        "expand": { "offset_time": 6000 }
                    }
                }
            ]
        }
    });

    let parsed = parse_page(&payload, "999888777");
    assert_eq!(parsed.items.len(), 1);
    assert_eq!(clean_control(&parsed.items[0].text), "好看[笑哭]");
    assert_eq!(parsed.items[0].time_seconds, Some(4.2));
    assert_eq!(parsed.items[0].color, "#FF3333");
    assert_eq!(parsed.items[0].mode, "scroll");
    assert_eq!(parsed.next_ms, Some(12_500));
    assert_eq!(parsed.has_more, Some(true));
}

#[test]
fn normalize_color_handles_hex_int_and_invalid() {
    assert_eq!(normalize_color(Some(&json!("#abc"))), "#AABBCC");
    assert_eq!(normalize_color(Some(&json!("#ff3b5c"))), "#FF3B5C");
    assert_eq!(normalize_color(Some(&json!("0x00ff00"))), "#00FF00");
    assert_eq!(normalize_color(Some(&json!(255))), "#0000FF");
    assert_eq!(normalize_color(Some(&json!("bad"))), "#FFFFFF");
    assert_eq!(normalize_color(None), "#FFFFFF");
}

#[test]
fn host_cursor_advances_across_all_edge_hosts_on_failure() {
    let n = DANMAKU_EDGE_HOSTS.len();
    assert_eq!(n, 5);
    // Starting at 0 with 3 failed attempts should rotate to 3 (covering untouched hosts 3 & 4 next).
    let next1 = next_host_idx_after_failure(0, 3, n);
    assert_eq!(next1, 3);
    // Next round of 3 failures rotates to 1.
    let next2 = next_host_idx_after_failure(next1, 3, n);
    assert_eq!(next2, 1);
    assert_eq!(next_host_idx_after_failure(0, 3, 0), 0);
}

#[tokio::test]
#[ignore]
async fn live_fetch_danmaku_e2e() {
    let mgr = DanmakuManager::new(None);
    let res = mgr.fetch("7503745441910017049", "7503780574541122622", true).await;
    println!(
        "[LIVE_DANMAKU] success={} total={} error={:?} notice={:?} sample={:?}",
        res.success,
        res.total,
        res.error,
        res.notice,
        res.items.iter().take(3).collect::<Vec<_>>()
    );
    assert!(res.success, "expected success, got error: {}", res.error);
    assert!(res.total > 0, "expected >0 danmaku items");
}
