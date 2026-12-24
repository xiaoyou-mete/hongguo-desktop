use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

pub const DEFAULT_WIDTH: f64 = 1280.0;
pub const DEFAULT_HEIGHT: f64 = 820.0;
pub const MINI_WIDTH: f64 = 270.0;
pub const MINI_HEIGHT: f64 = 480.0;
pub const MINI_LAND_WIDTH: f64 = 480.0;
pub const MINI_LAND_HEIGHT: f64 = 270.0;
pub const MINI_MIN_WIDTH: f64 = 200.0;
pub const MINI_MIN_HEIGHT: f64 = 140.0;
pub const INVALID_COORD_SENTINEL: i32 = -30000;

fn default_width() -> f64 {
    DEFAULT_WIDTH
}

fn default_height() -> f64 {
    DEFAULT_HEIGHT
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedBounds {
    #[serde(default = "default_width")]
    pub width: f64,
    #[serde(default = "default_height")]
    pub height: f64,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedMiniBounds {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedMiniState {
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default = "default_true")]
    pub pin: bool,
    #[serde(default = "default_true")]
    pub autohide: bool,
    #[serde(default)]
    pub landscape: bool,
}

impl Default for SavedMiniState {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: None,
            height: None,
            pin: true,
            autohide: true,
            landscape: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PersistedWindowState {
    #[serde(flatten)]
    pub normal_bounds: SavedBounds,
    #[serde(default)]
    pub mini: SavedMiniState,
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
    pub series_cover: String,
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
    pub mini_bounds: SavedMiniBounds,
    pub mini_grace_until: Option<Instant>,
    pub mini_session: Option<MiniSession>,
    pub mini_session_seq: u64,
    pub last_mini_progress: Option<MiniProgressUpdate>,
    pub normal_bounds: SavedBounds,
}

impl InnerState {
    pub fn to_persisted(&self) -> PersistedWindowState {
        PersistedWindowState {
            normal_bounds: self.normal_bounds.clone(),
            mini: SavedMiniState {
                x: self.mini_bounds.x,
                y: self.mini_bounds.y,
                width: self.mini_bounds.width,
                height: self.mini_bounds.height,
                pin: self.mini_pin,
                autohide: self.mini_autohide,
                landscape: self.mini_landscape,
            },
        }
    }
}

pub struct AppState {
    pub inner: Mutex<InnerState>,
    pub is_quitting: AtomicBool,
    pub main_revealed: AtomicBool,
    pub splash_info: Mutex<SplashInfo>,
    save_seq: AtomicU64,
    save_lock: Mutex<()>,
}

impl AppState {
    pub fn load(app: &AppHandle) -> Self {
        let persisted = state_file_path(app)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| parse_persisted_state(&raw))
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
                mini_pin: persisted.mini.pin,
                mini_landscape: persisted.mini.landscape,
                mini_autohide: persisted.mini.autohide,
                mini_hidden_by_hover: false,
                mini_rect: None,
                mini_bounds: SavedMiniBounds {
                    x: persisted.mini.x,
                    y: persisted.mini.y,
                    width: persisted.mini.width,
                    height: persisted.mini.height,
                },
                mini_grace_until: None,
                mini_session: None,
                mini_session_seq: 0,
                last_mini_progress: None,
                normal_bounds: persisted.normal_bounds,
            }),
            is_quitting: AtomicBool::new(false),
            main_revealed: AtomicBool::new(false),
            splash_info: Mutex::new(splash_info),
            save_seq: AtomicU64::new(0),
            save_lock: Mutex::new(()),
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

    pub fn save_state(&self, app: &AppHandle) {
        self.save_seq.fetch_add(1, Ordering::SeqCst);
        let _io_guard = self.save_lock.lock().unwrap();
        let persisted = {
            let guard = self.inner.lock().unwrap();
            guard.to_persisted()
        };
        if let Some(path) = state_file_path(app) {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&persisted) {
                let tmp_path = path.with_extension("json.tmp");
                if fs::write(&tmp_path, &json).is_ok() {
                    if fs::rename(&tmp_path, &path).is_err() {
                        let _ = fs::write(&path, &json);
                        let _ = fs::remove_file(&tmp_path);
                    }
                } else {
                    let _ = fs::write(&path, &json);
                }
            }
        }
    }

    pub fn schedule_save_state(&self, app: &AppHandle) {
        let seq = self.save_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let state = app_handle.state::<AppState>();
            if state.save_seq.load(Ordering::SeqCst) == seq {
                state.save_state(&app_handle);
            }
        });
    }
}

fn state_file_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("window-state.json"))
}

pub fn parse_persisted_state(raw: &str) -> Option<PersistedWindowState> {
    serde_json::from_str::<PersistedWindowState>(raw)
        .ok()
        .map(|mut state| {
            state.normal_bounds = sanitize_bounds(state.normal_bounds);
            state.mini = sanitize_mini_state(state.mini);
            state
        })
}

fn sanitize_bounds(mut b: SavedBounds) -> SavedBounds {
    if !b.width.is_finite() || b.width < 640.0 || b.width > 3840.0 {
        b.width = DEFAULT_WIDTH;
    }
    if !b.height.is_finite() || b.height < 520.0 || b.height > 2160.0 {
        b.height = DEFAULT_HEIGHT;
    }
    if matches!((b.x, b.y), (Some(x), Some(y)) if x <= INVALID_COORD_SENTINEL || y <= INVALID_COORD_SENTINEL)
        || b.x.is_none()
        || b.y.is_none()
    {
        b.x = None;
        b.y = None;
    }
    b
}

fn sanitize_mini_state(mut m: SavedMiniState) -> SavedMiniState {
    if matches!((m.x, m.y), (Some(x), Some(y)) if x <= INVALID_COORD_SENTINEL || y <= INVALID_COORD_SENTINEL)
        || m.x.is_none()
        || m.y.is_none()
    {
        m.x = None;
        m.y = None;
    }
    let valid_size = match (m.width, m.height) {
        (Some(w), Some(h)) => {
            w.is_finite()
                && h.is_finite()
                && (MINI_MIN_WIDTH..=3840.0).contains(&w)
                && (MINI_MIN_HEIGHT..=2160.0).contains(&h)
        }
        _ => false,
    };
    if !valid_size {
        m.width = None;
        m.height = None;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_window_state_json_with_mini_defaults() {
        let legacy = r#"{"width": 1440.0, "height": 900.0, "x": 120, "y": 80}"#;
        let parsed = parse_persisted_state(legacy).expect("should parse legacy json");
        assert_eq!(parsed.normal_bounds.width, 1440.0);
        assert_eq!(parsed.normal_bounds.height, 900.0);
        assert_eq!(parsed.normal_bounds.x, Some(120));
        assert_eq!(parsed.normal_bounds.y, Some(80));
        assert_eq!(parsed.mini, SavedMiniState::default());
        assert!(parsed.mini.pin);
        assert!(parsed.mini.autohide);
        assert!(!parsed.mini.landscape);
        assert_eq!(parsed.mini.x, None);
        assert_eq!(parsed.mini.y, None);
    }

    #[test]
    fn round_trips_persisted_mini_position_and_prefs() {
        let state = PersistedWindowState {
            normal_bounds: SavedBounds {
                width: 1280.0,
                height: 820.0,
                x: Some(50),
                y: Some(60),
            },
            mini: SavedMiniState {
                x: Some(-1200),
                y: Some(340),
                width: Some(320.0),
                height: Some(568.0),
                pin: false,
                autohide: false,
                landscape: true,
            },
        };
        let json = serde_json::to_string(&state).unwrap();
        let decoded = parse_persisted_state(&json).unwrap();
        assert_eq!(decoded, state);
    }

    #[test]
    fn sanitizes_invalid_mini_coords_and_sizes() {
        let raw = r#"{
            "width": 1280.0,
            "height": 820.0,
            "x": 10,
            "y": 20,
            "mini": {
                "x": -32000,
                "y": -32000,
                "width": 50.0,
                "height": 480.0,
                "pin": false,
                "autohide": false,
                "landscape": false
            }
        }"#;
        let parsed = parse_persisted_state(raw).unwrap();
        assert_eq!(parsed.mini.x, None);
        assert_eq!(parsed.mini.y, None);
        assert_eq!(parsed.mini.width, None);
        assert_eq!(parsed.mini.height, None);
        assert!(!parsed.mini.pin);
        assert!(!parsed.mini.autohide);
    }
}
