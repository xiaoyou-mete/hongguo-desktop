use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Manager};

pub const DEFAULT_WIDTH: f64 = 1280.0;
pub const DEFAULT_HEIGHT: f64 = 820.0;
pub const MINI_WIDTH: f64 = 270.0;
pub const MINI_HEIGHT: f64 = 480.0;
pub const MINI_LAND_WIDTH: f64 = 480.0;
pub const MINI_LAND_HEIGHT: f64 = 270.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedBounds {
    pub width: f64,
    pub height: f64,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

impl Default for SavedBounds {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            x: None,
            y: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MiniEpisodeItem {
    pub vid: String,
    pub vid_index: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiniSession {
    pub series_id: String,
    #[serde(default)]
    pub series_title: String,
    #[serde(default)]
    pub episodes: Vec<MiniEpisodeItem>,
    #[serde(default)]
    pub current_index: usize,
    #[serde(default)]
    pub current_time: f64,
    #[serde(default = "default_quality")]
    pub preferred_quality: String,
    #[serde(default = "default_rate")]
    pub playback_rate: f64,
    #[serde(default = "default_true")]
    pub auto_next: bool,
    #[serde(default = "default_true")]
    pub muted: bool,
    #[serde(default = "default_volume")]
    pub volume: f64,
    #[serde(default)]
    pub session_id: u64,
}

fn default_quality() -> String {
    "auto".to_string()
}

fn default_rate() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_volume() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiniProgressUpdate {
    pub series_id: String,
    pub vid: String,
    pub vid_index: u32,
    pub current_time: f64,
    #[serde(default)]
    pub preferred_quality: Option<String>,
    #[serde(default)]
    pub playback_rate: Option<f64>,
    #[serde(default)]
    pub auto_next: Option<bool>,
    #[serde(default)]
    pub muted: Option<bool>,
    #[serde(default)]
    pub volume: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplashInfo {
    pub version: String,
    pub just_updated: bool,
    pub from_version: Option<String>,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopStateSnapshot {
    pub always_on_top: bool,
    pub mini_mode: bool,
    pub mini_pin: bool,
    pub mini_landscape: bool,
    pub mini_autohide: bool,
    pub platform: String,
}

#[derive(Debug, Clone)]
pub struct InnerState {
    pub always_on_top: bool,
    pub mini_mode: bool,
    pub mini_pin: bool,
    pub mini_landscape: bool,
    pub mini_autohide: bool,
    pub mini_hidden_by_hover: bool,
    pub mini_rect: Option<(i32, i32, i32, i32)>,
    pub mini_grace_until: Option<Instant>,
    pub mini_session: Option<MiniSession>,
    pub mini_session_seq: u64,
    pub last_mini_progress: Option<MiniProgressUpdate>,
    pub normal_bounds: SavedBounds,
}

pub struct AppState {
    pub inner: Mutex<InnerState>,
    pub is_quitting: AtomicBool,
    pub main_revealed: AtomicBool,
    pub splash_info: Mutex<SplashInfo>,
}

impl AppState {
    pub fn load(app: &AppHandle) -> Self {
        let normal_bounds = state_file_path(app)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<SavedBounds>(&raw).ok())
            .map(sanitize_bounds)
            .unwrap_or_default();

        let version = crate::updater::CURRENT_VERSION.to_string();
        let splash_info = match crate::updater::take_just_updated_marker(app) {
            Some(marker) => SplashInfo {
                stage: format!("更新完成，正在启动 v{version}..."),
                version,
                just_updated: true,
                from_version: Some(marker.from_version),
            },
            None => SplashInfo {
                version,
                just_updated: false,
                from_version: None,
                stage: "正在启动红果短剧...".to_string(),
            },
        };

        Self {
            inner: Mutex::new(InnerState {
                always_on_top: false,
                mini_mode: false,
                mini_pin: true,
                mini_landscape: false,
                mini_autohide: true,
                mini_hidden_by_hover: false,
                mini_rect: None,
                mini_grace_until: None,
                mini_session: None,
                mini_session_seq: 0,
                last_mini_progress: None,
                normal_bounds,
            }),
            is_quitting: AtomicBool::new(false),
            main_revealed: AtomicBool::new(false),
            splash_info: Mutex::new(splash_info),
        }
    }

    pub fn splash_info(&self) -> SplashInfo {
        self.splash_info.lock().unwrap().clone()
    }

    pub fn update_splash_stage(&self, stage: &str) -> String {
        let mut info = self.splash_info.lock().unwrap();
        let next = if info.just_updated {
            format!("更新完成，{stage}")
        } else {
            stage.to_string()
        };
        info.stage = next.clone();
        next
    }

    pub fn snapshot(&self) -> DesktopStateSnapshot {
        let guard = self.inner.lock().unwrap();
        DesktopStateSnapshot {
            always_on_top: guard.always_on_top,
            mini_mode: guard.mini_mode,
            mini_pin: guard.mini_pin,
            mini_landscape: guard.mini_landscape,
            mini_autohide: guard.mini_autohide,
            platform: std::env::consts::OS.to_string(),
        }
    }

    pub fn save_bounds(&self, app: &AppHandle) {
        let bounds = {
            let guard = self.inner.lock().unwrap();
            guard.normal_bounds.clone()
        };
        if let Some(path) = state_file_path(app) {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&bounds) {
                let _ = fs::write(path, json);
            }
        }
    }
}

fn state_file_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("window-state.json"))
}

fn sanitize_bounds(mut b: SavedBounds) -> SavedBounds {
    if !b.width.is_finite() || b.width < 640.0 || b.width > 3840.0 {
        b.width = DEFAULT_WIDTH;
    }
    if !b.height.is_finite() || b.height < 520.0 || b.height > 2160.0 {
        b.height = DEFAULT_HEIGHT;
    }
    b
}
