// SPDX-License-Identifier: GPL-3.0-only
// Pure Rust CENC AES-128-CTR MP4 decryptor (zero FFmpeg) for WKWebView / WebView2 hardware decode.

mod boxes;
mod stream;

#[cfg(test)]
mod tests;

pub use stream::{decrypt_mp4_buffer, inspect_moov_prefix, MoovPrefixStatus, StreamingDecryptPlan};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};

pub fn derive_content_key(spade_a: &str) -> Result<[u8; 16], String> {
    let cleaned = spade_a.trim().replace('-', "+").replace('_', "/");
    let padded = match cleaned.len() % 4 {
        2 => format!("{cleaned}=="),
        3 => format!("{cleaned}="),
        _ => cleaned,
    };
    let raw = BASE64
        .decode(padded.as_bytes())
        .map_err(|e| format!("spade_a base64 解码失败: {e}"))?;
    if raw.len() < 3 {
        return Err("spade_a 长度不足".to_string());
    }
    let key0 = (raw[0] ^ raw[1] ^ raw[2]) as isize;
    let v8_signed = (raw.len() as isize) - key0 + 47;
    if v8_signed < 33 {
        return Err("spade_a 密钥长度无效".to_string());
    }
    let v8 = (v8_signed as usize).min(raw.len() - 1);
    if v8 < 33 {
        return Err("spade_a 密钥长度无效".to_string());
    }

    let mut work = raw[1..1 + v8].to_vec();
    let mut a: u8 = 85;
    let mut b: u8 = 246;
    for (i, slot) in work.iter_mut().enumerate() {
        let old = *slot;
        let prev = if (i & 1) != 0 { a } else { b };
        if (i & 1) != 0 {
            a = old;
        } else {
            b = old;
        }
        let pop = i.count_ones() as i32;
        let val = (-21 - pop + ((prev ^ old) as i32)) & 255;
        *slot = val as u8;
    }

    let hex_str = std::str::from_utf8(&work[1..33]).map_err(|_| "密钥编码无效".to_string())?;
    let bytes = hex::decode(hex_str).map_err(|_| "App 视频密钥格式无效".to_string())?;
    bytes
        .try_into()
        .map_err(|_| "App 视频密钥长度不是 16 字节".to_string())
}

