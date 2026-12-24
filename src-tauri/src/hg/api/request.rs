// Signed request construction, gzip/URL helpers, and Spade URL decryption.

use crate::hg::device::DeviceIdentity;
use crate::hg::signature::sign_player;
use crate::hg::v5::{encode_query, sign_playback_v5};
use super::SPADE_CONSTANTS_HEX;
use aes::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use flate2::{write::GzEncoder, Compression};
use reqwest::Client;
use serde_json::Value;
use sha2::{Digest as _, Sha512};
use std::collections::HashMap;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

const ALLOWED_MEDIA_DOMAINS: &[&str] = &["qznovelvod.com", "fqnovelvod.com", "douyinvod.com"];

pub fn is_valid_numeric_id(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed.len() <= 30 && trimmed.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1_700_000_000_000)
}

pub(super) fn gzip_bytes(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw).map_err(|e| e.to_string())?;
    enc.finish().map_err(|e| e.to_string())
}

pub(super) fn value_to_id_string(v: &Value) -> Option<String> {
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

pub(super) fn clean_url(value: &str) -> String {
    value
        .trim()
        .replace("\\/", "/")
        .replace("\\u0026", "&")
        .replace("&amp;", "&")
}

pub(super) fn checked_media_url(raw: &str) -> Result<String, String> {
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

pub(super) struct SignedRequest {
    pub(super) url: String,
    method: &'static str,
    headers: HashMap<String, String>,
    body: Option<Vec<u8>>,
}

pub(super) fn build_player_signed(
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

pub(super) fn build_v5_signed(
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

pub(super) async fn execute_json(client: &Client, req: SignedRequest, timeout_secs: u64) -> Result<Value, String> {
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

pub(super) fn detail_params(identity: &DeviceIdentity) -> Vec<(String, String)> {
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

