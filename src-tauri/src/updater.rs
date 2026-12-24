use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use url::Url;

use crate::state::AppState;

pub const GITHUB_OWNER: &str = "xiaoyou-mete";
pub const GITHUB_REPO: &str = "hongguo-desktop";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const MANIFEST_FILENAME: &str = "latest-update.json";
const JUST_UPDATED_FILENAME: &str = "just-updated.json";
const JUST_UPDATED_MAX_AGE_SECS: u64 = 180;
const MAX_MANIFEST_BYTES: usize = 512 * 1024;
const MIN_PACKAGE_BYTES: u64 = 64 * 1024;
const MAX_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
const CHUNK_READ_TIMEOUT: Duration = Duration::from_secs(25);
const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(5);
const PERIODIC_CHECK_INTERVAL_SECS: u64 = 6 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorOption {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub description: String,
}

pub fn builtin_mirrors() -> Vec<MirrorOption> {
    vec![
        MirrorOption {
            id: "gh-proxy-com".to_string(),
            name: "GH-Proxy 主节点".to_string(),
            prefix: "https://gh-proxy.com/".to_string(),
            description: "国内高速 GitHub Release 加速节点".to_string(),
        },
        MirrorOption {
            id: "ghfast".to_string(),
            name: "GHFast 加速".to_string(),
            prefix: "https://ghfast.top/".to_string(),
            description: "国内常用 GitHub 文件镜像".to_string(),
        },
        MirrorOption {
            id: "ghproxy-net".to_string(),
            name: "GHProxy 备用节点".to_string(),
            prefix: "https://ghproxy.net/".to_string(),
            description: "稳定文件下载与断点续传节点".to_string(),
        },
        MirrorOption {
            id: "gh-proxy-org".to_string(),
            name: "GH-Proxy 边缘节点".to_string(),
            prefix: "https://gh-proxy.org/".to_string(),
            description: "多线边缘加速备用节点".to_string(),
        },
        MirrorOption {
            id: "akams".to_string(),
            name: "AKAMS 镜像".to_string(),
            prefix: "https://github.akams.cn/".to_string(),
            description: "国内 GitHub Release 备用镜像".to_string(),
        },
        MirrorOption {
            id: "direct".to_string(),
            name: "GitHub 官方直连".to_string(),
            prefix: String::new(),
            description: "直接连接 GitHub（适合已有代理或海外网络）".to_string(),
        },
    ]
}

pub fn current_platform_key() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "darwin-aarch64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "darwin-x86_64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "windows-aarch64"
    }
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
    )))]
    {
        "unsupported"
    }
}

pub fn current_platform_label() -> &'static str {
    match current_platform_key() {
        "darwin-aarch64" => "macOS (Apple Silicon)",
        "darwin-x86_64" => "macOS (Intel)",
        "windows-x86_64" => "Windows (x64)",
        "windows-aarch64" => "Windows (ARM64)",
        _ => "当前平台",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateConfig {
    #[serde(default = "default_mirror_mode")]
    pub mirror_mode: String,
    #[serde(default)]
    pub custom_mirror: String,
    #[serde(default)]
    pub last_working_mirror: Option<String>,
    #[serde(default)]
    pub ignored_version: Option<String>,
    #[serde(default = "default_true")]
    pub auto_check: bool,
}

fn default_mirror_mode() -> String {
    "auto".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            mirror_mode: default_mirror_mode(),
            custom_mirror: String::new(),
            last_working_mirror: None,
            ignored_version: None,
            auto_check: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateConfigPatch {
    pub mirror_mode: Option<String>,
    pub custom_mirror: Option<String>,
    pub ignored_version: Option<Option<String>>,
    pub auto_check: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformAsset {
    pub filename: String,
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub installer_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateManifest {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub repo: String,
    pub version: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub release_url: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub platforms: HashMap<String, PlatformAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub published_at: String,
    pub notes: String,
    pub release_url: String,
    #[serde(default)]
    pub prerelease: bool,
    pub asset: PlatformAsset,
    pub mirror_used: String,
    pub can_auto_install: bool,
    pub install_hint: String,
    pub manual_download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSnapshot {
    pub current_version: String,
    pub platform: String,
    pub platform_label: String,
    pub status: String,
    pub update: Option<UpdateInfo>,
    pub active_mirror: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub speed_bps: u64,
    pub downloaded_path: Option<String>,
    pub error: Option<String>,
    pub checked_at: Option<u64>,
    pub config: UpdateConfig,
    pub mirrors: Vec<MirrorOption>,
    pub silent_available: bool,
}

#[derive(Debug, Clone)]
struct UpdaterInner {
    status: String,
    update: Option<UpdateInfo>,
    active_mirror: String,
    downloaded_bytes: u64,
    total_bytes: u64,
    percent: f64,
    speed_bps: u64,
    downloaded_path: Option<PathBuf>,
    error: Option<String>,
    checked_at: Option<u64>,
    config: UpdateConfig,
    silent_available: bool,
    download_seq: u64,
}

pub struct UpdaterState {
    inner: Mutex<UpdaterInner>,
    cancel_download: Arc<AtomicBool>,
    check_in_progress: AtomicBool,
    config_path: Option<PathBuf>,
    cache_dir: PathBuf,
}

impl UpdaterState {
    pub fn load(app: &AppHandle) -> Arc<Self> {
        let config_path = app
            .path()
            .app_config_dir()
            .ok()
            .map(|d| d.join("update-config.json"));
        let config = config_path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<UpdateConfig>(&raw).ok())
            .map(sanitize_config)
            .unwrap_or_default();

        let cache_dir = app
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("hongguo-desktop"))
            .join("updates");

        cleanup_stale_downloads(&cache_dir);

        Arc::new(Self {
            inner: Mutex::new(UpdaterInner {
                status: "idle".to_string(),
                update: None,
                active_mirror: String::new(),
                downloaded_bytes: 0,
                total_bytes: 0,
                percent: 0.0,
                speed_bps: 0,
                downloaded_path: None,
                error: None,
                checked_at: None,
                config,
                silent_available: false,
                download_seq: 0,
            }),
            cancel_download: Arc::new(AtomicBool::new(false)),
            check_in_progress: AtomicBool::new(false),
            config_path,
            cache_dir,
        })
    }

    pub fn snapshot(&self) -> UpdateSnapshot {
        let g = self.inner.lock().unwrap();
        UpdateSnapshot {
            current_version: CURRENT_VERSION.to_string(),
            platform: current_platform_key().to_string(),
            platform_label: current_platform_label().to_string(),
            status: g.status.clone(),
            update: g.update.clone(),
            active_mirror: g.active_mirror.clone(),
            downloaded_bytes: g.downloaded_bytes,
            total_bytes: g.total_bytes,
            percent: g.percent,
            speed_bps: g.speed_bps,
            downloaded_path: g
                .downloaded_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            error: g.error.clone(),
            checked_at: g.checked_at,
            config: g.config.clone(),
            mirrors: builtin_mirrors(),
            silent_available: g.silent_available,
        }
    }

    pub fn save_config(&self, patch: UpdateConfigPatch) -> Result<UpdateSnapshot, String> {
        let cfg = {
            let mut g = self.inner.lock().unwrap();
            if let Some(mode) = patch.mirror_mode {
                let normalized = normalize_mirror_mode(&mode);
                g.config.mirror_mode = normalized;
            }
            if let Some(custom) = patch.custom_mirror {
                let trimmed = custom.trim().to_string();
                if !trimmed.is_empty() {
                    validate_mirror_prefix(&trimmed)?;
                }
                g.config.custom_mirror = normalize_mirror_prefix(&trimmed);
            }
            if let Some(ignored) = patch.ignored_version {
                g.config.ignored_version = ignored
                    .map(|v| normalize_version(&v))
                    .filter(|v| !v.is_empty());
                if g.config.ignored_version.is_some()
                    && g.update
                        .as_ref()
                        .map(|u| Some(normalize_version(&u.version)) == g.config.ignored_version)
                        .unwrap_or(false)
                {
                    g.silent_available = false;
                }
            }
            if let Some(auto) = patch.auto_check {
                g.config.auto_check = auto;
            }
            g.config = sanitize_config(g.config.clone());
            // Update manual download URL if an update is currently loaded
            let cfg_clone = g.config.clone();
            if let Some(ref mut upd) = g.update {
                upd.manual_download_url =
                    build_preferred_browser_url(&upd.asset, &cfg_clone);
            }
            cfg_clone
        };

        self.persist_config(&cfg);
        Ok(self.snapshot())
    }

    fn persist_config(&self, cfg: &UpdateConfig) {
        if let Some(ref path) = self.config_path {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(cfg) {
                let _ = fs::write(path, json);
            }
        }
    }

    pub fn cancel_download(&self, app: &AppHandle) -> UpdateSnapshot {
        self.cancel_download.store(true, Ordering::SeqCst);
        {
            let mut g = self.inner.lock().unwrap();
            if matches!(g.status.as_str(), "downloading" | "verifying") {
                g.status = if g.update.is_some() {
                    "available".to_string()
                } else {
                    "idle".to_string()
                };
                g.downloaded_bytes = 0;
                g.speed_bps = 0;
                g.percent = 0.0;
                g.error = None;
            }
        }
        let snap = self.snapshot();
        push_update_state(app, &snap);
        snap
    }
}

pub fn push_update_state(app: &AppHandle, snapshot: &UpdateSnapshot) {
    if let Ok(payload) = serde_json::to_string(snapshot) {
        if let Some(win) = app.get_webview_window("main") {
            let js = format!("window.__HONGGUO_DESKTOP__?.onUpdateState({payload});");
            let _ = win.eval(&js);
        }
    }
}

fn cleanup_stale_downloads(dir: &Path) {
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

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn normalize_mirror_mode(mode: &str) -> String {
    let m = mode.trim();
    if m == "auto" || m == "custom" {
        return m.to_string();
    }
    if builtin_mirrors().iter().any(|opt| opt.id == m) {
        return m.to_string();
    }
    "auto".to_string()
}

pub fn normalize_mirror_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    }
}

pub fn validate_mirror_prefix(raw: &str) -> Result<String, String> {
    let normalized = normalize_mirror_prefix(raw);
    if normalized.is_empty() {
        return Err("自定义镜像地址不能为空".to_string());
    }
    let parsed = Url::parse(&normalized).map_err(|_| "自定义镜像地址格式无效，请以 https:// 开头".to_string())?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err("自定义镜像地址仅支持 http 或 https 协议".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("自定义镜像地址缺少有效域名".to_string());
    }
    Ok(normalized)
}

fn sanitize_config(mut cfg: UpdateConfig) -> UpdateConfig {
    cfg.mirror_mode = normalize_mirror_mode(&cfg.mirror_mode);
    if !cfg.custom_mirror.is_empty() {
        match validate_mirror_prefix(&cfg.custom_mirror) {
            Ok(valid) => cfg.custom_mirror = valid,
            Err(_) => cfg.custom_mirror.clear(),
        }
    }
    if let Some(ref last) = cfg.last_working_mirror {
        if !builtin_mirrors().iter().any(|m| m.id == *last) {
            cfg.last_working_mirror = None;
        }
    }
    cfg
}

pub fn build_candidate_mirrors(cfg: &UpdateConfig) -> Result<Vec<MirrorOption>, String> {
    let all = builtin_mirrors();
    match cfg.mirror_mode.as_str() {
        "custom" => {
            let prefix = validate_mirror_prefix(&cfg.custom_mirror)?;
            Ok(vec![MirrorOption {
                id: "custom".to_string(),
                name: "自定义镜像".to_string(),
                prefix,
                description: "用户自定义 GitHub 代理地址".to_string(),
            }])
        }
        "auto" => {
            let mut ordered = Vec::with_capacity(all.len());
            if let Some(ref last_id) = cfg.last_working_mirror {
                if let Some(found) = all.iter().find(|m| m.id == *last_id) {
                    ordered.push(found.clone());
                }
            }
            for m in all {
                if !ordered.iter().any(|o| o.id == m.id) {
                    ordered.push(m);
                }
            }
            Ok(ordered)
        }
        specific => {
            if let Some(found) = all.into_iter().find(|m| m.id == specific) {
                Ok(vec![found])
            } else {
                Ok(builtin_mirrors())
            }
        }
    }
}

pub fn apply_mirror_url(mirror: &MirrorOption, github_url: &str) -> String {
    if mirror.prefix.is_empty() {
        github_url.to_string()
    } else {
        let prefix = normalize_mirror_prefix(&mirror.prefix);
        format!("{prefix}{github_url}")
    }
}

fn build_preferred_browser_url(asset: &PlatformAsset, cfg: &UpdateConfig) -> String {
    let canonical = asset.installer_url.as_deref().unwrap_or(&asset.url);
    if let Ok(candidates) = build_candidate_mirrors(cfg) {
        if let Some(first) = candidates.first() {
            return apply_mirror_url(first, canonical);
        }
    }
    canonical.to_string()
}

pub fn normalize_version(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).to_string()
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedSemver {
    nums: Vec<u64>,
    prerelease: Option<String>,
}

fn parse_semver(raw: &str) -> Option<ParsedSemver> {
    let clean = normalize_version(raw);
    if clean.is_empty() {
        return None;
    }
    let without_build = clean.split('+').next().unwrap_or(&clean);
    let mut parts = without_build.splitn(2, '-');
    let core = parts.next()?;
    let prerelease = parts.next().map(|s| s.to_string()).filter(|s| !s.is_empty());
    let mut nums = Vec::new();
    for seg in core.split('.') {
        if seg.is_empty() || !seg.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        nums.push(seg.parse::<u64>().ok()?);
    }
    if nums.is_empty() {
        return None;
    }
    Some(ParsedSemver { nums, prerelease })
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    let (Some(r), Some(c)) = (parse_semver(remote), parse_semver(current)) else {
        return false;
    };
    let len = r.nums.len().max(c.nums.len());
    for i in 0..len {
        let rv = *r.nums.get(i).unwrap_or(&0);
        let cv = *c.nums.get(i).unwrap_or(&0);
        if rv != cv {
            return rv > cv;
        }
    }
    match (&r.prerelease, &c.prerelease) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(rp), Some(cp)) => rp > cp,
        (None, None) => false,
    }
}

pub fn is_valid_release_asset_url(url_str: &str) -> bool {
    let expected_prefix = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/"
    );
    if !url_str.starts_with(&expected_prefix) {
        return false;
    }
    let Ok(parsed) = Url::parse(url_str) else {
        return false;
    };
    if parsed.scheme() != "https" || parsed.host_str() != Some("github.com") {
        return false;
    }
    !url_str.contains("..") && !url_str.contains('\\') && !url_str.chars().any(|c| c.is_control())
}

pub fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 180
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.starts_with('.')
        && !name.chars().any(|c| c.is_control())
}

pub fn normalize_release_asset_url(raw: &str, tag: &str) -> String {
    let untagged_prefix = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/untagged-"
    );
    if !tag.is_empty() && raw.starts_with(&untagged_prefix) {
        if let Some(rest) = raw.strip_prefix(&untagged_prefix) {
            if let Some((_, file_part)) = rest.split_once('/') {
                if !file_part.is_empty() {
                    return format!(
                        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{tag}/{file_part}"
                    );
                }
            }
        }
    }
    raw.to_string()
}

fn normalize_release_page_url(raw: &str, tag: &str) -> String {
    let untagged_prefix = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/tag/untagged-"
    );
    if raw.is_empty() || raw.starts_with(&untagged_prefix) {
        format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/tag/{tag}")
    } else {
        raw.to_string()
    }
}

fn validate_platform_asset(asset: &PlatformAsset) -> Result<(), String> {
    if !is_safe_filename(&asset.filename) {
        return Err("更新清单中的文件名不合法".to_string());
    }
    if !is_valid_release_asset_url(&asset.url) {
        return Err("更新清单中的下载地址不在官方仓库范围内，已拒绝".to_string());
    }
    if let Some(ref inst_url) = asset.installer_url {
        if !is_valid_release_asset_url(inst_url) {
            return Err("更新清单中的备用安装包地址不合法".to_string());
        }
    }
    if let Some(ref sha) = asset.sha256 {
        let s = sha.trim();
        if !s.is_empty() && (s.len() != 64 || !s.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err("更新清单中的 SHA-256 校验值格式无效".to_string());
        }
    }
    Ok(())
}

fn select_platform_asset(manifest: &UpdateManifest) -> Option<PlatformAsset> {
    let key = current_platform_key();
    if let Some(a) = manifest.platforms.get(key) {
        return Some(a.clone());
    }
    // Windows ARM64 can run x64 installer under emulation
    if key == "windows-aarch64" {
        if let Some(a) = manifest.platforms.get("windows-x86_64") {
            return Some(a.clone());
        }
    }
    None
}

fn build_meta_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .user_agent(format!("HongguoDesktop/{CURRENT_VERSION}"))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))
}

fn build_download_client() -> Result<Client, String> {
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
struct GithubReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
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

fn match_github_api_asset(assets: &[GithubReleaseAsset], platform_key: &str) -> Option<PlatformAsset> {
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

fn compute_file_sha256(path: &Path) -> Result<String, String> {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JustUpdatedMarker {
    pub from_version: String,
    pub to_version: String,
    pub updated_at: u64,
}

fn just_updated_marker_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join(JUST_UPDATED_FILENAME))
}

pub fn write_just_updated_marker(app: &AppHandle, to_version: &str) {
    let Some(path) = just_updated_marker_path(app) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let marker = JustUpdatedMarker {
        from_version: CURRENT_VERSION.to_string(),
        to_version: normalize_version(to_version),
        updated_at: now_unix_secs(),
    };
    if let Ok(json) = serde_json::to_string(&marker) {
        let _ = fs::write(path, json);
    }
}

pub fn take_just_updated_marker(app: &AppHandle) -> Option<JustUpdatedMarker> {
    let path = just_updated_marker_path(app)?;
    let raw = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    let marker: JustUpdatedMarker = serde_json::from_str(&raw).ok()?;
    let age = now_unix_secs().saturating_sub(marker.updated_at);
    if age <= JUST_UPDATED_MAX_AGE_SECS
        && normalize_version(&marker.to_version) == normalize_version(CURRENT_VERSION)
    {
        Some(marker)
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallResult {
    pub launched: bool,
    pub will_restart: bool,
    pub message: String,
}

pub async fn install_downloaded_update(
    app: &AppHandle,
    updater: &Arc<UpdaterState>,
) -> Result<InstallResult, String> {
    let (info, path) = {
        let mut g = updater.inner.lock().unwrap();
        let Some(info) = g.update.clone() else {
            return Err("未找到更新信息，请重新检查更新".to_string());
        };
        let Some(path) = g.downloaded_path.clone() else {
            return Err("尚未下载更新包，请先下载".to_string());
        };
        g.status = "installing".to_string();
        g.error = None;
        (info, path)
    };
    push_update_state(app, &updater.snapshot());

    let res = install_downloaded_update_inner(app, &info, &path).await;
    match res {
        Ok(install_res) => {
            if install_res.will_restart {
                write_just_updated_marker(app, &info.version);
                let app_exit = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    let state = app_exit.state::<AppState>();
                    if let Some(win) = app_exit.get_webview_window("main") {
                        crate::capture_normal_bounds(&win, &state);
                        state.save_bounds(&app_exit);
                        let _ = win.hide();
                    }
                    if let Some(mini) = app_exit.get_webview_window("mini") {
                        let _ = mini.hide();
                    }
                    state.is_quitting.store(true, Ordering::SeqCst);
                    app_exit.exit(0);
                });
            } else {
                let mut g = updater.inner.lock().unwrap();
                g.status = "ready".to_string();
                drop(g);
                push_update_state(app, &updater.snapshot());
            }
            Ok(install_res)
        }
        Err(err) => {
            let mut g = updater.inner.lock().unwrap();
            g.status = "error".to_string();
            g.error = Some(err.clone());
            drop(g);
            push_update_state(app, &updater.snapshot());
            Err(err)
        }
    }
}

async fn install_downloaded_update_inner(
    _app: &AppHandle,
    info: &UpdateInfo,
    path: &Path,
) -> Result<InstallResult, String> {
    let meta = fs::symlink_metadata(path).map_err(|_| "未找到已下载的更新包，请重新下载".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("更新包文件状态异常，请重新下载".to_string());
    }

    if let Some(ref expected_sha) = info.asset.sha256 {
        let expected = expected_sha.trim().to_string();
        if !expected.is_empty() {
            let p = path.to_path_buf();
            let actual = tokio::task::spawn_blocking(move || compute_file_sha256(&p))
                .await
                .map_err(|e| format!("校验线程异常: {e}"))??;
            if !actual.eq_ignore_ascii_case(&expected) {
                return Err("安装前二次校验失败，更新包可能已损坏，请重新下载".to_string());
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let p = path.to_path_buf();
        let kind = info.asset.kind.clone();
        let expected_ver = info.version.clone();
        tokio::task::spawn_blocking(move || install_on_macos(&p, &kind, &expected_ver))
            .await
            .map_err(|e| format!("安装线程异常: {e}"))?
    }

    #[cfg(target_os = "windows")]
    {
        let p = path.to_path_buf();
        let kind = info.asset.kind.clone();
        tokio::task::spawn_blocking(move || install_on_windows(&p, &kind))
            .await
            .map_err(|e| format!("安装线程异常: {e}"))?
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (info, path);
        Err("当前平台暂不支持应用内自动安装，请使用浏览器手动下载".to_string())
    }
}

#[cfg(target_os = "macos")]
pub fn resolve_macos_app_bundle_from_exe(exe: &Path) -> Result<PathBuf, String> {
    let normalized = exe.to_string_lossy();
    let Some(idx) = normalized.find(".app/Contents/MacOS/") else {
        return Err("当前运行于非 .app 安装环境（如开发模式），下载后将为您打开安装包".to_string());
    };
    let app_path_str = &normalized[..idx + 4];
    if app_path_str.starts_with("/Volumes/") {
        return Err("请先将应用拖入“应用程序”文件夹后重新打开，再使用自动更新".to_string());
    }
    if app_path_str.contains("/AppTranslocation/") {
        return Err("应用处于系统随机化隔离路径，请先移入“应用程序”后再更新".to_string());
    }
    Ok(PathBuf::from(app_path_str))
}

#[cfg(target_os = "macos")]
fn resolve_current_macos_app_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取当前应用路径: {e}"))?;
    let canon = fs::canonicalize(&exe).unwrap_or(exe);
    resolve_macos_app_bundle_from_exe(&canon)
}

#[cfg(target_os = "macos")]
fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".hg-write-probe-{}", std::process::id()));
    match fs::File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "macos")]
fn read_plist_value(plist_path: &Path, key: &str) -> Result<String, String> {
    let out = std::process::Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", &format!("Print :{key}")])
        .arg(plist_path)
        .output()
        .map_err(|e| format!("读取应用配置失败: {e}"))?;
    if !out.status.success() {
        return Err(format!("读取 Info.plist 字段 {key} 失败"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(target_os = "macos")]
fn find_single_staged_app(staging_dir: &Path) -> Result<PathBuf, String> {
    let mut apps = Vec::new();
    let entries = fs::read_dir(staging_dir).map_err(|e| format!("读取解压目录失败: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".app") && !name.starts_with("._") {
            let p = entry.path();
            let meta = fs::symlink_metadata(&p).map_err(|_| "更新包目录状态异常".to_string())?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err("更新包包含非法符号链接，已取消安装".to_string());
            }
            apps.push(p);
        }
    }
    if apps.len() != 1 {
        return Err("更新包结构异常，未找到唯一的应用目录".to_string());
    }
    Ok(apps.remove(0))
}

#[cfg(target_os = "macos")]
fn build_macos_replace_script() -> &'static str {
    r#"#!/bin/sh
set -u
OLD_PID="$1"
TARGET_APP="$2"
STAGED_APP="$3"
BACKUP_APP="$4"
STAGING_DIR="$5"

i=0
while [ "$i" -lt 600 ]; do
  if ! kill -0 "$OLD_PID" 2>/dev/null; then
    break
  fi
  sleep 0.05
  i=$((i + 1))
done

if kill -0 "$OLD_PID" 2>/dev/null; then
  rm -rf "$STAGING_DIR"
  exit 1
fi

if ! mv "$TARGET_APP" "$BACKUP_APP"; then
  rm -rf "$STAGING_DIR"
  exit 1
fi

if ! mv "$STAGED_APP" "$TARGET_APP"; then
  mv "$BACKUP_APP" "$TARGET_APP" 2>/dev/null || true
  rm -rf "$STAGING_DIR"
  exit 1
fi

# Launch the new version immediately after atomic swap; clean up backup asynchronously
/usr/bin/open -n "$TARGET_APP" || /usr/bin/open "$TARGET_APP"
(rm -rf "$STAGING_DIR" >/dev/null 2>&1 &)
"#
}

#[cfg(target_os = "macos")]
fn install_on_macos(
    pkg_path: &Path,
    kind: &str,
    expected_version: &str,
) -> Result<InstallResult, String> {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    if kind == "macos-dmg" || pkg_path.extension().and_then(|s| s.to_str()) == Some("dmg") {
        let status = Command::new("/usr/bin/open")
            .arg(pkg_path)
            .status()
            .map_err(|e| format!("打开 DMG 安装包失败: {e}"))?;
        if !status.success() {
            return Err("无法打开 DMG 安装包".to_string());
        }
        return Ok(InstallResult {
            launched: true,
            will_restart: false,
            message: "已打开 DMG 安装包，请将红果短剧拖入“应用程序”完成替换".to_string(),
        });
    }

    let target_app = match resolve_current_macos_app_bundle() {
        Ok(p) if p.exists() => p,
        Ok(_) | Err(_) => {
            let _ = Command::new("/usr/bin/open").arg("-R").arg(pkg_path).status();
            return Ok(InstallResult {
                launched: true,
                will_restart: false,
                message: "当前不在“应用程序”目录中运行，已在 Finder 中为您定位到新版本压缩包".to_string(),
            });
        }
    };

    let Some(parent_dir) = target_app.parent() else {
        return Err("无法解析应用安装目录".to_string());
    };
    if !is_dir_writable(parent_dir) {
        let _ = Command::new("/usr/bin/open").arg("-R").arg(pkg_path).status();
        return Ok(InstallResult {
            launched: true,
            will_restart: false,
            message: "当前安装目录没有写入权限，已在 Finder 中为您定位到更新包，请手动解压覆盖".to_string(),
        });
    }

    let current_plist = target_app.join("Contents/Info.plist");
    let current_bundle_id = read_plist_value(&current_plist, "CFBundleIdentifier")?;

    let staging_dir = parent_dir.join(format!(
        ".hongguo-update-{}-{}",
        std::process::id(),
        now_unix_secs()
    ));
    fs::create_dir_all(&staging_dir).map_err(|e| format!("创建临时解压目录失败: {e}"))?;

    let result = (|| -> Result<InstallResult, String> {
        let pkg_name_lower = pkg_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let extract_status = if pkg_name_lower.ends_with(".tar.gz") || pkg_name_lower.ends_with(".tgz") {
            Command::new("/usr/bin/tar")
                .arg("-xzf")
                .arg(pkg_path)
                .arg("-C")
                .arg(&staging_dir)
                .status()
                .map_err(|e| format!("解压更新包失败: {e}"))?
        } else {
            Command::new("/usr/bin/ditto")
                .args(["-x", "-k"])
                .arg(pkg_path)
                .arg(&staging_dir)
                .status()
                .map_err(|e| format!("解压更新包失败: {e}"))?
        };
        if !extract_status.success() {
            return Err("解压更新包失败，文件可能已损坏".to_string());
        }

        let staged_app = find_single_staged_app(&staging_dir)?;
        let staged_plist = staged_app.join("Contents/Info.plist");
        let plist_meta =
            fs::symlink_metadata(&staged_plist).map_err(|_| "更新包缺少 Info.plist".to_string())?;
        if plist_meta.file_type().is_symlink() || !plist_meta.is_file() {
            return Err("更新包 Info.plist 非法，已取消安装".to_string());
        }

        let staged_bundle_id = read_plist_value(&staged_plist, "CFBundleIdentifier")?;
        if staged_bundle_id != current_bundle_id {
            return Err("更新包应用标识与当前程序不一致，已取消安装".to_string());
        }

        let staged_ver = read_plist_value(&staged_plist, "CFBundleShortVersionString")?;
        if !expected_version.is_empty()
            && normalize_version(&staged_ver) != normalize_version(expected_version)
        {
            return Err(format!(
                "更新包版本（{staged_ver}）与预期版本（{expected_version}）不一致，已取消安装"
            ));
        }

        let executable_name = read_plist_value(&staged_plist, "CFBundleExecutable")?;
        if !is_safe_filename(&executable_name) {
            return Err("更新包可执行文件名异常，已取消安装".to_string());
        }
        let executable_path = staged_app.join("Contents/MacOS").join(&executable_name);
        let exe_meta = fs::symlink_metadata(&executable_path)
            .map_err(|_| "更新包缺少主程序可执行文件，已取消安装".to_string())?;
        if exe_meta.file_type().is_symlink() || !exe_meta.is_file() {
            return Err("更新包可执行文件非法，已取消安装".to_string());
        }

        // Verify CPU architecture compatibility via lipo
        let lipo_out = Command::new("/usr/bin/lipo")
            .arg("-archs")
            .arg(&executable_path)
            .output()
            .map_err(|e| format!("校验更新包架构失败: {e}"))?;
        if lipo_out.status.success() {
            let archs_str = String::from_utf8_lossy(&lipo_out.stdout);
            let archs: Vec<&str> = archs_str.split_whitespace().collect();
            let compatible = if cfg!(target_arch = "aarch64") {
                archs.contains(&"arm64") || archs.contains(&"x86_64")
            } else {
                archs.contains(&"x86_64")
            };
            if !compatible {
                return Err("更新包架构与当前 Mac 不兼容，已取消安装".to_string());
            }
        }

        // Clear quarantine attribute before swap so macOS Gatekeeper won't block launch
        let _ = Command::new("/usr/bin/xattr")
            .args(["-cr"])
            .arg(&staged_app)
            .status();

        let backup_app = staging_dir.join("backup.app");
        let script_path = staging_dir.join("apply-update.sh");
        fs::write(&script_path, build_macos_replace_script())
            .map_err(|e| format!("写入更新脚本失败: {e}"))?;
        fs::set_permissions(&script_path, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("设置更新脚本权限失败: {e}"))?;

        Command::new("/bin/sh")
            .arg(&script_path)
            .arg(std::process::id().to_string())
            .arg(&target_app)
            .arg(&staged_app)
            .arg(&backup_app)
            .arg(&staging_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("启动更新替换脚本失败: {e}"))?;

        Ok(InstallResult {
            launched: true,
            will_restart: true,
            message: "正在安装新版本并重启应用...".to_string(),
        })
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    result
}

#[cfg(target_os = "windows")]
fn install_on_windows(pkg_path: &Path, kind: &str) -> Result<InstallResult, String> {
    use std::process::{Command, Stdio};

    let ext = pkg_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if kind == "windows-msi" || ext == "msi" {
        Command::new("msiexec")
            .arg("/i")
            .arg(pkg_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("启动 MSI 安装程序失败: {e}"))?;
        return Ok(InstallResult {
            launched: true,
            will_restart: true,
            message: "正在启动安装向导，当前应用将自动退出...".to_string(),
        });
    }

    // Tauri v2 NSIS installer supports /P (passive progress) /UPDATE (update mode) /R (relaunch)
    Command::new(pkg_path)
        .args(["/P", "/UPDATE", "/R"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("启动安装程序失败: {e}"))?;

    Ok(InstallResult {
        launched: true,
        will_restart: true,
        message: "正在启动安装程序更新并重启应用...".to_string(),
    })
}

pub fn spawn_startup_auto_check(app: AppHandle, updater: Arc<UpdaterState>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_CHECK_DELAY).await;
        loop {
            let (auto_enabled, busy, last_checked) = {
                let g = updater.inner.lock().unwrap();
                let busy = matches!(
                    g.status.as_str(),
                    "checking" | "downloading" | "verifying" | "ready" | "installing"
                );
                (g.config.auto_check, busy, g.checked_at)
            };

            let now = now_unix_secs();
            let due = match last_checked {
                None => true,
                Some(ts) => now.saturating_sub(ts) >= PERIODIC_CHECK_INTERVAL_SECS.saturating_sub(60),
            };

            if auto_enabled && !busy && due {
                if let Err(err) = check_for_updates(&app, &updater, false).await {
                    eprintln!("[Updater] silent periodic check skipped: {err}");
                }
            }

            let next_sleep_secs = {
                let g = updater.inner.lock().unwrap();
                match g.checked_at {
                    Some(ts) => {
                        let elapsed = now_unix_secs().saturating_sub(ts);
                        PERIODIC_CHECK_INTERVAL_SECS
                            .saturating_sub(elapsed)
                            .clamp(60, PERIODIC_CHECK_INTERVAL_SECS)
                    }
                    None => PERIODIC_CHECK_INTERVAL_SECS,
                }
            };
            tokio::time::sleep(Duration::from_secs(next_sleep_secs)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert!(is_newer_version("0.1.2", "0.1.1"));
        assert!(is_newer_version("v0.1.10", "0.1.2"));
        assert!(is_newer_version("0.2.0", "0.1.9"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(is_newer_version("0.2.0", "0.2.0-beta.1"));
        assert!(!is_newer_version("0.1.1", "0.1.1"));
        assert!(!is_newer_version("v0.1.1", "0.1.1"));
        assert!(!is_newer_version("0.1.0", "0.1.1"));
        assert!(!is_newer_version("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer_version("invalid", "0.1.1"));
    }

    #[test]
    fn test_mirror_url_rewriting() {
        let url = "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe";
        let ghproxy = MirrorOption {
            id: "gh-proxy-com".into(),
            name: "GH-Proxy".into(),
            prefix: "https://gh-proxy.com/".into(),
            description: String::new(),
        };
        assert_eq!(
            apply_mirror_url(&ghproxy, url),
            "https://gh-proxy.com/https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe"
        );

        let no_slash = MirrorOption {
            id: "custom".into(),
            name: "Custom".into(),
            prefix: "https://proxy.example.com".into(),
            description: String::new(),
        };
        assert_eq!(
            apply_mirror_url(&no_slash, url),
            "https://proxy.example.com/https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe"
        );

        let direct = MirrorOption {
            id: "direct".into(),
            name: "Direct".into(),
            prefix: String::new(),
            description: String::new(),
        };
        assert_eq!(apply_mirror_url(&direct, url), url);
    }

    #[test]
    fn test_release_url_validation() {
        assert!(is_valid_release_asset_url(
            "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_windows_x64.exe"
        ));
        assert!(!is_valid_release_asset_url(
            "https://evil.example.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe"
        ));
        assert!(!is_valid_release_asset_url(
            "https://github.com/other/repo/releases/download/v0.1.2/app.exe"
        ));
        assert!(!is_valid_release_asset_url(
            "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/../../evil.exe"
        ));
    }

    #[test]
    fn test_untagged_draft_url_normalization() {
        assert_eq!(
            normalize_release_asset_url(
                "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/untagged-bfdae9a8c4cb09794b00/hongguo-desktop_0.2.1_macos_arm64.app.zip",
                "v0.2.1"
            ),
            "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.2.1/hongguo-desktop_0.2.1_macos_arm64.app.zip"
        );
        assert_eq!(
            normalize_release_page_url(
                "https://github.com/xiaoyou-mete/hongguo-desktop/releases/tag/untagged-bfdae9a8c4cb09794b00",
                "v0.2.1"
            ),
            "https://github.com/xiaoyou-mete/hongguo-desktop/releases/tag/v0.2.1"
        );
    }

    #[test]
    fn test_github_api_asset_matching() {
        let assets = vec![
            GithubReleaseAsset {
                name: "hongguo-desktop_0.1.2_macos_arm64.dmg".into(),
                browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_macos_arm64.dmg".into(),
                size: 1000,
            },
            GithubReleaseAsset {
                name: "hongguo-desktop_0.1.2_macos_arm64.app.zip".into(),
                browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_macos_arm64.app.zip".into(),
                size: 900,
            },
            GithubReleaseAsset {
                name: "hongguo-desktop_0.1.2_macos_x64.dmg".into(),
                browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_macos_x64.dmg".into(),
                size: 1100,
            },
            GithubReleaseAsset {
                name: "hongguo-desktop_0.1.2_windows_x64.exe".into(),
                browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_windows_x64.exe".into(),
                size: 1200,
            },
        ];

        let mac_arm = match_github_api_asset(&assets, "darwin-aarch64").unwrap();
        assert_eq!(mac_arm.kind, "macos-zip");
        assert!(mac_arm.filename.ends_with(".app.zip"));
        assert!(mac_arm.installer_url.as_deref().unwrap().ends_with(".dmg"));

        let mac_x64 = match_github_api_asset(&assets, "darwin-x86_64").unwrap();
        assert_eq!(mac_x64.kind, "macos-dmg");

        let win = match_github_api_asset(&assets, "windows-x86_64").unwrap();
        assert_eq!(win.kind, "windows-nsis");
        assert!(win.filename.ends_with(".exe"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn test_macos_bundle_path_resolution() {
        assert_eq!(
            resolve_macos_app_bundle_from_exe(Path::new(
                "/Applications/HongguoDesktop.app/Contents/MacOS/hongguo-desktop"
            ))
            .unwrap(),
            PathBuf::from("/Applications/HongguoDesktop.app")
        );
        assert!(resolve_macos_app_bundle_from_exe(Path::new(
            "/Volumes/HongguoDesktop/HongguoDesktop.app/Contents/MacOS/hongguo-desktop"
        ))
        .is_err());
        assert!(resolve_macos_app_bundle_from_exe(Path::new(
            "/private/var/folders/xx/AppTranslocation/abc/d/HongguoDesktop.app/Contents/MacOS/hongguo-desktop"
        ))
        .is_err());
        assert!(resolve_macos_app_bundle_from_exe(Path::new(
            "/Users/dev/project/target/debug/hongguo-desktop"
        ))
        .is_err());
    }
}
