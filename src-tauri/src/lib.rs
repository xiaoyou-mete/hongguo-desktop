mod hg;
mod state;
mod updater;

use hg::{
    account::{
        AccountReactionStatus, CloudProgress, CloudWatchHistorySnapshot, DeleteHistoryResult,
        ReactionActionResult,
    },
    api::SeriesEpisodes,
    danmaku::DanmakuResponse,
    BridgeStatus, HgEngine, ResolvedStream,
};
use state::{
    AppState, DesktopStateSnapshot, MiniProgressUpdate, MiniSession, SplashInfo,
    INVALID_COORD_SENTINEL, MINI_HEIGHT, MINI_LAND_HEIGHT, MINI_LAND_WIDTH, MINI_MIN_HEIGHT,
    MINI_MIN_WIDTH, MINI_WIDTH,
};
use updater::{InstallResult, UpdateConfigPatch, UpdateSnapshot, UpdaterState};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::Color;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, RunEvent, Theme, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use url::Url;

const HOME_URL: &str = "https://hongguoduanju.com/";
const SPLASH_WIDTH: f64 = 340.0;
const SPLASH_HEIGHT: f64 = 248.0;
const INJECT_SCRIPT: &str = include_str!("generated/inject.bundle.js");
#[cfg(target_os = "macos")]
const MACOS_SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15";

struct TrayHandles {
    pin_item: CheckMenuItem<tauri::Wry>,
    mini_item: CheckMenuItem<tauri::Wry>,
    mini_autohide_item: CheckMenuItem<tauri::Wry>,
}

fn is_allowed_in_app(url: &Url) -> bool {
    match url.scheme() {
        "about" | "blob" | "data" => return true,
        "http" | "https" => {}
        _ => return false,
    }

    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();

    const ALLOWED_SUFFIXES: &[&str] = &[
        "hongguoduanju.com",
        "douyin.com",
        "bytedance.com",
        "byteimg.com",
        "bytetos.com",
        "snssdk.com",
        "zjbyte.net",
        "zijieapi.com",
        "fanqienovel.com",
        "fqnovelstatic.com",
        "novelquickapp.com",
        "qznovelvod.com",
        "yhgfb-cn-static.com",
        "toutiao.com",
        "ixigua.com",
        "bdstatic.com",
        "captcha.bytedance.com",
    ];

    ALLOWED_SUFFIXES
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

fn sync_frontend_state(app: &AppHandle, snapshot: &DesktopStateSnapshot) {
    if let Some(tray) = app.try_state::<TrayHandles>() {
        let _ = tray.pin_item.set_checked(snapshot.always_on_top);
        let _ = tray.mini_item.set_checked(snapshot.mini_mode);
        let _ = tray.mini_autohide_item.set_checked(snapshot.mini_autohide);
    }
    if let Ok(payload) = serde_json::to_string(snapshot) {
        if let Some(win) = app.get_webview_window("main") {
            let js = format!("window.__HONGGUO_DESKTOP__?.syncState({payload});");
            let _ = win.eval(&js);
        }
        if let Some(mini) = app.get_webview_window("mini") {
            let js = format!("window.__HG_MINI__?.syncState({payload});");
            let _ = mini.eval(&js);
        }
    }
}

fn show_toast(app: &AppHandle, message: &str) {
    if let Ok(encoded) = serde_json::to_string(message) {
        if let Some(mini) = app.get_webview_window("mini") {
            if mini.is_visible().unwrap_or(false) {
                let _ = mini.eval(format!("window.__HG_MINI__?.showToast({encoded});"));
            }
        }
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.eval(format!("window.__HONGGUO_DESKTOP__?.showToast({encoded});"));
        }
    }
}

fn push_progress_to_main(app: &AppHandle, update: &MiniProgressUpdate) {
    let state = app.state::<AppState>();
    {
        let mut guard = state.inner.lock().unwrap();
        guard.last_mini_progress = Some(update.clone());
    }
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(payload) = serde_json::to_string(update) {
            let _ = win.eval(format!(
                "window.__HONGGUO_DESKTOP__?.syncLocalProgress({payload});"
            ));
        }
    }
}

fn update_splash_stage(app: &AppHandle, stage: &str) {
    let state = app.state::<AppState>();
    if state.main_revealed.load(Ordering::SeqCst) {
        return;
    }
    let formatted = state.update_splash_stage(stage);
    if let Some(splash) = app.get_webview_window("splash") {
        if let Ok(encoded) = serde_json::to_string(&formatted) {
            let _ = splash.eval(format!("window.__HG_SPLASH__?.setStage({encoded});"));
        }
    }
}

fn reveal_main_window_once(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.main_revealed.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
    if let Some(splash) = app.get_webview_window("splash") {
        let _ = splash.eval("window.__HG_SPLASH__?.finish();");
        let app_close = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(140)).await;
            if let Some(s) = app_close.get_webview_window("splash") {
                let _ = s.destroy();
            }
        });
    }
}

fn show_and_focus_main(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.main_revealed.load(Ordering::SeqCst) {
        reveal_main_window_once(app);
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub(crate) fn capture_normal_bounds(win: &WebviewWindow, state: &AppState) {
    let mut guard = state.inner.lock().unwrap();
    if !win.is_visible().unwrap_or(false)
        || win.is_minimized().unwrap_or(false)
        || win.is_fullscreen().unwrap_or(false)
    {
        return;
    }
    let scale = win.scale_factor().unwrap_or(1.0);
    if let Ok(size) = win.inner_size() {
        let logical_w = size.width as f64 / scale;
        let logical_h = size.height as f64 / scale;
        if logical_w >= 640.0 && logical_h >= 520.0 {
            guard.normal_bounds.width = logical_w;
            guard.normal_bounds.height = logical_h;
        }
    }
    if let Ok(pos) = win.outer_position() {
        if pos.x > INVALID_COORD_SENTINEL && pos.y > INVALID_COORD_SENTINEL {
            guard.normal_bounds.x = Some(pos.x);
            guard.normal_bounds.y = Some(pos.y);
        }
    }
}

pub(crate) fn capture_mini_bounds(win: &WebviewWindow, state: &AppState) -> bool {
    if !win.is_visible().unwrap_or(false)
        || win.is_minimized().unwrap_or(false)
        || win.is_fullscreen().unwrap_or(false)
    {
        return false;
    }

    let Ok(pos) = win.outer_position() else {
        return false;
    };
    let Ok(outer_size) = win.outer_size() else {
        return false;
    };
    if pos.x <= INVALID_COORD_SENTINEL
        || pos.y <= INVALID_COORD_SENTINEL
        || outer_size.width == 0
        || outer_size.height == 0
    {
        return false;
    }

    let scale = win.scale_factor().unwrap_or(1.0);
    let logical_size = win.inner_size().ok().and_then(|size| {
        let w = size.width as f64 / scale;
        let h = size.height as f64 / scale;
        if w.is_finite()
            && h.is_finite()
            && (MINI_MIN_WIDTH..=3840.0).contains(&w)
            && (MINI_MIN_HEIGHT..=2160.0).contains(&h)
        {
            Some((w, h))
        } else {
            None
        }
    });

    let mut guard = state.inner.lock().unwrap();
    guard.mini_rect = Some((pos.x, pos.y, outer_size.width as i32, outer_size.height as i32));
    let mut changed = guard.mini_bounds.x != Some(pos.x) || guard.mini_bounds.y != Some(pos.y);
    guard.mini_bounds.x = Some(pos.x);
    guard.mini_bounds.y = Some(pos.y);
    if let Some((w, h)) = logical_size {
        if guard.mini_bounds.width != Some(w) || guard.mini_bounds.height != Some(h) {
            changed = true;
            guard.mini_bounds.width = Some(w);
            guard.mini_bounds.height = Some(h);
        }
    }
    changed
}

pub(crate) fn save_all_window_state(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Some(win) = app.get_webview_window("main") {
        capture_normal_bounds(&win, &state);
    }
    if let Some(mini_win) = app.get_webview_window("mini") {
        capture_mini_bounds(&mini_win, &state);
    }
    state.save_state(app);
}

fn compute_clamped_mini_position(
    saved_x: i32,
    saved_y: i32,
    target_w: f64,
    target_h: f64,
    monitors: &[(i32, i32, u32, u32, f64)],
) -> Option<(i32, i32)> {
    let mut best: Option<(i64, i32, i32, u32, u32, f64)> = None;
    for &(mp_x, mp_y, mp_w, mp_h, scale) in monitors {
        let win_w = (target_w * scale).round() as i32;
        let win_h = (target_h * scale).round() as i32;
        let inter_w = (saved_x + win_w).min(mp_x + mp_w as i32) - saved_x.max(mp_x);
        let inter_h = (saved_y + win_h).min(mp_y + mp_h as i32) - saved_y.max(mp_y);
        if inter_w > 0 && inter_h > 0 {
            let area = (inter_w as i64) * (inter_h as i64);
            if best.map(|(best_area, ..)| area > best_area).unwrap_or(true) {
                best = Some((area, mp_x, mp_y, mp_w, mp_h, scale));
            }
        }
    }

    let (_, mp_x, mp_y, mp_w, mp_h, scale) = best?;
    let win_w = (target_w * scale).round() as i32;
    let win_h = (target_h * scale).round() as i32;
    let max_x = (mp_x + mp_w as i32 - win_w).max(mp_x);
    let max_y = (mp_y + mp_h as i32 - win_h).max(mp_y);
    Some((saved_x.clamp(mp_x, max_x), saved_y.clamp(mp_y, max_y)))
}

fn resolve_mini_initial_position(
    app: &AppHandle,
    mini_win: &WebviewWindow,
    target_w: f64,
    target_h: f64,
    saved_pos: Option<(i32, i32)>,
) -> Option<PhysicalPosition<i32>> {
    if let Some((sx, sy)) = saved_pos {
        if let Ok(monitors) = mini_win.available_monitors() {
            let rects: Vec<(i32, i32, u32, u32, f64)> = monitors
                .into_iter()
                .map(|m| {
                    let p = m.position();
                    let s = m.size();
                    (p.x, p.y, s.width, s.height, m.scale_factor())
                })
                .collect();
            if let Some((cx, cy)) =
                compute_clamped_mini_position(sx, sy, target_w, target_h, &rects)
            {
                return Some(PhysicalPosition::new(cx, cy));
            }
        }
    }

    // Fallback: position neatly near the top-right corner of the main window's monitor
    let monitor_opt = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| mini_win.primary_monitor().ok().flatten());
    monitor_opt.map(|monitor| {
        let scale = monitor.scale_factor();
        let mp = monitor.position();
        let ms = monitor.size();
        let win_w = (target_w * scale) as i32;
        let margin = (24.0 * scale) as i32;
        let top_margin = (56.0 * scale) as i32;
        let x = mp.x + ms.width as i32 - win_w - margin;
        let y = mp.y + top_margin;
        PhysicalPosition::new(x, y)
    })
}

fn apply_toggle_always_on_top(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    let state = app.state::<AppState>();

    let next_pin = {
        let mut guard = state.inner.lock().unwrap();
        guard.always_on_top = !guard.always_on_top;
        guard.always_on_top
    };

    win.set_always_on_top(next_pin).map_err(|e| e.to_string())?;
    let snap = state.snapshot();
    sync_frontend_state(app, &snap);
    show_toast(
        app,
        if next_pin {
            "📌 已开启窗口置顶"
        } else {
            "已取消窗口置顶"
        },
    );
    Ok(snap)
}

fn apply_open_mini_player(
    app: &AppHandle,
    mut session: MiniSession,
) -> Result<DesktopStateSnapshot, String> {
    let state = app.state::<AppState>();

    let (pin, landscape, saved_mini_bounds) = {
        let mut guard = state.inner.lock().unwrap();
        guard.mini_session_seq += 1;
        session.session_id = guard.mini_session_seq;
        guard.mini_session = Some(session.clone());
        if let Some(ep) = session.episodes.get(session.current_index) {
            guard.last_mini_progress = Some(MiniProgressUpdate {
                series_id: session.series_id.clone(),
                vid: ep.vid.clone(),
                vid_index: ep.vid_index,
                current_time: session.current_time,
                preferred_quality: Some(session.preferred_quality.clone()),
                playback_rate: Some(session.playback_rate),
                auto_next: Some(session.auto_next),
                muted: Some(session.muted),
                volume: Some(session.volume),
            });
        } else {
            guard.last_mini_progress = None;
        }
        guard.mini_hidden_by_hover = false;
        guard.mini_grace_until = Some(Instant::now() + Duration::from_millis(1800));
        (
            guard.mini_pin,
            guard.mini_landscape,
            guard.mini_bounds.clone(),
        )
    };

    // Pause underlying main player so audio never doubles
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.eval("window.__HONGGUO_DESKTOP__?.pauseForMini();");
    }

    if let Some(mini_win) = app.get_webview_window("mini") {
        let _ = mini_win.set_always_on_top(pin);
        let _ = mini_win.show();
        let _ = mini_win.unminimize();
        let _ = mini_win.set_focus();
        if let Ok(payload) = serde_json::to_string(&session) {
            let _ = mini_win.eval(format!("window.__HG_MINI__?.loadSession({payload});"));
        }
        capture_mini_bounds(&mini_win, &state);
        {
            let mut guard = state.inner.lock().unwrap();
            guard.mini_mode = true;
        }
    } else {
        let (target_w, target_h) = match (saved_mini_bounds.width, saved_mini_bounds.height) {
            (Some(w), Some(h)) => (w, h),
            _ if landscape => (MINI_LAND_WIDTH, MINI_LAND_HEIGHT),
            _ => (MINI_WIDTH, MINI_HEIGHT),
        };

        let mini_win = WebviewWindowBuilder::new(
            app,
            "mini",
            WebviewUrl::App("mini.html".into()),
        )
        .title("红果短剧 · 小窗播放")
        .inner_size(target_w, target_h)
        .min_inner_size(MINI_MIN_WIDTH, MINI_MIN_HEIGHT)
        .visible(false)
        .decorations(false)
        .transparent(true)
        .resizable(true)
        .always_on_top(pin)
        .shadow(true)
        .theme(Some(Theme::Dark))
        .additional_browser_args("--enable-features=PlatformHEVCDecoderSupport")
        .build()
        .map_err(|e| format!("创建小窗失败: {e}"))?;

        if let Some(pos) = resolve_mini_initial_position(
            app,
            &mini_win,
            target_w,
            target_h,
            saved_mini_bounds.x.zip(saved_mini_bounds.y),
        ) {
            let _ = mini_win.set_position(pos);
            let _ = mini_win.set_size(LogicalSize::new(target_w, target_h));
            let _ = mini_win.set_position(pos);
        }

        let _ = mini_win.set_always_on_top(pin);
        let _ = mini_win.show();
        let _ = mini_win.set_focus();

        capture_mini_bounds(&mini_win, &state);
        {
            let mut guard = state.inner.lock().unwrap();
            guard.mini_mode = true;
        }

        let app_ev = app.clone();
        mini_win.on_window_event(move |event| match event {
            WindowEvent::CloseRequested { .. } => {
                let st = app_ev.state::<AppState>();
                if let Some(mw) = app_ev.get_webview_window("mini") {
                    capture_mini_bounds(&mw, &st);
                }
                let (was_mini, last_prog) = {
                    let mut guard = st.inner.lock().unwrap();
                    let was = guard.mini_mode;
                    let prog = guard.last_mini_progress.take();
                    guard.mini_mode = false;
                    guard.mini_hidden_by_hover = false;
                    guard.mini_rect = None;
                    guard.mini_grace_until = None;
                    (was, prog)
                };
                st.save_state(&app_ev);
                let snap = st.snapshot();
                sync_frontend_state(&app_ev, &snap);
                if was_mini {
                    if let (Some(u), Some(main_win)) = (last_prog, app_ev.get_webview_window("main")) {
                        if let Ok(payload) = serde_json::to_string(&u) {
                            let _ = main_win.eval(format!(
                                "window.__HONGGUO_DESKTOP__?.resumeFromMini({payload}, false);"
                            ));
                        }
                    }
                }
            }
            WindowEvent::Destroyed => {
                let st = app_ev.state::<AppState>();
                let (was_mini, last_prog) = {
                    let mut guard = st.inner.lock().unwrap();
                    let was = guard.mini_mode;
                    let prog = guard.last_mini_progress.take();
                    guard.mini_mode = false;
                    guard.mini_hidden_by_hover = false;
                    guard.mini_rect = None;
                    guard.mini_grace_until = None;
                    (was, prog)
                };
                if was_mini {
                    st.save_state(&app_ev);
                }
                let snap = st.snapshot();
                sync_frontend_state(&app_ev, &snap);
                if was_mini {
                    if let (Some(u), Some(main_win)) = (last_prog, app_ev.get_webview_window("main")) {
                        if let Ok(payload) = serde_json::to_string(&u) {
                            let _ = main_win.eval(format!(
                                "window.__HONGGUO_DESKTOP__?.resumeFromMini({payload}, false);"
                            ));
                        }
                    }
                }
            }
            WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                let st = app_ev.state::<AppState>();
                if let Some(mw) = app_ev.get_webview_window("mini") {
                    if capture_mini_bounds(&mw, &st) {
                        st.schedule_save_state(&app_ev);
                    }
                }
            }
            _ => {}
        });
    }

    let snap = state.snapshot();
    sync_frontend_state(app, &snap);
    Ok(snap)
}

fn apply_close_mini_player(
    app: &AppHandle,
    update: Option<MiniProgressUpdate>,
    focus_main: bool,
) -> Result<DesktopStateSnapshot, String> {
    if let Some(ref u) = update {
        push_progress_to_main(app, u);
    }
    let state = app.state::<AppState>();
    if let Some(mini_win) = app.get_webview_window("mini") {
        capture_mini_bounds(&mini_win, &state);
    }
    let effective_update = {
        let mut guard = state.inner.lock().unwrap();
        let stored = guard.last_mini_progress.take();
        guard.mini_mode = false;
        guard.mini_hidden_by_hover = false;
        guard.mini_rect = None;
        guard.mini_grace_until = None;
        update.or(stored)
    };
    state.save_state(app);
    if let Some(mini_win) = app.get_webview_window("mini") {
        let _ = mini_win.destroy();
    }
    let snap = state.snapshot();
    sync_frontend_state(app, &snap);
    if focus_main {
        show_and_focus_main(app);
    }
    if let (Some(u), Some(main_win)) = (effective_update, app.get_webview_window("main")) {
        if let Ok(payload) = serde_json::to_string(&u) {
            let flag = if focus_main { "true" } else { "false" };
            let _ = main_win.eval(format!(
                "window.__HONGGUO_DESKTOP__?.resumeFromMini({payload}, {flag});"
            ));
        }
    }
    Ok(snap)
}

fn apply_restore_from_mini(
    app: &AppHandle,
    update: Option<MiniProgressUpdate>,
) -> Result<DesktopStateSnapshot, String> {
    apply_close_mini_player(app, update, true)
}

fn apply_toggle_mini_mode(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
    let state = app.state::<AppState>();
    if app.get_webview_window("mini").is_some() {
        let _ = apply_close_mini_player(app, None, false);
        return Ok(state.snapshot());
    }
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.eval("window.__HONGGUO_DESKTOP__?.requestOpenMini();");
    }
    Ok(state.snapshot())
}

fn apply_toggle_mini_pin(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
    let state = app.state::<AppState>();
    let next_pin = {
        let mut guard = state.inner.lock().unwrap();
        guard.mini_pin = !guard.mini_pin;
        guard.mini_pin
    };
    if let Some(mini_win) = app.get_webview_window("mini") {
        let _ = mini_win.set_always_on_top(next_pin);
    }
    state.save_state(app);
    let snap = state.snapshot();
    sync_frontend_state(app, &snap);
    Ok(snap)
}

const MINI_CHROME_BORDER: f64 = 0.0;

fn compute_fitted_mini_size(
    landscape: bool,
    aspect_ratio: Option<f64>,
    cur_size: Option<(f64, f64)>,
    was_landscape: bool,
    max_logical: Option<(f64, f64)>,
) -> (f64, f64) {
    let valid_ratio = aspect_ratio.filter(|r| {
        r.is_finite()
            && (0.33..=3.0).contains(r)
            && ((landscape && *r > 1.0) || (!landscape && *r <= 1.0))
    });

    let Some(ratio) = valid_ratio else {
        return if landscape {
            (MINI_LAND_WIDTH, MINI_LAND_HEIGHT)
        } else {
            (MINI_WIDTH, MINI_HEIGHT)
        };
    };

    let (mut content_w, mut content_h) = if !landscape {
        let ref_h = match cur_size {
            Some((cw, ch)) if was_landscape => cw.max(ch),
            Some((_, ch)) => ch,
            None => MINI_HEIGHT,
        }
        .clamp(MINI_MIN_HEIGHT, 2160.0);
        let mut ch = (ref_h - MINI_CHROME_BORDER).max(MINI_MIN_HEIGHT - MINI_CHROME_BORDER);
        let mut cw = (ch * ratio).round();
        if cw + MINI_CHROME_BORDER < MINI_MIN_WIDTH {
            cw = MINI_MIN_WIDTH - MINI_CHROME_BORDER;
            ch = (cw / ratio).round();
        }
        (cw, ch)
    } else {
        let ref_w = match cur_size {
            Some((cw, ch)) if !was_landscape => cw.max(ch),
            Some((cw, _)) => cw,
            None => MINI_LAND_WIDTH,
        }
        .clamp(MINI_MIN_WIDTH, 3840.0);
        let mut cw = (ref_w - MINI_CHROME_BORDER).max(MINI_MIN_WIDTH - MINI_CHROME_BORDER);
        let mut ch = (cw / ratio).round();
        if ch + MINI_CHROME_BORDER < MINI_MIN_HEIGHT {
            ch = MINI_MIN_HEIGHT - MINI_CHROME_BORDER;
            cw = (ch * ratio).round();
        }
        (cw, ch)
    };

    if let Some((max_w, max_h)) = max_logical {
        let avail_w = (max_w - MINI_CHROME_BORDER).max(MINI_MIN_WIDTH - MINI_CHROME_BORDER);
        let avail_h = (max_h - MINI_CHROME_BORDER).max(MINI_MIN_HEIGHT - MINI_CHROME_BORDER);
        if content_w > avail_w || content_h > avail_h {
            let scale = (avail_w / content_w).min(avail_h / content_h);
            content_w = (content_w * scale).round();
            content_h = (content_h * scale).round();
        }
    }

    (
        (content_w + MINI_CHROME_BORDER).max(MINI_MIN_WIDTH),
        (content_h + MINI_CHROME_BORDER).max(MINI_MIN_HEIGHT),
    )
}

fn compute_anchored_mini_position(
    old_x: i32,
    old_y: i32,
    old_w: i32,
    old_h: i32,
    new_w: i32,
    new_h: i32,
    monitor: Option<(i32, i32, u32, u32)>,
) -> (i32, i32) {
    let Some((mp_x, mp_y, mp_w, mp_h)) = monitor else {
        return (old_x + old_w - new_w, old_y);
    };
    let win_cx = old_x + old_w / 2;
    let win_cy = old_y + old_h / 2;
    let mon_cx = mp_x + (mp_w as i32) / 2;
    let mon_cy = mp_y + (mp_h as i32) / 2;

    let x = if win_cx >= mon_cx {
        old_x + old_w - new_w
    } else {
        old_x
    };
    let y = if win_cy >= mon_cy {
        old_y + old_h - new_h
    } else {
        old_y
    };

    let max_x = (mp_x + mp_w as i32 - new_w).max(mp_x);
    let max_y = (mp_y + mp_h as i32 - new_h).max(mp_y);
    (x.clamp(mp_x, max_x), y.clamp(mp_y, max_y))
}

fn apply_set_mini_orientation(
    app: &AppHandle,
    landscape: bool,
    aspect_ratio: Option<f64>,
) -> Result<DesktopStateSnapshot, String> {
    let state = app.state::<AppState>();

    let was_landscape = {
        let mut guard = state.inner.lock().unwrap();
        let prev = guard.mini_landscape;
        guard.mini_landscape = landscape;
        prev
    };

    if let Some(win) = app.get_webview_window("mini") {
        let scale = win.scale_factor().unwrap_or(1.0);
        let old_outer = (win.outer_position().ok(), win.outer_size().ok());
        let cur_logical = win
            .inner_size()
            .ok()
            .map(|s| (s.width as f64 / scale, s.height as f64 / scale));
        let monitor_info = win.current_monitor().ok().flatten().map(|m| {
            let mp = m.position();
            let ms = m.size();
            let m_scale = m.scale_factor();
            (
                (mp.x, mp.y, ms.width, ms.height),
                (ms.width as f64 / m_scale * 0.9, ms.height as f64 / m_scale * 0.9),
            )
        });
        let (monitor_rect, max_logical) = match monitor_info {
            Some((r, m)) => (Some(r), Some(m)),
            None => (None, None),
        };

        let (target_w, target_h) = compute_fitted_mini_size(
            landscape,
            aspect_ratio,
            cur_logical,
            was_landscape,
            max_logical,
        );

        let already_matches = cur_logical
            .map(|(cw, ch)| (cw - target_w).abs() <= 0.5 && (ch - target_h).abs() <= 0.5)
            .unwrap_or(false);

        if !already_matches {
            win.set_size(LogicalSize::new(target_w, target_h))
                .map_err(|e| e.to_string())?;

            if let (Some(pos), Some(size)) = old_outer {
                let new_w = (target_w * scale).round() as i32;
                let new_h = (target_h * scale).round() as i32;
                let (x, y) = compute_anchored_mini_position(
                    pos.x,
                    pos.y,
                    size.width as i32,
                    size.height as i32,
                    new_w,
                    new_h,
                    monitor_rect,
                );
                let _ = win.set_position(PhysicalPosition::new(x, y));
            }
        }

        let _ = win.show();
        capture_mini_bounds(&win, &state);
        if !already_matches || was_landscape != landscape {
            let mut guard = state.inner.lock().unwrap();
            guard.mini_hidden_by_hover = false;
            guard.mini_grace_until = Some(Instant::now() + Duration::from_millis(1200));
        }
    }

    state.save_state(app);
    let snap = state.snapshot();
    sync_frontend_state(app, &snap);
    Ok(snap)
}

fn apply_toggle_mini_autohide(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
    let state = app.state::<AppState>();

    let (enabled, was_hidden) = {
        let mut guard = state.inner.lock().unwrap();
        guard.mini_autohide = !guard.mini_autohide;
        let was_hidden = guard.mini_hidden_by_hover;
        if guard.mini_autohide {
            guard.mini_grace_until = Some(Instant::now() + Duration::from_millis(1400));
        } else {
            guard.mini_hidden_by_hover = false;
            guard.mini_grace_until = None;
        }
        (guard.mini_autohide, was_hidden)
    };

    if !enabled && was_hidden {
        if let Some(mini_win) = app.get_webview_window("mini") {
            let _ = mini_win.show();
            let _ = mini_win.eval("window.__HG_MINI__?.onHoverShow();");
        }
    }

    state.save_state(app);
    let snap = state.snapshot();
    sync_frontend_state(app, &snap);
    show_toast(
        app,
        if enabled {
            "👁️ 已开启小窗移开自动隐藏（悬停恢复）"
        } else {
            "已关闭小窗自动隐藏"
        },
    );
    Ok(snap)
}

fn apply_mini_hover_leave(app: &AppHandle) {
    let Some(win) = app.get_webview_window("mini") else {
        return;
    };
    let state = app.state::<AppState>();
    capture_mini_bounds(&win, &state);
    let should_hide = {
        let mut guard = state.inner.lock().unwrap();
        if !guard.mini_mode || !guard.mini_autohide || guard.mini_hidden_by_hover {
            false
        } else {
            guard.mini_grace_until = None;
            guard.mini_hidden_by_hover = true;
            true
        }
    };
    if should_hide {
        let _ = win.hide();
    }
}

fn start_mini_autohide_watcher(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(30));
            let Some(win) = handle.get_webview_window("mini") else {
                continue;
            };
            let state = handle.state::<AppState>();

            let (mini_mode, autohide, hidden_by_hover, saved_rect, grace_until) = {
                let guard = state.inner.lock().unwrap();
                (
                    guard.mini_mode,
                    guard.mini_autohide,
                    guard.mini_hidden_by_hover,
                    guard.mini_rect,
                    guard.mini_grace_until,
                )
            };

            if !mini_mode || !autohide {
                if hidden_by_hover {
                    {
                        let mut guard = state.inner.lock().unwrap();
                        guard.mini_hidden_by_hover = false;
                    }
                    let _ = win.show();
                    let _ = win.eval("window.__HG_MINI__?.onHoverShow();");
                }
                continue;
            }

            let visible = win.is_visible().unwrap_or(false);
            if !visible && !hidden_by_hover {
                continue;
            }

            let scale = win.scale_factor().unwrap_or(1.0);
            let rect = if visible {
                if capture_mini_bounds(&win, &state) {
                    state.schedule_save_state(&handle);
                }
                state.inner.lock().unwrap().mini_rect.or(saved_rect)
            } else {
                saved_rect
            };

            let (Some((rx, ry, rw, rh)), Ok(cursor)) = (rect, win.cursor_position()) else {
                continue;
            };

            let pad = (2.0 * scale) as i32;
            let cx = cursor.x as i32;
            let cy = cursor.y as i32;
            let inside = cx >= rx - pad
                && cx <= rx + rw + pad
                && cy >= ry - pad
                && cy <= ry + rh + pad;

            if inside {
                if grace_until.is_some() {
                    let mut guard = state.inner.lock().unwrap();
                    guard.mini_grace_until = None;
                }
                if hidden_by_hover {
                    {
                        let mut guard = state.inner.lock().unwrap();
                        guard.mini_hidden_by_hover = false;
                    }
                    let _ = win.show();
                    let _ = win.eval("window.__HG_MINI__?.onHoverShow();");
                }
            } else if visible {
                if let Some(until) = grace_until {
                    if Instant::now() < until {
                        continue;
                    }
                }
                {
                    let mut guard = state.inner.lock().unwrap();
                    if guard.mini_mode && guard.mini_autohide && !guard.mini_hidden_by_hover {
                        guard.mini_hidden_by_hover = true;
                    } else {
                        continue;
                    }
                }
                let _ = win.eval("window.__HG_MINI__?.onHoverHide();");
                let _ = win.hide();
            }
        }
    });
}

fn apply_boss_toggle(app: &AppHandle) {
    let state = app.state::<AppState>();
    let splash_vis = app
        .get_webview_window("splash")
        .map(|w| w.is_visible().unwrap_or(false))
        .unwrap_or(false);
    let main_vis = app
        .get_webview_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false);
    let mini_vis = app
        .get_webview_window("mini")
        .map(|w| w.is_visible().unwrap_or(false))
        .unwrap_or(false);

    if splash_vis || main_vis || mini_vis {
        {
            let mut guard = state.inner.lock().unwrap();
            guard.mini_hidden_by_hover = false;
        }
        if let Some(splash) = app.get_webview_window("splash") {
            let _ = splash.hide();
        }
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.eval("window.__HONGGUO_DESKTOP__?.bossPause();");
            let _ = win.hide();
        }
        if let Some(mini) = app.get_webview_window("mini") {
            capture_mini_bounds(&mini, &state);
            let _ = mini.eval("window.__HG_MINI__?.bossPause();");
            let _ = mini.hide();
        }
    } else {
        {
            let mut guard = state.inner.lock().unwrap();
            guard.mini_hidden_by_hover = false;
        }
        if let Some(mini) = app.get_webview_window("mini") {
            let _ = mini.show();
        }
        show_and_focus_main(app);
    }
}

fn apply_go_home(app: &AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    let url: Url = HOME_URL.parse().map_err(|e: url::ParseError| e.to_string())?;
    win.navigate(url).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_desktop_state(state: tauri::State<'_, AppState>) -> DesktopStateSnapshot {
    state.snapshot()
}

#[tauri::command]
fn toggle_always_on_top(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_always_on_top(&app)
}

#[tauri::command]
async fn toggle_mini_mode(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_mini_mode(&app)
}

#[tauri::command]
async fn open_mini_player(app: AppHandle, session: MiniSession) -> Result<DesktopStateSnapshot, String> {
    apply_open_mini_player(&app, session)
}

#[tauri::command]
async fn close_mini_player(
    app: AppHandle,
    update: Option<MiniProgressUpdate>,
) -> Result<DesktopStateSnapshot, String> {
    apply_close_mini_player(&app, update, false)
}

#[tauri::command]
async fn restore_from_mini(
    app: AppHandle,
    update: Option<MiniProgressUpdate>,
) -> Result<DesktopStateSnapshot, String> {
    apply_restore_from_mini(&app, update)
}

#[tauri::command]
fn get_mini_session(state: tauri::State<'_, AppState>) -> Option<MiniSession> {
    state.inner.lock().unwrap().mini_session.clone()
}

#[tauri::command]
async fn toggle_mini_pin(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_mini_pin(&app)
}

#[tauri::command]
fn sync_mini_progress(app: AppHandle, update: MiniProgressUpdate) {
    push_progress_to_main(&app, &update);
}

#[tauri::command]
async fn set_mini_orientation(
    app: AppHandle,
    landscape: bool,
    aspect_ratio: Option<f64>,
) -> Result<DesktopStateSnapshot, String> {
    apply_set_mini_orientation(&app, landscape, aspect_ratio)
}

#[tauri::command]
async fn toggle_mini_autohide(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_mini_autohide(&app)
}

#[tauri::command]
fn mini_hover_leave(app: AppHandle) {
    apply_mini_hover_leave(&app);
}

#[tauri::command]
fn boss_hide(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.eval("window.__HONGGUO_DESKTOP__?.bossPause();");
        win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn navigate_home(app: AppHandle) -> Result<(), String> {
    apply_go_home(&app)
}

#[tauri::command]
fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let parsed: Url = url.parse().map_err(|e: url::ParseError| e.to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("仅支持打开 http/https 链接".into());
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_bridge_status(engine: tauri::State<'_, Arc<HgEngine>>) -> BridgeStatus {
    engine.status()
}

#[tauri::command]
async fn fetch_full_episodes(
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
) -> Result<SeriesEpisodes, String> {
    engine.fetch_episodes(&series_id).await
}

#[tauri::command]
fn prefetch_series(engine: tauri::State<'_, Arc<HgEngine>>, series_id: String) {
    engine.prefetch_series_bg(series_id);
}

fn extract_webview_session_cookie(window: &WebviewWindow) -> Option<String> {
    let url = Url::parse("https://hongguoduanju.com/").ok()?;
    let cookies = match window.cookies_for_url(url) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[CloudSync] cookies_for_url failed: {e}");
            return None;
        }
    };
    let mut pairs = Vec::with_capacity(cookies.len());
    let mut has_session = false;
    for c in cookies {
        let name = c.name();
        if matches!(name, "sessionid" | "sessionid_ss" | "sid_tt") && !c.value().is_empty() {
            has_session = true;
        }
        pairs.push(format!("{name}={}", c.value()));
    }
    if has_session {
        Some(pairs.join("; "))
    } else {
        eprintln!("[CloudSync] no sessionid cookie found (total cookies={})", pairs.len());
        None
    }
}

#[tauri::command]
async fn get_cloud_progress(
    window: WebviewWindow,
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
) -> Result<Option<CloudProgress>, String> {
    let Some(cookie) = extract_webview_session_cookie(&window) else {
        return Ok(None);
    };
    engine.get_cloud_progress(&cookie, &series_id).await
}

#[tauri::command]
async fn get_cloud_watch_history(
    window: WebviewWindow,
    engine: tauri::State<'_, Arc<HgEngine>>,
) -> Result<CloudWatchHistorySnapshot, String> {
    let Some(cookie) = extract_webview_session_cookie(&window) else {
        return Ok(CloudWatchHistorySnapshot {
            signed_in: false,
            items: Vec::new(),
            warning: None,
        });
    };
    engine.get_cloud_watch_history(&cookie).await
}

#[tauri::command]
async fn delete_cloud_watch_history(
    window: WebviewWindow,
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_ids: Vec<String>,
) -> Result<DeleteHistoryResult, String> {
    let Some(cookie) = extract_webview_session_cookie(&window) else {
        return Ok(DeleteHistoryResult {
            ok: false,
            signed_in: false,
            confirmed: false,
            deleted_ids: Vec::new(),
            remaining_ids: series_ids,
            items: Vec::new(),
            error: Some("请先登录红果账号后再删除云端播放记录".to_string()),
        });
    };
    Ok(engine.delete_cloud_watch_history(&cookie, &series_ids).await)
}

#[tauri::command]
async fn sync_cloud_progress(
    window: WebviewWindow,
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    vid: String,
    vid_index: u32,
    current_sec: f64,
    duration_sec: f64,
    episode_count: u32,
) -> Result<bool, String> {
    let Some(cookie) = extract_webview_session_cookie(&window) else {
        return Ok(false);
    };
    if let Err(err) = engine
        .sync_cloud_progress(
            &cookie,
            &series_id,
            &vid,
            vid_index,
            current_sec,
            duration_sec,
            episode_count,
        )
        .await
    {
        eprintln!("[CloudSync] upload failed: {err}");
        return Err(err);
    }
    Ok(true)
}

#[tauri::command]
async fn get_series_reaction_status(
    window: WebviewWindow,
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
) -> Result<AccountReactionStatus, String> {
    let Some(cookie) = extract_webview_session_cookie(&window) else {
        return Ok(AccountReactionStatus {
            signed_in: false,
            series_id,
            liked: false,
            favorited: false,
            on_shelf: false,
            folder_ids: Vec::new(),
            like_known: false,
            favorite_known: false,
            warning: None,
        });
    };
    engine.get_reaction_status(&cookie, &series_id).await
}

#[tauri::command]
async fn set_series_like(
    window: WebviewWindow,
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    video_id: Option<String>,
    liked: bool,
) -> Result<ReactionActionResult, String> {
    let Some(cookie) = extract_webview_session_cookie(&window) else {
        return Ok(ReactionActionResult {
            ok: false,
            signed_in: false,
            active: !liked,
            confirmed: false,
            error: Some("请先登录红果账号后再点赞".to_string()),
        });
    };
    match engine
        .set_like(&cookie, &series_id, video_id.as_deref(), liked)
        .await
    {
        Ok(()) => Ok(ReactionActionResult {
            ok: true,
            signed_in: true,
            active: liked,
            confirmed: true,
            error: None,
        }),
        Err(err) => Ok(ReactionActionResult {
            ok: false,
            signed_in: true,
            active: !liked,
            confirmed: false,
            error: Some(err),
        }),
    }
}

#[tauri::command]
async fn set_account_favorite(
    window: WebviewWindow,
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    favorite: bool,
) -> Result<ReactionActionResult, String> {
    let Some(cookie) = extract_webview_session_cookie(&window) else {
        return Ok(ReactionActionResult {
            ok: false,
            signed_in: false,
            active: !favorite,
            confirmed: false,
            error: Some("请先登录红果账号后再收藏".to_string()),
        });
    };
    Ok(engine.set_favorite(&cookie, &series_id, favorite).await)
}

#[tauri::command]
async fn fetch_episode_danmaku(
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    vid: String,
    fresh: Option<bool>,
) -> Result<DanmakuResponse, String> {
    Ok(engine
        .fetch_danmaku(&series_id, &vid, fresh.unwrap_or(false))
        .await)
}

#[tauri::command]
async fn resolve_episode_stream(
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    vid: String,
    quality: Option<String>,
    next_vid: Option<String>,
    next_vid_2: Option<String>,
) -> Result<ResolvedStream, String> {
    engine
        .resolve_stream(
            &series_id,
            &vid,
            quality.as_deref(),
            next_vid.as_deref(),
            next_vid_2.as_deref(),
        )
        .await
}

#[tauri::command]
async fn prepare_episode_stream(
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    vid: String,
    quality: Option<String>,
) -> Result<ResolvedStream, String> {
    engine
        .prepare_episode_stream(&series_id, &vid, quality.as_deref())
        .await
}

#[tauri::command]
fn prefetch_episodes(
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    current_vid: Option<String>,
    quality: Option<String>,
    next_vids: Vec<String>,
) {
    engine.prefetch_episodes_bg(series_id, current_vid, quality, next_vids);
}

#[tauri::command]
fn get_update_state(updater: tauri::State<'_, Arc<UpdaterState>>) -> UpdateSnapshot {
    updater.snapshot()
}

#[tauri::command]
async fn check_for_updates(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
    manual: Option<bool>,
) -> Result<UpdateSnapshot, String> {
    updater::check_for_updates(&app, &updater, manual.unwrap_or(true)).await
}

#[tauri::command]
fn download_update(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
) -> Result<UpdateSnapshot, String> {
    updater::start_download_update(app, updater.inner().clone())
}

#[tauri::command]
fn cancel_update_download(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
) -> UpdateSnapshot {
    updater.cancel_download(&app)
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
) -> Result<InstallResult, String> {
    updater::install_downloaded_update(&app, &updater).await
}

#[tauri::command]
fn save_update_config(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
    patch: UpdateConfigPatch,
) -> Result<UpdateSnapshot, String> {
    let snap = updater.save_config(patch)?;
    updater::push_update_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
fn get_splash_info(state: tauri::State<'_, AppState>) -> SplashInfo {
    state.splash_info()
}

#[tauri::command]
fn main_window_ready(app: AppHandle) {
    reveal_main_window_once(&app);
}

#[tauri::command]
fn reveal_main_window(app: AppHandle) {
    reveal_main_window_once(&app);
}

fn setup_tray(app: &AppHandle) -> tauri::Result<TrayHandles> {
    let initial_mini_autohide = app.state::<AppState>().inner.lock().unwrap().mini_autohide;
    let show_item = MenuItem::with_id(app, "tray_show", "显示 / 隐藏窗口", true, None::<&str>)?;
    let pin_item = CheckMenuItem::with_id(app, "tray_pin", "窗口置顶", true, false, None::<&str>)?;
    let mini_item =
        CheckMenuItem::with_id(app, "tray_mini", "独立小窗播放", true, false, None::<&str>)?;
    let mini_autohide_item = CheckMenuItem::with_id(
        app,
        "tray_mini_autohide",
        "小窗移开自动隐藏",
        true,
        initial_mini_autohide,
        None::<&str>,
    )?;
    let mute_item = MenuItem::with_id(app, "tray_pause", "暂停并静音", true, None::<&str>)?;
    let home_item = MenuItem::with_id(app, "tray_home", "返回首页", true, None::<&str>)?;
    let reload_item = MenuItem::with_id(app, "tray_reload", "刷新页面", true, None::<&str>)?;
    let update_item = MenuItem::with_id(app, "tray_update", "检查更新...", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "tray_quit", "退出红果短剧", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &sep1,
            &pin_item,
            &mini_item,
            &mini_autohide_item,
            &mute_item,
            &home_item,
            &reload_item,
            &update_item,
            &sep2,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("红果短剧桌面端")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray_show" => apply_boss_toggle(app),
            "tray_pin" => {
                let _ = apply_toggle_always_on_top(app);
            }
            "tray_mini" => {
                let _ = apply_toggle_mini_mode(app);
            }
            "tray_mini_autohide" => {
                let _ = apply_toggle_mini_autohide(app);
            }
            "tray_pause" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.eval("window.__HONGGUO_DESKTOP__?.bossPause();");
                }
            }
            "tray_home" => {
                show_and_focus_main(app);
                let _ = apply_go_home(app);
            }
            "tray_reload" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.eval("window.location.reload();");
                }
            }
            "tray_update" => {
                show_and_focus_main(app);
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.eval("window.__HONGGUO_DESKTOP__?.openUpdateModal(true);");
                }
            }
            "tray_quit" => {
                save_all_window_state(app);
                let state = app.state::<AppState>();
                state.is_quitting.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let state = app.state::<AppState>();
                if !state.main_revealed.load(Ordering::SeqCst) {
                    if let Some(splash) = app.get_webview_window("splash") {
                        let _ = splash.show();
                        let _ = splash.set_focus();
                        return;
                    }
                }
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(false) && !win.is_minimized().unwrap_or(false) {
                        let _ = win.set_focus();
                    } else {
                        show_and_focus_main(app);
                    }
                }
            }
        });

    #[cfg(target_os = "macos")]
    {
        if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-macos.png"))
        {
            builder = builder.icon_templated(icon);
        } else if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
    }

    builder.build(app)?;

    Ok(TrayHandles {
        pin_item,
        mini_item,
        mini_autohide_item,
    })
}

#[cfg(target_os = "macos")]
fn setup_macos_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::Submenu;
    let about = PredefinedMenuItem::about(app, Some("关于红果短剧桌面端"), None)?;
    let check_update = MenuItem::with_id(app, "menu_update", "检查更新...", true, None::<&str>)?;
    let hide = PredefinedMenuItem::hide(app, Some("隐藏红果短剧"))?;
    let hide_others = PredefinedMenuItem::hide_others(app, Some("隐藏其他"))?;
    let show_all = PredefinedMenuItem::show_all(app, Some("全部显示"))?;
    let quit = MenuItem::with_id(app, "menu_quit", "退出红果短剧", true, Some("CmdOrCtrl+Q"))?;

    let app_sub = Submenu::with_items(
        app,
        "红果短剧",
        true,
        &[
            &about,
            &check_update,
            &PredefinedMenuItem::separator(app)?,
            &hide,
            &hide_others,
            &show_all,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let edit_sub = Submenu::with_items(
        app,
        "编辑",
        true,
        &[
            &PredefinedMenuItem::undo(app, Some("撤销"))?,
            &PredefinedMenuItem::redo(app, Some("重做"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some("剪切"))?,
            &PredefinedMenuItem::copy(app, Some("复制"))?,
            &PredefinedMenuItem::paste(app, Some("粘贴"))?,
            &PredefinedMenuItem::select_all(app, Some("全选"))?,
        ],
    )?;

    let back = MenuItem::with_id(app, "menu_back", "后退", true, Some("CmdOrCtrl+["))?;
    let forward = MenuItem::with_id(app, "menu_forward", "前进", true, Some("CmdOrCtrl+]"))?;
    let reload = MenuItem::with_id(app, "menu_reload", "刷新页面", true, Some("CmdOrCtrl+R"))?;
    let home = MenuItem::with_id(app, "menu_home", "返回首页", true, Some("CmdOrCtrl+Shift+O"))?;
    let history = MenuItem::with_id(app, "menu_history", "播放记录", true, Some("CmdOrCtrl+Y"))?;
    let help = MenuItem::with_id(app, "menu_help", "快捷键说明", true, Some("CmdOrCtrl+/"))?;

    let nav_sub = Submenu::with_items(
        app,
        "导航",
        true,
        &[
            &back,
            &forward,
            &reload,
            &home,
            &PredefinedMenuItem::separator(app)?,
            &history,
            &help,
        ],
    )?;

    let pin = MenuItem::with_id(app, "menu_pin", "切换窗口置顶", true, Some("CmdOrCtrl+Shift+T"))?;
    let mini = MenuItem::with_id(app, "menu_mini", "打开 / 关闭独立小窗", true, Some("CmdOrCtrl+Shift+M"))?;
    let boss = MenuItem::with_id(app, "menu_boss", "老板键（隐藏并暂停）", true, Some("CmdOrCtrl+Shift+H"))?;
    let fullscreen = PredefinedMenuItem::fullscreen(app, Some("切换全屏"))?;
    let minimize = PredefinedMenuItem::minimize(app, Some("最小化"))?;

    let win_sub = Submenu::with_items(
        app,
        "窗口",
        true,
        &[
            &pin,
            &mini,
            &boss,
            &PredefinedMenuItem::separator(app)?,
            &fullscreen,
            &minimize,
        ],
    )?;

    let menu = Menu::with_items(app, &[&app_sub, &edit_sub, &nav_sub, &win_sub])?;
    app.set_menu(menu)?;

    app.on_menu_event(|app, event| match event.id().as_ref() {
        "menu_update" => {
            show_and_focus_main(app);
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.__HONGGUO_DESKTOP__?.openUpdateModal(true);");
            }
        }
        "menu_quit" => {
            save_all_window_state(app);
            let state = app.state::<AppState>();
            state.is_quitting.store(true, Ordering::SeqCst);
            app.exit(0);
        }
        "menu_back" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.history.back();");
            }
        }
        "menu_forward" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.history.forward();");
            }
        }
        "menu_reload" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.location.reload();");
            }
        }
        "menu_home" => {
            let _ = apply_go_home(app);
        }
        "menu_history" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.__HONGGUO_DESKTOP__?.toggleHistory();");
            }
        }
        "menu_help" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.__HONGGUO_DESKTOP__?.toggleHelp();");
            }
        }
        "menu_pin" => {
            let _ = apply_toggle_always_on_top(app);
        }
        "menu_mini" => {
            let _ = apply_toggle_mini_mode(app);
        }
        "menu_boss" => {
            apply_boss_toggle(app);
        }
        _ => {}
    });

    Ok(())
}

fn setup_global_shortcuts(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let modifier = Modifiers::SUPER | Modifiers::SHIFT;
    #[cfg(not(target_os = "macos"))]
    let modifier = Modifiers::CONTROL | Modifiers::SHIFT;

    let boss_shortcut = Shortcut::new(Some(modifier), Code::KeyH);
    let pin_shortcut = Shortcut::new(Some(modifier), Code::KeyT);
    let mini_shortcut = Shortcut::new(Some(modifier), Code::KeyM);

    let gs = app.global_shortcut();

    let _ = gs.on_shortcut(boss_shortcut, |app, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            apply_boss_toggle(app);
        }
    });

    let _ = gs.on_shortcut(pin_shortcut, |app, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            let _ = apply_toggle_always_on_top(app);
        }
    });

    let _ = gs.on_shortcut(mini_shortcut, |app, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            let _ = apply_toggle_mini_mode(app);
        }
    });
}

fn create_splash_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let splash = WebviewWindowBuilder::new(app, "splash", WebviewUrl::App("splash.html".into()))
        .title("红果短剧")
        .inner_size(SPLASH_WIDTH, SPLASH_HEIGHT)
        .decorations(false)
        .transparent(true)
        .resizable(false)
        .shadow(true)
        .theme(Some(Theme::Dark))
        .center()
        .build()?;

    let bounds = app.state::<AppState>().inner.lock().unwrap().normal_bounds.clone();
    if let (Some(bx), Some(by)) = (bounds.x, bounds.y) {
        if let Ok(monitors) = splash.available_monitors() {
            if let Some(mon) = monitors.into_iter().find(|m| {
                let mp = m.position();
                let ms = m.size();
                bx >= mp.x
                    && bx < mp.x + ms.width as i32
                    && by >= mp.y
                    && by < mp.y + ms.height as i32
            }) {
                let scale = mon.scale_factor();
                let mp = mon.position();
                let ms = mon.size();
                let main_w = (bounds.width * scale) as i32;
                let main_h = (bounds.height * scale) as i32;
                let splash_w = (SPLASH_WIDTH * scale) as i32;
                let splash_h = (SPLASH_HEIGHT * scale) as i32;
                let mut sx = bx + (main_w - splash_w) / 2;
                let mut sy = by + (main_h - splash_h) / 2;
                let max_x = mp.x + ms.width as i32 - splash_w;
                let max_y = mp.y + ms.height as i32 - splash_h;
                sx = sx.clamp(mp.x, max_x.max(mp.x));
                sy = sy.clamp(mp.y, max_y.max(mp.y));
                let _ = splash.set_position(PhysicalPosition::new(sx, sy));
            }
        }
    }

    let app_for_close = app.clone();
    splash.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { .. } = event {
            let state = app_for_close.state::<AppState>();
            if !state.main_revealed.load(Ordering::SeqCst)
                && !state.is_quitting.load(Ordering::SeqCst)
            {
                state.is_quitting.store(true, Ordering::SeqCst);
                app_for_close.exit(0);
            }
        }
    });

    Ok(splash)
}

fn create_main_window(app: &AppHandle, start_visible: bool) -> tauri::Result<WebviewWindow> {
    let state = app.state::<AppState>();
    let bounds = state.inner.lock().unwrap().normal_bounds.clone();
    let home_url: Url = HOME_URL.parse().expect("valid home url");

    let app_for_nav = app.clone();
    let app_for_new = app.clone();
    let app_for_load = app.clone();

    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(home_url))
        .title("红果短剧")
        .inner_size(bounds.width, bounds.height)
        .min_inner_size(380.0, 600.0)
        .visible(start_visible)
        .background_color(Color(15, 15, 18, 255))
        .theme(Some(Theme::Dark))
        .additional_browser_args("--enable-features=PlatformHEVCDecoderSupport")
        .initialization_script(INJECT_SCRIPT)
        .on_page_load(move |_window, payload| {
            let state = app_for_load.state::<AppState>();
            if state.main_revealed.load(Ordering::SeqCst) {
                return;
            }
            match payload.event() {
                PageLoadEvent::Started => {
                    update_splash_stage(&app_for_load, "正在连接红果短剧...");
                }
                PageLoadEvent::Finished => {
                    update_splash_stage(&app_for_load, "正在渲染页面内容...");
                    let app_backup = app_for_load.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(1200)).await;
                        reveal_main_window_once(&app_backup);
                    });
                }
            }
        })
        .on_navigation(move |url| {
            if is_allowed_in_app(url) {
                true
            } else {
                let _ = app_for_nav.opener().open_url(url.as_str(), None::<&str>);
                false
            }
        })
        .on_new_window(move |url, _features| {
            if is_allowed_in_app(&url) {
                if let Some(win) = app_for_new.get_webview_window("main") {
                    let _ = win.navigate(url);
                }
            } else {
                let _ = app_for_new.opener().open_url(url.as_str(), None::<&str>);
            }
            NewWindowResponse::Deny
        });

    #[cfg(target_os = "macos")]
    {
        builder = builder
            .user_agent(MACOS_SAFARI_UA)
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }

    let window = builder.build()?;

    if let (Some(x), Some(y)) = (bounds.x, bounds.y) {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    } else {
        let _ = window.center();
    }

    let app_for_events = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            let state = app_for_events.state::<AppState>();
            if !state.is_quitting.load(Ordering::SeqCst) {
                api.prevent_close();
                if let Some(win) = app_for_events.get_webview_window("main") {
                    capture_normal_bounds(&win, &state);
                    state.save_state(&app_for_events);
                    let _ = win.eval("window.__HONGGUO_DESKTOP__?.pauseVideo();");
                    let _ = win.hide();
                }
            }
        }
        WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
            let state = app_for_events.state::<AppState>();
            if let Some(win) = app_for_events.get_webview_window("main") {
                capture_normal_bounds(&win, &state);
            }
        }
        _ => {}
    });

    Ok(window)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_desktop_state,
            toggle_always_on_top,
            toggle_mini_mode,
            open_mini_player,
            close_mini_player,
            restore_from_mini,
            get_mini_session,
            toggle_mini_pin,
            sync_mini_progress,
            set_mini_orientation,
            toggle_mini_autohide,
            mini_hover_leave,
            boss_hide,
            navigate_home,
            open_external_url,
            get_bridge_status,
            fetch_full_episodes,
            prefetch_series,
            get_cloud_progress,
            get_cloud_watch_history,
            delete_cloud_watch_history,
            sync_cloud_progress,
            get_series_reaction_status,
            set_series_like,
            set_account_favorite,
            resolve_episode_stream,
            prepare_episode_stream,
            prefetch_episodes,
            fetch_episode_danmaku,
            get_update_state,
            check_for_updates,
            download_update,
            cancel_update_download,
            install_update,
            save_update_config,
            get_splash_info,
            main_window_ready,
            reveal_main_window,
        ])
        .setup(|app| {
            let handle = app.handle();
            app.manage(AppState::load(handle));

            // Show the local instant splash first so startup & post-update restart never show a black window.
            let has_splash = create_splash_window(handle).is_ok();
            if !has_splash {
                app.state::<AppState>()
                    .main_revealed
                    .store(true, Ordering::SeqCst);
            }

            let config_dir = handle.path().app_config_dir().ok();
            app.manage(HgEngine::start_with_config_dir(config_dir));
            let updater_state = UpdaterState::load(handle);
            app.manage(updater_state.clone());

            let tray_handles = setup_tray(handle)?;
            app.manage(tray_handles);

            #[cfg(target_os = "macos")]
            setup_macos_menu(handle)?;

            setup_global_shortcuts(handle);
            create_main_window(handle, !has_splash)?;
            start_mini_autohide_watcher(handle);
            updater::spawn_startup_auto_check(handle.clone(), updater_state);

            if has_splash {
                let app_safety = handle.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(8)).await;
                    reveal_main_window_once(&app_safety);
                });
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Hongguo Desktop");

    app.run(|app_handle, event| {
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen {
            has_visible_windows,
            ..
        } = event
        {
            if !has_visible_windows {
                let state = app_handle.state::<AppState>();
                if !state.main_revealed.load(Ordering::SeqCst) {
                    if let Some(splash) = app_handle.get_webview_window("splash") {
                        let _ = splash.show();
                        let _ = splash.set_focus();
                        return;
                    }
                }
                show_and_focus_main(app_handle);
            }
        }

        if let RunEvent::ExitRequested { .. } = event {
            save_all_window_state(app_handle);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{
        compute_anchored_mini_position, compute_clamped_mini_position, compute_fitted_mini_size,
    };

    #[test]
    fn restores_exact_position_on_primary_monitor() {
        let monitors = vec![(0, 0, 2880, 1800, 2.0)];
        let pos = compute_clamped_mini_position(400, 300, 270.0, 480.0, &monitors);
        assert_eq!(pos, Some((400, 300)));
    }

    #[test]
    fn restores_exact_position_on_secondary_negative_monitor() {
        let monitors = vec![(0, 0, 2560, 1440, 2.0), (-1920, 0, 1920, 1080, 1.0)];
        let pos = compute_clamped_mini_position(-1600, 120, 270.0, 480.0, &monitors);
        assert_eq!(pos, Some((-1600, 120)));
    }

    #[test]
    fn clamps_partially_offscreen_position_into_best_monitor() {
        let monitors = vec![(0, 0, 1920, 1080, 1.0)];
        // Window is 270x480; x=1800 puts right edge at 2070 -> clamped to 1920-270=1650
        let pos = compute_clamped_mini_position(1800, 700, 270.0, 480.0, &monitors);
        assert_eq!(pos, Some((1650, 600)));
    }

    #[test]
    fn falls_back_when_saved_monitor_is_disconnected() {
        let monitors = vec![(0, 0, 1920, 1080, 1.0)];
        let pos = compute_clamped_mini_position(3200, 200, 270.0, 480.0, &monitors);
        assert_eq!(pos, None);
    }

    #[test]
    fn fits_tall_portrait_video_without_side_black_bars() {
        // 9:18 (0.50) video in default 270x480 window -> 240x480
        let (w, h) = compute_fitted_mini_size(
            false,
            Some(0.5),
            Some((270.0, 480.0)),
            false,
            Some((1296.0, 810.0)),
        );
        assert_eq!((w, h), (240.0, 480.0));
    }

    #[test]
    fn preserves_user_resized_height_when_fitting_portrait_aspect() {
        // User resized height to 640, playing 9:18 video -> 320x640
        let (w, h) = compute_fitted_mini_size(
            false,
            Some(0.5),
            Some((360.0, 640.0)),
            false,
            Some((1296.0, 810.0)),
        );
        assert_eq!((w, h), (320.0, 640.0));
    }

    #[test]
    fn fits_landscape_4_3_video_preserving_long_side() {
        // Switching from 270x480 portrait to 4:3 landscape -> ref_w=480, content_h=360 -> 480x360
        let (w, h) = compute_fitted_mini_size(
            true,
            Some(4.0 / 3.0),
            Some((270.0, 480.0)),
            false,
            Some((1296.0, 810.0)),
        );
        assert_eq!((w, h), (480.0, 360.0));
    }

    #[test]
    fn enforces_min_width_while_keeping_aspect_ratio() {
        // Very narrow portrait at small height 300 -> width hits 200, height scales to 200/0.45=444
        let (w, h) = compute_fitted_mini_size(
            false,
            Some(0.45),
            Some((200.0, 300.0)),
            false,
            Some((1296.0, 810.0)),
        );
        assert_eq!((w, h), (200.0, 444.0));
    }

    #[test]
    fn anchors_nearest_screen_corner_when_resizing() {
        let mon = Some((0, 0, 1920, 1080));
        // Right half -> right edge stays anchored (1600 + 270 - 241 = 1629)
        assert_eq!(
            compute_anchored_mini_position(1600, 60, 270, 480, 241, 480, mon),
            (1629, 60)
        );
        // Left half -> left edge stays anchored
        assert_eq!(
            compute_anchored_mini_position(40, 60, 270, 480, 241, 480, mon),
            (40, 60)
        );
        // Bottom-left -> bottom & left edges stay anchored (560 + 480 - 360 = 680)
        assert_eq!(
            compute_anchored_mini_position(40, 560, 270, 480, 480, 360, mon),
            (40, 680)
        );
    }
}
