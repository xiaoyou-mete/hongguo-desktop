// SPDX-License-Identifier: GPL-3.0-only
// Shared HTTP transport, multi-host retry, ID & payload helpers for account endpoints.

use super::sign_v3::{
    branch_of, build_medusa_v3, helios_v3, md5_bytes, now_ms, rand_u32, x_gorgon,
};
use super::{ACCOUNT_HOSTS, WEB_PASSPORT_INFO_URL, WEB_UA};
use crate::hg::device::DeviceManager;
use crate::hg::v5::encode_query;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone)]
pub(super) struct AccountHttpError {
    pub(super) message: String,
    pub(super) status: Option<u16>,
}

impl AccountHttpError {
    pub(super) fn msg(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status: None,
        }
    }

    pub(super) fn http(status: u16) -> Self {
        Self {
            message: format!("HTTP {status}"),
            status: Some(status),
        }
    }

    pub(super) fn is_retryable(&self) -> bool {
        matches!(self.status, Some(429 | 502 | 503 | 504))
            || self.message.contains("timed out")
            || self.message.contains("TIMEOUT")
    }
}

pub(super) fn extract_csrf_token(cookie: &str) -> Option<String> {
    for part in cookie.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("passport_csrf_token=") {
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

pub(super) fn is_valid_numeric_id(value: &str, min_len: usize, max_len: usize) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= min_len
        && bytes.len() <= max_len
        && bytes[0] != b'0'
        && bytes.iter().all(|b| b.is_ascii_digit())
}

pub(super) fn value_to_id_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(i) = n.as_i64() {
                i.to_string()
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

pub(super) fn pick_id_field(obj: &Value, keys: &[&str], min_len: usize) -> String {
    for &key in keys {
        let candidate = value_to_id_string(obj.get(key));
        if is_valid_numeric_id(&candidate, min_len, 30) {
            return candidate;
        }
    }
    String::new()
}

pub(super) fn pick_positive_u32(obj: &Value, keys: &[&str]) -> u32 {
    for &key in keys {
        if let Some(v) = obj.get(key) {
            if let Some(u) = v.as_u64() {
                if u > 0 {
                    return u.min(u32::MAX as u64) as u32;
                }
            } else if let Some(s) = v.as_str() {
                if let Ok(u) = s.trim().parse::<u64>() {
                    if u > 0 {
                        return u.min(u32::MAX as u64) as u32;
                    }
                }
            }
        }
    }
    0
}

pub(super) fn check_account_payload_ok(json: &Value, api_path: &str) -> Result<(), String> {
    if !json.is_object() {
        return Err("红果账号接口返回格式异常".to_string());
    }
    let data_err_code = json
        .get("data")
        .and_then(|d| d.get("error_code"))
        .filter(|v| !v.is_null())
        .map(|v| value_to_id_string(Some(v)))
        .filter(|s| !s.is_empty() && s != "0");
    if let Some(code) = data_err_code {
        eprintln!("[CloudSync] {api_path} rejected data.error_code={code} body={}", json_preview(json));
        return Err(format!("云端返回错误 (code={code})"));
    }
    let raw_top_code = json
        .get("code")
        .or_else(|| json.get("Code"))
        .or_else(|| json.get("error_code"))
        .filter(|v| !v.is_null())
        .map(|v| value_to_id_string(Some(v)))
        .filter(|s| !s.is_empty());
    if let Some(ref code) = raw_top_code {
        if code != "0" {
            eprintln!("[CloudSync] {api_path} rejected code={code} body={}", json_preview(json));
            let msg = json
                .get("data")
                .and_then(|d| d.get("description"))
                .or_else(|| json.get("message"))
                .or_else(|| json.get("msg"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            return Err(match msg {
                Some(m) => m.chars().take(120).collect(),
                None => format!("云端返回错误 (code={code})"),
            });
        }
        // Explicitly code == 0 (e.g. /novel/articleapi/do_action/v1/ returns message="请求成功").
        return Ok(());
    }
    if let Some(msg) = json.get("message").and_then(|v| v.as_str()) {
        let trimmed = msg.trim();
        let is_ok_msg = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("success")
            || trimmed.eq_ignore_ascii_case("ok")
            || trimmed == "请求成功"
            || trimmed == "操作成功";
        if !is_ok_msg {
            let desc = json
                .get("data")
                .and_then(|d| d.get("description"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(trimmed);
            eprintln!("[CloudSync] {api_path} rejected message={desc} body={}", json_preview(json));
            return Err(desc.chars().take(120).collect());
        }
    }
    Ok(())
}

pub(super) fn json_preview(value: &Value) -> String {
    let raw = value.to_string();
    raw.chars().take(240).collect()
}

pub(super) async fn send_account_request_with_hosts(
    client: &Client,
    devices: &DeviceManager,
    api_path: &str,
    extra_params: &[(&str, &str)],
    payload: Option<Vec<u8>>,
    cookie: &str,
    hosts: &[&str],
) -> Result<Value, AccountHttpError> {
    let identity = devices
        .get_or_register(client)
        .await
        .map_err(AccountHttpError::msg)?;
    let write = payload.is_some();
    let version_code = if write { "73932" } else { "72232" };
    let version_name = if write { "7.3.9.32" } else { "7.2.2.32" };

    let mut base_params: Vec<(String, String)> = extra_params
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    base_params.extend([
        ("ac".into(), "wifi".into()),
        ("channel".into(), "update_64".into()),
        ("aid".into(), "8662".into()),
        ("app_name".into(), "novelread".into()),
        ("version_code".into(), version_code.into()),
        ("version_name".into(), version_name.into()),
        ("device_platform".into(), "android".into()),
        ("os".into(), "android".into()),
        ("ssmix".into(), "a".into()),
        ("device_type".into(), identity.profile.device_model.into()),
        ("device_brand".into(), identity.profile.device_brand.into()),
        ("language".into(), "zh".into()),
        ("os_api".into(), identity.profile.os_api.to_string()),
        ("os_version".into(), identity.profile.os_version.into()),
        ("manifest_version_code".into(), version_code.into()),
        ("resolution".into(), identity.profile.resolution.replace('x', "*")),
        ("dpi".into(), identity.profile.density_dpi.to_string()),
        ("update_version_code".into(), version_code.into()),
        ("host_abi".into(), "arm64-v8a".into()),
        ("dragon_device_type".into(), "phone".into()),
        ("pv_player".into(), version_code.into()),
        ("compliance_status".into(), "0".into()),
        ("need_personal_recommend".into(), "1".into()),
        ("player_so_load".into(), "1".into()),
        ("is_android_pad_screen".into(), "0".into()),
        ("iid".into(), identity.iid.clone()),
        ("device_id".into(), identity.device_id.clone()),
        ("cdid".into(), identity.cdid.clone()),
    ]);

    let body_md5 = match &payload {
        Some(b) => md5_bytes(b),
        None => [0u8; 16],
    };

    let ticket_base = now_ms();
    let khronos = (ticket_base / 1000) as u32;
    let mut selected: Option<(String, u64)> = None;
    for n in 0..128u64 {
        let ticket = ticket_base + n;
        let mut params = base_params.clone();
        params.push(("ts".into(), khronos.to_string()));
        params.push(("_rticket".into(), ticket.to_string()));
        let q = encode_query(&params);
        if branch_of(&q, &body_md5, khronos) == 0 {
            selected = Some((q, ticket));
            break;
        }
    }
    let (query, request_ticket) =
        selected.ok_or_else(|| AccountHttpError::msg("无法生成账号同步签名"))?;

    let ua = format!(
        "com.phoenix.read/{} (Linux; U; Android {}; zh_CN; {}; Build/{})",
        version_code, identity.profile.os_version, identity.profile.device_model, identity.profile.build_id
    );
    let gorgon = x_gorgon(&query, payload.as_deref(), khronos, (rand_u32() & 0xffff) as u16);
    let helios = helios_v3(khronos);
    let medusa = build_medusa_v3(&query, payload.as_deref(), khronos, &identity, version_name);
    let csrf = extract_csrf_token(cookie);

    let mut last_err = AccountHttpError::msg("云端请求失败");
    for &host in hosts {
        let url = format!("https://{host}{api_path}?{query}");
        let mut req = if write {
            client.post(&url)
        } else {
            client.get(&url)
        };
        req = req
            .timeout(Duration::from_secs(10))
            .header("User-Agent", &ua)
            .header("Accept", "application/json; charset=utf-8,application/x-protobuf")
            .header("x-ss-req-ticket", request_ticket.to_string())
            .header("x-tt-request-tag", "t=0;n=0")
            .header("sdk-version", "2")
            .header("passport-sdk-version", "50561")
            .header("x-xs-from-web", "0")
            .header("x-khronos", khronos.to_string())
            .header("x-ladon", BASE64.encode(khronos.to_be_bytes()))
            .header("x-argus", BASE64.encode(khronos.to_le_bytes()))
            .header("x-gorgon", &gorgon)
            .header("x-helios", &helios)
            .header("x-medusa", &medusa)
            .header("x-tt-dt", "")
            .header("Cookie", cookie);
        if let Some(ref token) = csrf {
            req = req.header("x-tt-passport-csrf-token", token);
        }
        if let Some(ref body) = payload {
            req = req
                .header("Content-Type", "application/json; charset=utf-8")
                .header("x-ss-stub", hex::encode_upper(body_md5))
                .body(body.clone());
        }

        match req.send().await {
            Ok(resp) => {
                if !resp.status().is_success() {
                    last_err = AccountHttpError::http(resp.status().as_u16());
                    continue;
                }
                let text = resp
                    .text()
                    .await
                    .map_err(|e| AccountHttpError::msg(e.to_string()))?;
                if text.trim().is_empty() {
                    last_err = AccountHttpError::msg("EMPTY_RESPONSE");
                    continue;
                }
                let json: Value = serde_json::from_str(&text)
                    .map_err(|e| AccountHttpError::msg(format!("解析云端响应失败: {e}")))?;
                check_account_payload_ok(&json, api_path).map_err(AccountHttpError::msg)?;
                eprintln!("[CloudSync] {api_path} ok (host={host})");
                return Ok(json);
            }
            Err(e) => last_err = AccountHttpError::msg(e.to_string()),
        }
    }

    Err(last_err)
}

pub(super) async fn send_account_request(
    client: &Client,
    devices: &DeviceManager,
    api_path: &str,
    extra_params: &[(&str, &str)],
    payload: Option<Vec<u8>>,
    cookie: &str,
) -> Result<Value, String> {
    send_account_request_with_hosts(
        client,
        devices,
        api_path,
        extra_params,
        payload,
        cookie,
        ACCOUNT_HOSTS,
    )
    .await
    .map_err(|e| e.message)
}

pub(super) async fn fetch_passport_user_id(client: &Client, cookie: &str) -> Option<String> {
    let mut req = client
        .get(WEB_PASSPORT_INFO_URL)
        .timeout(Duration::from_secs(5))
        .header("User-Agent", WEB_UA)
        .header("Accept", "application/json, text/plain, */*")
        .header("Referer", "https://hongguoduanju.com/")
        .header("Cookie", cookie);
    if let Some(csrf) = extract_csrf_token(cookie) {
        req = req.header("x-tt-passport-csrf-token", csrf);
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    let data = json.get("data")?;
    let id = pick_id_field(data, &["user_id_str", "user_id"], 1);
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

