// Update package download with mirror failover, cancellation, and SHA-256 verification.

use super::config::{apply_mirror_url, build_candidate_mirrors, validate_platform_asset};
use super::manifest::build_download_client;
use super::{
    builtin_mirrors, push_update_state, MirrorOption, UpdateInfo, UpdateSnapshot, UpdaterState,
    CHUNK_READ_TIMEOUT, MAX_PACKAGE_BYTES, MIN_PACKAGE_BYTES,
};
use reqwest::Client;
use sha2::{Digest as _, Sha256};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;

pub(super) fn cleanup_stale_downloads(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".part") {
            let _ = fs::remove_file(&path);
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if let Ok(modified) = meta.modified() {
                if let Ok(age) = now.duration_since(modified) {
                    if age > Duration::from_secs(7 * 24 * 3600) {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
    }
}

pub fn start_download_update(
    app: AppHandle,
    updater: Arc<UpdaterState>,
) -> Result<UpdateSnapshot, String> {
    let (info, cfg, seq) = {
        let mut g = updater.inner.lock().unwrap();
        if matches!(g.status.as_str(), "downloading" | "verifying" | "installing") {
            return Ok(updater.snapshot());
        }
        let Some(info) = g.update.clone() else {
            return Err("当前没有可下载的新版本，请先检查更新".to_string());
        };
        g.download_seq += 1;
        let seq = g.download_seq;
        g.status = "downloading".to_string();
        g.downloaded_bytes = 0;
        g.total_bytes = info.asset.size;
        g.percent = 0.0;
        g.speed_bps = 0;
        g.downloaded_path = None;
        g.error = None;
        (info, g.config.clone(), seq)
    };

    updater.cancel_download.store(false, Ordering::SeqCst);
    let initial_snap = updater.snapshot();
    push_update_state(&app, &initial_snap);

    let candidates = build_candidate_mirrors(&cfg)?;
    let cancel_flag = updater.cancel_download.clone();
    let cache_dir = updater.cache_dir.clone();

    tauri::async_runtime::spawn(async move {
        let result = run_download_with_failover(
            &app,
            &updater,
            &info,
            &candidates,
            &cache_dir,
            &cancel_flag,
            seq,
        )
        .await;

        match result {
            Ok((final_path, mirror)) => {
                if mirror.id != "custom" {
                    let updated_cfg = {
                        let mut g = updater.inner.lock().unwrap();
                        if g.config.last_working_mirror.as_deref() != Some(mirror.id.as_str()) {
                            g.config.last_working_mirror = Some(mirror.id.clone());
                            Some(g.config.clone())
                        } else {
                            None
                        }
                    };
                    if let Some(c) = updated_cfg {
                        updater.persist_config(&c);
                    }
                }
                {
                    let mut g = updater.inner.lock().unwrap();
                    if g.download_seq != seq {
                        return;
                    }
                    g.status = "ready".to_string();
                    g.percent = 100.0;
                    g.speed_bps = 0;
                    g.active_mirror = mirror.name;
                    g.downloaded_path = Some(final_path);
                    g.error = None;
                }
                push_update_state(&app, &updater.snapshot());
            }
            Err(err) => {
                if cancel_flag.load(Ordering::SeqCst) {
                    return;
                }
                {
                    let mut g = updater.inner.lock().unwrap();
                    if g.download_seq != seq {
                        return;
                    }
                    g.status = "error".to_string();
                    g.speed_bps = 0;
                    g.error = Some(err);
                }
                push_update_state(&app, &updater.snapshot());
            }
        }
    });

    Ok(initial_snap)
}

async fn run_download_with_failover(
    app: &AppHandle,
    updater: &Arc<UpdaterState>,
    info: &UpdateInfo,
    candidates: &[MirrorOption],
    cache_dir: &Path,
    cancel_flag: &AtomicBool,
    seq: u64,
) -> Result<(PathBuf, MirrorOption), String> {
    validate_platform_asset(&info.asset)?;
    fs::create_dir_all(cache_dir).map_err(|e| format!("创建缓存目录失败: {e}"))?;

    let final_path = cache_dir.join(&info.asset.filename);
    let part_path = cache_dir.join(format!("{}.part", info.asset.filename));

    // Reuse already-downloaded file if it exists and passes SHA-256 verification
    if final_path.exists() {
        if let Some(ref expected_sha) = info.asset.sha256 {
            if !expected_sha.trim().is_empty() {
                if let Ok(actual) = compute_file_sha256(&final_path) {
                    if actual.eq_ignore_ascii_case(expected_sha.trim()) {
                        let size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(info.asset.size);
                        {
                            let mut g = updater.inner.lock().unwrap();
                            g.downloaded_bytes = size;
                            g.total_bytes = size;
                        }
                        let m = candidates
                            .first()
                            .cloned()
                            .unwrap_or_else(|| builtin_mirrors().remove(0));
                        return Ok((final_path, m));
                    }
                }
                let _ = fs::remove_file(&final_path);
            }
        }
    }

    let client = build_download_client()?;
    let mut last_err = String::new();

    for mirror in candidates {
        if cancel_flag.load(Ordering::SeqCst) {
            let _ = fs::remove_file(&part_path);
            return Err("下载已取消".to_string());
        }

        {
            let mut g = updater.inner.lock().unwrap();
            if g.download_seq != seq {
                return Err("下载任务已过期".to_string());
            }
            g.status = "downloading".to_string();
            g.active_mirror = mirror.name.clone();
            g.downloaded_bytes = 0;
            g.total_bytes = info.asset.size;
            g.percent = 0.0;
            g.speed_bps = 0;
            g.error = None;
        }
        push_update_state(app, &updater.snapshot());

        match download_once(
            app,
            updater,
            &client,
            info,
            mirror,
            &part_path,
            cancel_flag,
            seq,
        )
        .await
        {
            Ok(()) => {
                let _ = fs::remove_file(&final_path);
                fs::rename(&part_path, &final_path)
                    .map_err(|e| format!("保存更新包失败: {e}"))?;
                return Ok((final_path, mirror.clone()));
            }
            Err(e) => {
                let _ = fs::remove_file(&part_path);
                if cancel_flag.load(Ordering::SeqCst) {
                    return Err("下载已取消".to_string());
                }
                eprintln!("[Updater] mirror {} failed: {e}", mirror.name);
                last_err = format!("{}：{}", mirror.name, e);
            }
        }
    }

    Err(if last_err.is_empty() {
        "所有下载镜像均不可用，请稍后重试或使用浏览器手动下载".to_string()
    } else {
        format!("下载更新包失败（{last_err}），可切换镜像源或点击浏览器手动下载")
    })
}

async fn download_once(
    app: &AppHandle,
    updater: &Arc<UpdaterState>,
    client: &Client,
    info: &UpdateInfo,
    mirror: &MirrorOption,
    part_path: &Path,
    cancel_flag: &AtomicBool,
    seq: u64,
) -> Result<(), String> {
    let download_url = apply_mirror_url(mirror, &info.asset.url);
    let mut resp = client
        .get(&download_url)
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .map_err(|e| format!("连接失败 ({e})"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }

    if let Some(ct) = resp.headers().get(reqwest::header::CONTENT_TYPE) {
        if let Ok(ct_str) = ct.to_str() {
            let lower = ct_str.to_ascii_lowercase();
            if lower.contains("text/html") || lower.contains("text/plain") {
                return Err("镜像返回了网页而非安装包".to_string());
            }
        }
    }

    let content_length = resp.content_length().unwrap_or(0);
    let total_bytes = if content_length > 0 {
        content_length
    } else {
        info.asset.size
    };
    if total_bytes > MAX_PACKAGE_BYTES {
        return Err("安装包体积超出安全限制".to_string());
    }

    let file = fs::File::create(part_path).map_err(|e| format!("创建临时文件失败: {e}"))?;
    let mut writer = BufWriter::with_capacity(256 * 1024, file);
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let started_at = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            return Err("下载已取消".to_string());
        }
        let chunk_res = tokio::time::timeout(CHUNK_READ_TIMEOUT, resp.chunk())
            .await
            .map_err(|_| "下载超时，准备切换线路".to_string())?;
        let Some(chunk) = chunk_res.map_err(|e| format!("读取数据中断 ({e})"))? else {
            break;
        };
        if chunk.is_empty() {
            continue;
        }
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_PACKAGE_BYTES {
            return Err("下载体积超出安全限制".to_string());
        }
        writer
            .write_all(&chunk)
            .map_err(|e| format!("写入磁盘失败: {e}"))?;
        hasher.update(&chunk);

        let now = Instant::now();
        if now.duration_since(last_emit) >= Duration::from_millis(120) {
            last_emit = now;
            let elapsed = now.duration_since(started_at).as_secs_f64().max(0.05);
            let speed = (downloaded as f64 / elapsed) as u64;
            let pct = if total_bytes > 0 {
                ((downloaded as f64 / total_bytes as f64) * 100.0).clamp(0.0, 99.9)
            } else {
                0.0
            };
            {
                let mut g = updater.inner.lock().unwrap();
                if g.download_seq != seq {
                    return Err("下载任务已过期".to_string());
                }
                g.downloaded_bytes = downloaded;
                g.total_bytes = total_bytes;
                g.percent = pct;
                g.speed_bps = speed;
            }
            push_update_state(app, &updater.snapshot());
        }
    }

    writer
        .flush()
        .map_err(|e| format!("刷新磁盘缓存失败: {e}"))?;
    drop(writer);

    if downloaded < MIN_PACKAGE_BYTES {
        return Err("下载文件过小，可能被镜像拦截".to_string());
    }
    if info.asset.size > 0 && downloaded != info.asset.size {
        return Err(format!(
            "文件大小不完整（已下 {} B / 预期 {} B）",
            downloaded, info.asset.size
        ));
    }

    {
        let mut g = updater.inner.lock().unwrap();
        g.status = "verifying".to_string();
        g.downloaded_bytes = downloaded;
        g.total_bytes = total_bytes.max(downloaded);
        g.percent = 100.0;
        g.speed_bps = 0;
    }
    push_update_state(app, &updater.snapshot());

    if let Some(ref expected_sha) = info.asset.sha256 {
        let expected = expected_sha.trim();
        if !expected.is_empty() {
            let actual = hex::encode(hasher.finalize());
            if !actual.eq_ignore_ascii_case(expected) {
                return Err("SHA-256 完整性校验未通过，已丢弃损坏文件".to_string());
            }
        }
    }

    Ok(())
}

pub(super) fn compute_file_sha256(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut file = fs::File::open(path).map_err(|e| format!("打开更新包失败: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("读取更新包失败: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
