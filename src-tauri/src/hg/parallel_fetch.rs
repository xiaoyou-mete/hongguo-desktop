// Parallel HTTP Range media fetcher with single-stream fallback.

use super::{MAX_SINGLE_MEDIA_BYTES, PARALLEL_MIN_TOTAL, PARALLEL_PROBE_CHUNK, PARALLEL_WORKERS};
use reqwest::Client;
use std::time::Duration;

pub(super) async fn fetch_range_bytes(
    client: &Client,
    url: &str,
    user_agent: &str,
    start: usize,
    end: usize,
) -> Result<Vec<u8>, String> {
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(20))
        .header("User-Agent", user_agent)
        .header("Range", format!("bytes={start}-{end}"))
        .send()
        .await
        .map_err(|e| format!("分片下载失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("分片 HTTP {}", resp.status().as_u16()));
    }
    let data = resp
        .bytes()
        .await
        .map_err(|e| format!("读取分片数据失败: {e}"))?;
    let expected = end - start + 1;
    if data.len() != expected {
        return Err(format!("分片长度不匹配: {} != {}", data.len(), expected));
    }
    Ok(data.to_vec())
}

pub(super) fn parse_total_from_content_range(header: &str) -> Option<usize> {
    let (_, total_str) = header.trim().rsplit_once('/')?;
    total_str.trim().parse::<usize>().ok().filter(|&n| n > 0)
}

pub(super) async fn download_media_parallel(
    client: &Client,
    url: &str,
    user_agent: &str,
) -> Result<Vec<u8>, String> {
    let first_end = PARALLEL_PROBE_CHUNK - 1;
    let first_resp = client
        .get(url)
        .timeout(Duration::from_secs(20))
        .header("User-Agent", user_agent)
        .header("Range", format!("bytes=0-{first_end}"))
        .send()
        .await
        .map_err(|e| format!("连接片源 CDN 失败: {e}"))?;

    let status = first_resp.status();
    if status == reqwest::StatusCode::OK {
        if let Some(len) = first_resp.content_length() {
            if len as usize > MAX_SINGLE_MEDIA_BYTES {
                return Err("片源体积超过上限".to_string());
            }
        }
        let bytes = first_resp
            .bytes()
            .await
            .map_err(|e| format!("读取片源数据失败: {e}"))?;
        if bytes.is_empty() {
            return Err("媒体内容为空".to_string());
        }
        return Ok(bytes.to_vec());
    }

    if status != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(format!("片源 CDN 返回 HTTP {}", status.as_u16()));
    }

    let total = first_resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_total_from_content_range)
        .ok_or_else(|| "片源 CDN 未返回有效 Content-Range".to_string())?;

    if total > MAX_SINGLE_MEDIA_BYTES {
        return Err("片源体积超过上限".to_string());
    }

    let first_bytes = first_resp
        .bytes()
        .await
        .map_err(|e| format!("读取片源首块失败: {e}"))?;
    let first_len = first_bytes.len();
    if first_len >= total {
        return Ok(first_bytes.to_vec());
    }

    let mut out = vec![0u8; total];
    out[..first_len].copy_from_slice(&first_bytes);

    let remaining = total - first_len;
    let workers = if total >= PARALLEL_MIN_TOTAL {
        PARALLEL_WORKERS
    } else {
        1
    };
    let chunk_size = (remaining + workers - 1) / workers;

    let mut handles = Vec::with_capacity(workers);
    let mut offset = first_len;
    while offset < total {
        let start = offset;
        let end = (start + chunk_size - 1).min(total - 1);
        offset = end + 1;

        let c = client.clone();
        let u = url.to_string();
        let ua = user_agent.to_string();
        handles.push(tokio::spawn(async move {
            let resp = c
                .get(&u)
                .timeout(Duration::from_secs(25))
                .header("User-Agent", &ua)
                .header("Range", format!("bytes={start}-{end}"))
                .send()
                .await
                .map_err(|e| format!("分片下载失败: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("分片 HTTP {}", resp.status().as_u16()));
            }
            let data = resp
                .bytes()
                .await
                .map_err(|e| format!("读取分片数据失败: {e}"))?;
            let expected = end - start + 1;
            if data.len() != expected {
                return Err(format!("分片长度不匹配: {} != {}", data.len(), expected));
            }
            Ok::<(usize, Vec<u8>), String>((start, data.to_vec()))
        }));
    }

    for handle in handles {
        let (start, data) = handle
            .await
            .map_err(|e| format!("并发分片任务异常: {e}"))??;
        out[start..start + data.len()].copy_from_slice(&data);
    }

    Ok(out)
}

