mod config;
mod download;
mod install;
mod manifest;

#[cfg(test)]
mod tests;

pub use config::normalize_version;
pub use download::start_download_update;
pub use install::{install_downloaded_update, take_just_updated_marker, InstallResult};
pub use manifest::check_for_updates;

use config::{
    build_preferred_browser_url, normalize_mirror_mode, normalize_mirror_prefix, now_unix_secs,
    sanitize_config, validate_mirror_prefix,
};
#[cfg(test)]
use config::{
    apply_mirror_url, is_newer_version, is_valid_release_asset_url, normalize_release_asset_url,
};
#[cfg(target_os = "macos")]
#[cfg(test)]
pub(super) use install::resolve_macos_app_bundle_from_exe;
use download::cleanup_stale_downloads;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub const GITHUB_OWNER: &str = "xiaoyou-mete";
pub const GITHUB_REPO: &str = "hongguo-desktop";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

pub(super) const MANIFEST_FILENAME: &str = "latest-update.json";
pub(super) const JUST_UPDATED_FILENAME: &str = "just-updated.json";
pub(super) const JUST_UPDATED_MAX_AGE_SECS: u64 = 180;
pub(super) const MAX_MANIFEST_BYTES: usize = 512 * 1024;
pub(super) const MIN_PACKAGE_BYTES: u64 = 64 * 1024;
pub(super) const MAX_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
pub(super) const CHUNK_READ_TIMEOUT: Duration = Duration::from_secs(25);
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
pub(super) struct UpdaterInner {
    pub(super) status: String,
    pub(super) update: Option<UpdateInfo>,
    pub(super) active_mirror: String,
    pub(super) downloaded_bytes: u64,
    pub(super) total_bytes: u64,
    pub(super) percent: f64,
    pub(super) speed_bps: u64,
    pub(super) downloaded_path: Option<PathBuf>,
    pub(super) error: Option<String>,
    pub(super) checked_at: Option<u64>,
    pub(super) config: UpdateConfig,
    pub(super) silent_available: bool,
    pub(super) download_seq: u64,
}

pub struct UpdaterState {
    pub(super) inner: Mutex<UpdaterInner>,
    pub(super) cancel_download: Arc<AtomicBool>,
    pub(super) check_in_progress: AtomicBool,
    pub(super) config_path: Option<PathBuf>,
    pub(super) cache_dir: PathBuf,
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

