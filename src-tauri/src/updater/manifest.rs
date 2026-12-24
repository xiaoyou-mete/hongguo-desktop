// Update manifest fetching across mirrors, GitHub Releases API fallback, and check_for_updates.

use super::config::{
    apply_mirror_url, build_candidate_mirrors, build_preferred_browser_url, is_newer_version,
    is_valid_release_asset_url, normalize_release_asset_url, normalize_release_page_url,
    normalize_version, now_unix_secs, parse_semver, select_platform_asset, validate_platform_asset,
};
#[cfg(target_os = "macos")]
use super::install::{is_dir_writable, resolve_current_macos_app_bundle};
use super::{
    current_platform_label, push_update_state, MirrorOption, PlatformAsset, UpdateInfo,
    UpdateManifest, UpdateSnapshot, UpdaterState, CURRENT_VERSION, GITHUB_OWNER, GITHUB_REPO,
    MANIFEST_FILENAME, MAX_MANIFEST_BYTES,
};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;

fn build_meta_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .user_agent(format!("HongguoDesktop/{CURRENT_VERSION}"))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))
}

pub(super) fn build_download_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .user_agent(format!("HongguoDesktop/{CURRENT_VERSION}"))
        .build()
        .map_err(|e| format!("初始化下载客户端失败: {e}"))
}

#[derive(Debug)]
enum ManifestFetchError {
    NotFound,
    Other(String),
}

async fn fetch_manifest_via_mirror(
    client: &Client,
    mirror: &MirrorOption,
) -> Result<(UpdateManifest, MirrorOption), ManifestFetchError> {
    let canonical = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest/download/{MANIFEST_FILENAME}"
    );
    let target_url = apply_mirror_url(mirror, &canonical);

    let resp = client
        .get(&target_url)
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .map_err(|e| ManifestFetchError::Other(format!("{}: {e}", mirror.name)))?;

    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(ManifestFetchError::NotFound);
    }
    if !status.is_success() {
        return Err(ManifestFetchError::Other(format!(
            "{}: HTTP {}",
            mirror.name,
            status.as_u16()
        )));
    }

    if let Some(ct) = resp.headers().get(reqwest::header::CONTENT_TYPE) {
        if let Ok(ct_str) = ct.to_str() {
            if ct_str.to_ascii_lowercase().contains("text/html") {
                return Err(ManifestFetchError::Other(format!(
                    "{}: 镜像返回了异常网页",
                    mirror.name
                )));
            }
        }
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ManifestFetchError::Other(format!("{}: 读取失败 ({e})", mirror.name)))?;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(ManifestFetchError::Other(format!(
            "{}: 更新清单体积异常",
            mirror.name
        )));
    }

    let manifest: UpdateManifest = serde_json::from_slice(&bytes)
        .map_err(|e| ManifestFetchError::Other(format!("{}: 清单解析失败 ({e})", mirror.name)))?;

    let expected_repo = format!("{GITHUB_OWNER}/{GITHUB_REPO}");
    if !manifest.repo.is_empty() && !manifest.repo.eq_ignore_ascii_case(&expected_repo) {
        return Err(ManifestFetchError::Other(format!(
            "{}: 清单仓库标识不匹配",
            mirror.name
        )));
    }
    if parse_semver(&manifest.version).is_none() {
        return Err(ManifestFetchError::Other(format!(
            "{}: 清单版本号无效",
            mirror.name
        )));
    }

    Ok((manifest, mirror.clone()))
}

#[derive(Debug, Deserialize)]
pub(super) struct GithubReleaseAsset {
    pub(super) name: String,
    pub(super) browser_download_url: String,
    #[serde(default)]
    pub(super) size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseApi {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

pub(super) fn match_github_api_asset(assets: &[GithubReleaseAsset], platform_key: &str) -> Option<PlatformAsset> {
    let find_best = |preds: &[Box<dyn Fn(&str) -> bool>]| -> Option<&GithubReleaseAsset> {
        for pred in preds {
            if let Some(found) = assets.iter().find(|a| pred(&a.name.to_ascii_lowercase())) {
                return Some(found);
            }
        }
        None
    };

    let (selected, kind, installer_url) = match platform_key {
        "darwin-aarch64" => {
            let zip = find_best(&[
                Box::new(|n: &str| n.ends_with(".app.zip") && (n.contains("arm64") || n.contains("aarch64"))),
                Box::new(|n: &str| n.ends_with(".app.tar.gz") && (n.contains("arm64") || n.contains("aarch64"))),
            ]);
            let dmg = find_best(&[
                Box::new(|n: &str| n.ends_with(".dmg") && (n.contains("arm64") || n.contains("aarch64"))),
            ]);
            if let Some(z) = zip {
                (Some(z), "macos-zip", dmg.map(|d| d.browser_download_url.clone()))
            } else {
                (dmg, "macos-dmg", dmg.map(|d| d.browser_download_url.clone()))
            }
        }
        "darwin-x86_64" => {
            let zip = find_best(&[
                Box::new(|n: &str| n.ends_with(".app.zip") && (n.contains("x64") || n.contains("x86_64") || n.contains("intel"))),
                Box::new(|n: &str| n.ends_with(".app.tar.gz") && (n.contains("x64") || n.contains("x86_64") || n.contains("intel"))),
            ]);
            let dmg = find_best(&[
                Box::new(|n: &str| n.ends_with(".dmg") && (n.contains("x64") || n.contains("x86_64") || n.contains("intel"))),
            ]);
            if let Some(z) = zip {
                (Some(z), "macos-zip", dmg.map(|d| d.browser_download_url.clone()))
            } else {
                (dmg, "macos-dmg", dmg.map(|d| d.browser_download_url.clone()))
            }
        }
        "windows-x86_64" | "windows-aarch64" => {
            let exe = find_best(&[
                Box::new(|n: &str| n.ends_with(".exe") && (n.contains("x64") || n.contains("setup") || n.contains("windows"))),
                Box::new(|n: &str| n.ends_with(".exe")),
            ]);
            let msi = find_best(&[
                Box::new(|n: &str| n.ends_with(".msi")),
            ]);
            if let Some(e) = exe {
                (Some(e), "windows-nsis", Some(e.browser_download_url.clone()))
            } else {
                (msi, "windows-msi", msi.map(|m| m.browser_download_url.clone()))
            }
        }
        _ => (None, "", None),
    };

    let a = selected?;
    Some(PlatformAsset {
        filename: a.name.clone(),
        url: a.browser_download_url.clone(),
        sha256: None,
        size: a.size,
        kind: kind.to_string(),
        installer_url,
    })
}

async fn fetch_manifest_from_asset_url(
    client: &Client,
    canonical_url: &str,
    candidates: &[MirrorOption],
) -> Option<UpdateManifest> {
    if !is_valid_release_asset_url(canonical_url) {
        return None;
    }
    let expected_repo = format!("{GITHUB_OWNER}/{GITHUB_REPO}");
    for mirror in candidates {
        let target_url = apply_mirror_url(mirror, canonical_url);
        let Ok(resp) = client
            .get(&target_url)
            .header("Accept", "application/json")
            .header("Cache-Control", "no-cache")
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(bytes) = resp.bytes().await else {
            continue;
        };
        if bytes.len() > MAX_MANIFEST_BYTES {
            continue;
        }
        if let Ok(manifest) = serde_json::from_slice::<UpdateManifest>(&bytes) {
            if (manifest.repo.is_empty() || manifest.repo.eq_ignore_ascii_case(&expected_repo))
                && parse_semver(&manifest.version).is_some()
            {
                return Some(manifest);
            }
        }
    }
    None
}

async fn fetch_release_via_github_api(
    client: &Client,
    candidates: &[MirrorOption],
) -> Result<UpdateManifest, String> {
    let latest_url = format!(
        "https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest"
    );
    let resp = client
        .get(&latest_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| format!("GitHub API 请求失败: {e}"))?;

    let rel: GithubReleaseApi = if resp.status().is_success() {
        let body_bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("读取 GitHub Release 信息失败: {e}"))?;
        serde_json::from_slice(&body_bytes)
            .map_err(|e| format!("解析 GitHub Release 信息失败: {e}"))?
    } else if resp.status() == reqwest::StatusCode::NOT_FOUND {
        // No formal "Latest" release yet (e.g. only Pre-release exists); query recent releases list
        let list_url = format!(
            "https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases?per_page=10"
        );
        let list_resp = client
            .get(&list_url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|e| format!("GitHub API 请求失败: {e}"))?;

        if list_resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Err("未找到公开仓库或 Release（请确认仓库为公开且已发布版本）".to_string());
        }
        if !list_resp.status().is_success() {
            return Err(format!(
                "GitHub API 返回 HTTP {}",
                list_resp.status().as_u16()
            ));
        }
        let list_bytes = list_resp
            .bytes()
            .await
            .map_err(|e| format!("读取 GitHub Releases 列表失败: {e}"))?;
        let releases: Vec<GithubReleaseApi> = serde_json::from_slice(&list_bytes)
            .map_err(|e| format!("解析 GitHub Releases 列表失败: {e}"))?;
        releases
            .into_iter()
            .find(|r| !r.draft && parse_semver(&r.tag_name).is_some())
            .ok_or_else(|| "仓库暂未公开发布任何版本（Draft 草稿对外不可见）".to_string())?
    } else {
        return Err(format!("GitHub API 返回 HTTP {}", resp.status().as_u16()));
    };

    // If this release (including Pre-release) has latest-update.json attached, fetch it to preserve SHA-256 checksums
    if let Some(manifest_asset) = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(MANIFEST_FILENAME))
    {
        if let Some(mut manifest) =
            fetch_manifest_from_asset_url(client, &manifest_asset.browser_download_url, candidates)
                .await
        {
            manifest.prerelease = rel.prerelease;
            if manifest.notes.trim().is_empty() {
                if let Some(ref b) = rel.body {
                    manifest.notes = b.clone();
                }
            }
            return Ok(manifest);
        }
    }

    let version = normalize_version(&rel.tag_name);
    if parse_semver(&version).is_none() {
        return Err(format!("Release 标签版本无效: {}", rel.tag_name));
    }

    let mut platforms = HashMap::new();
    for key in ["darwin-aarch64", "darwin-x86_64", "windows-x86_64"] {
        if let Some(asset) = match_github_api_asset(&rel.assets, key) {
            platforms.insert(key.to_string(), asset);
        }
    }

    Ok(UpdateManifest {
        schema_version: 1,
        repo: format!("{GITHUB_OWNER}/{GITHUB_REPO}"),
        version,
        tag: rel.tag_name.clone(),
        published_at: rel.published_at.unwrap_or_default(),
        notes: rel.body.unwrap_or_default(),
        release_url: rel.html_url.unwrap_or_else(|| {
            format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/tag/{}", rel.tag_name)
        }),
        prerelease: rel.prerelease,
        platforms,
    })
}

fn evaluate_install_capability(asset: &PlatformAsset) -> (bool, String) {
    #[cfg(target_os = "macos")]
    {
        if asset.kind == "macos-zip" {
            match resolve_current_macos_app_bundle() {
                Ok(app_path) => {
                    let parent = app_path.parent();
                    let writable = parent.map(is_dir_writable).unwrap_or(false);
                    if writable {
                        (true, "下载完成后自动替换当前应用并重启".to_string())
                    } else {
                        (
                            false,
                            "当前安装目录需要管理员权限，下载后将为您定位安装包手动替换".to_string(),
                        )
                    }
                }
                Err(reason) => (false, reason),
            }
        } else {
            (
                false,
                "此版本提供 .dmg 安装包，下载完成后将自动打开供拖入应用程序".to_string(),
            )
        }
    }
    #[cfg(target_os = "windows")]
    {
        if asset.kind == "windows-nsis" {
            (true, "下载完成后自动运行安装程序并重启应用".to_string())
        } else if asset.kind == "windows-msi" {
            (true, "下载完成后启动 MSI 安装向导覆盖更新".to_string())
        } else {
            (false, "下载完成后将打开安装包".to_string())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = asset;
        (false, "下载完成后请手动安装".to_string())
    }
}

pub async fn check_for_updates(
    app: &AppHandle,
    updater: &Arc<UpdaterState>,
    manual: bool,
) -> Result<UpdateSnapshot, String> {
    if updater
        .check_in_progress
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(updater.snapshot());
    }

    struct ResetGuard<'a>(&'a AtomicBool);
    impl Drop for ResetGuard<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    let _guard = ResetGuard(&updater.check_in_progress);

    let cfg = {
        let mut g = updater.inner.lock().unwrap();
        if manual && !matches!(g.status.as_str(), "downloading" | "verifying" | "installing") {
            g.status = "checking".to_string();
            g.error = None;
        }
        g.config.clone()
    };
    if manual {
        push_update_state(app, &updater.snapshot());
    }

    let candidates = match build_candidate_mirrors(&cfg) {
        Ok(list) => list,
        Err(err) => {
            if manual {
                let mut g = updater.inner.lock().unwrap();
                g.status = "error".to_string();
                g.error = Some(err.clone());
                push_update_state(app, &updater.snapshot());
            }
            return Err(err);
        }
    };

    let client = build_meta_client()?;
    let mut fetched: Option<(UpdateManifest, MirrorOption)> = None;
    let mut not_found_count = 0usize;
    let mut errors = Vec::new();

    // In auto mode, race the first batch (up to 3 domestic mirrors) for sub-second response in China
    if cfg.mirror_mode == "auto" && candidates.len() > 1 {
        let first_batch_len = candidates.len().min(3);
        let first_batch = &candidates[..first_batch_len];
        let mut join_set = tokio::task::JoinSet::new();
        for mirror in first_batch {
            let c = client.clone();
            let m = mirror.clone();
            join_set.spawn(async move { fetch_manifest_via_mirror(&c, &m).await });
        }
        while let Some(res) = join_set.join_next().await {
            match res {
                Ok(Ok(pair)) => {
                    fetched = Some(pair);
                    join_set.abort_all();
                    break;
                }
                Ok(Err(ManifestFetchError::NotFound)) => {
                    not_found_count += 1;
                }
                Ok(Err(ManifestFetchError::Other(e))) => {
                    errors.push(e);
                }
                Err(_) => {}
            }
        }
        if fetched.is_none() {
            for mirror in &candidates[first_batch_len..] {
                match fetch_manifest_via_mirror(&client, mirror).await {
                    Ok(pair) => {
                        fetched = Some(pair);
                        break;
                    }
                    Err(ManifestFetchError::NotFound) => not_found_count += 1,
                    Err(ManifestFetchError::Other(e)) => errors.push(e),
                }
            }
        }
    } else {
        for mirror in &candidates {
            match fetch_manifest_via_mirror(&client, mirror).await {
                Ok(pair) => {
                    fetched = Some(pair);
                    break;
                }
                Err(ManifestFetchError::NotFound) => not_found_count += 1,
                Err(ManifestFetchError::Other(e)) => errors.push(e),
            }
        }
    }

    // Fallback to GitHub Releases API if latest-update.json doesn't exist yet (e.g. Pre-release or older release)
    let (manifest, used_mirror_name, used_mirror_id) = if let Some((m, mirror)) = fetched {
        (m, mirror.name, Some(mirror.id))
    } else if not_found_count > 0 || cfg.mirror_mode == "auto" {
        match fetch_release_via_github_api(&client, &candidates).await {
            Ok(m) => {
                let label = if m.prerelease {
                    "GitHub Release API（Pre-release）".to_string()
                } else {
                    "GitHub Release API（兼容回退）".to_string()
                };
                (m, label, None)
            }
            Err(api_err) => {
                let err_msg = if errors.is_empty() {
                    format!("检查更新失败：{api_err}")
                } else {
                    format!(
                        "国内镜像与 GitHub 均连接失败（{}），请检查网络或在更新面板切换镜像源",
                        errors[0]
                    )
                };
                if manual {
                    let mut g = updater.inner.lock().unwrap();
                    g.status = "error".to_string();
                    g.error = Some(err_msg.clone());
                    g.checked_at = Some(now_unix_secs());
                    drop(g);
                    push_update_state(app, &updater.snapshot());
                }
                return Err(err_msg);
            }
        }
    } else {
        let err_msg = errors
            .into_iter()
            .next()
            .unwrap_or_else(|| "检查更新失败，请稍后重试或切换镜像源".to_string());
        if manual {
            let mut g = updater.inner.lock().unwrap();
            g.status = "error".to_string();
            g.error = Some(err_msg.clone());
            g.checked_at = Some(now_unix_secs());
            drop(g);
            push_update_state(app, &updater.snapshot());
        }
        return Err(err_msg);
    };

    // Remember last working built-in mirror in auto mode
    if let Some(ref mirror_id) = used_mirror_id {
        if mirror_id != "custom" {
            let updated_cfg = {
                let mut g = updater.inner.lock().unwrap();
                if g.config.last_working_mirror.as_deref() != Some(mirror_id.as_str()) {
                    g.config.last_working_mirror = Some(mirror_id.clone());
                    Some(g.config.clone())
                } else {
                    None
                }
            };
            if let Some(c) = updated_cfg {
                updater.persist_config(&c);
            }
        }
    }

    let remote_ver = normalize_version(&manifest.version);
    let checked_at = now_unix_secs();

    if !is_newer_version(&remote_ver, CURRENT_VERSION) {
        let mut g = updater.inner.lock().unwrap();
        if !matches!(g.status.as_str(), "downloading" | "verifying" | "installing") {
            g.status = "up_to_date".to_string();
            g.update = None;
            g.error = None;
            g.silent_available = false;
        }
        g.active_mirror = used_mirror_name;
        g.checked_at = Some(checked_at);
        drop(g);
        let snap = updater.snapshot();
        if manual {
            push_update_state(app, &snap);
        }
        return Ok(snap);
    }

    let Some(mut asset) = select_platform_asset(&manifest) else {
        let msg = format!(
            "发现新版本 v{remote_ver}，但未找到适配 {} 的安装包",
            current_platform_label()
        );
        if manual {
            let mut g = updater.inner.lock().unwrap();
            g.status = "error".to_string();
            g.error = Some(msg.clone());
            g.checked_at = Some(checked_at);
            drop(g);
            push_update_state(app, &updater.snapshot());
        }
        return Err(msg);
    };

    let tag = if manifest.tag.is_empty() {
        format!("v{remote_ver}")
    } else {
        manifest.tag.clone()
    };
    asset.url = normalize_release_asset_url(&asset.url, &tag);
    if let Some(ref inst_url) = asset.installer_url {
        asset.installer_url = Some(normalize_release_asset_url(inst_url, &tag));
    }

    if let Err(err) = validate_platform_asset(&asset) {
        if manual {
            let mut g = updater.inner.lock().unwrap();
            g.status = "error".to_string();
            g.error = Some(err.clone());
            g.checked_at = Some(checked_at);
            drop(g);
            push_update_state(app, &updater.snapshot());
        }
        return Err(err);
    }

    let (can_auto_install, install_hint) = evaluate_install_capability(&asset);
    let latest_cfg = updater.inner.lock().unwrap().config.clone();
    let manual_download_url = build_preferred_browser_url(&asset, &latest_cfg);
    let release_url = normalize_release_page_url(&manifest.release_url, &tag);

    let info = UpdateInfo {
        version: remote_ver.clone(),
        tag,
        published_at: manifest.published_at,
        notes: manifest.notes,
        release_url,
        prerelease: manifest.prerelease,
        asset,
        mirror_used: used_mirror_name.clone(),
        can_auto_install,
        install_hint,
        manual_download_url,
    };

    let is_ignored = latest_cfg.ignored_version.as_deref() == Some(remote_ver.as_str());

    {
        let mut g = updater.inner.lock().unwrap();
        // If we already downloaded this exact version, keep ready state
        let already_ready = g.status == "ready"
            && g.update
                .as_ref()
                .map(|u| u.version == info.version)
                .unwrap_or(false)
            && g.downloaded_path
                .as_ref()
                .map(|p| p.exists())
                .unwrap_or(false);

        if !already_ready && !matches!(g.status.as_str(), "downloading" | "verifying" | "installing")
        {
            g.status = "available".to_string();
            g.downloaded_bytes = 0;
            g.total_bytes = info.asset.size;
            g.percent = 0.0;
            g.speed_bps = 0;
            g.downloaded_path = None;
        }
        g.update = Some(info);
        g.active_mirror = used_mirror_name;
        g.error = None;
        g.checked_at = Some(checked_at);
        g.silent_available = !is_ignored;
    }

    let snap = updater.snapshot();
    if manual || !is_ignored {
        push_update_state(app, &snap);
    }
    Ok(snap)
}
