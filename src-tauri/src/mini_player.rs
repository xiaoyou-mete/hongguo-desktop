// Mini-player window sizing, multi-monitor positioning, lifecycle, and edge autohide.

use crate::shell::{push_progress_to_main, show_and_focus_main, show_toast, sync_frontend_state};
use crate::state::{
    AppState, DesktopStateSnapshot, MiniProgressUpdate, MiniSession, INVALID_COORD_SENTINEL,
    MINI_HEIGHT, MINI_LAND_HEIGHT, MINI_LAND_WIDTH, MINI_MIN_HEIGHT, MINI_MIN_WIDTH, MINI_WIDTH,
};
use crate::WEBVIEW_BROWSER_ARGS;
use std::time::{Duration, Instant};
use tauri::window::Color;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, Theme, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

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

pub(crate) fn compute_clamped_mini_position(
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

pub(crate) fn resolve_mini_initial_position(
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

pub(crate) fn apply_toggle_always_on_top(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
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

pub(crate) fn apply_open_mini_player(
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
        .background_color(Color(0, 0, 0, 0))
        .resizable(true)
        .always_on_top(pin)
        // On Windows, native undecorated shadow forces a DWM 1px border & 8px frame
        // that shows white corner artifacts outside the CSS border-radius.
        .shadow(cfg!(not(target_os = "windows")))
        .theme(Some(Theme::Dark))
        .additional_browser_args(WEBVIEW_BROWSER_ARGS)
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
            WindowEvent::Focused(false) => {
                let st = app_ev.state::<AppState>();
                if let Some(mw) = app_ev.get_webview_window("mini") {
                    if mw.is_visible().unwrap_or(false) {
                        let _ = capture_mini_bounds(&mw, &st);
                        let rect = st.inner.lock().unwrap().mini_rect;
                        let inside = match (rect, mw.cursor_position()) {
                            (Some(r), Ok(cursor)) => {
                                is_point_inside_rect(cursor.x as i32, cursor.y as i32, r, 0)
                            }
                            _ => false,
                        };
                        if !inside {
                            let _ = mw.eval("window.__HG_MINI__?.setCursorInside(false);");
                        }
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

pub(crate) fn apply_close_mini_player(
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

pub(crate) fn apply_restore_from_mini(
    app: &AppHandle,
    update: Option<MiniProgressUpdate>,
) -> Result<DesktopStateSnapshot, String> {
    apply_close_mini_player(app, update, true)
}

pub(crate) fn apply_toggle_mini_mode(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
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

pub(crate) fn apply_toggle_mini_pin(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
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

pub(crate) fn compute_fitted_mini_size(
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

pub(crate) fn compute_anchored_mini_position(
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

pub(crate) fn apply_set_mini_orientation(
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

pub(crate) fn apply_toggle_mini_autohide(app: &AppHandle) -> Result<DesktopStateSnapshot, String> {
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

pub(crate) fn apply_mini_hover_leave(app: &AppHandle) {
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

pub(crate) fn is_point_inside_rect(
    cx: i32,
    cy: i32,
    rect: (i32, i32, i32, i32),
    pad: i32,
) -> bool {
    let (rx, ry, rw, rh) = rect;
    cx >= rx - pad && cx <= rx + rw + pad && cy >= ry - pad && cy <= ry + rh + pad
}

pub(crate) fn start_mini_autohide_watcher(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut last_hud_inside: Option<bool> = None;
        let mut last_session_seq: u64 = 0;

        loop {
            let sleep_ms = {
                let state = handle.state::<AppState>();
                let guard = state.inner.lock().unwrap();
                if !guard.mini_mode {
                    200
                } else if guard.mini_autohide {
                    30
                } else {
                    80
                }
            };
            std::thread::sleep(Duration::from_millis(sleep_ms));

            let Some(win) = handle.get_webview_window("mini") else {
                last_hud_inside = None;
                continue;
            };
            let state = handle.state::<AppState>();

            let (mini_mode, autohide, hidden_by_hover, saved_rect, grace_until, session_seq) = {
                let guard = state.inner.lock().unwrap();
                (
                    guard.mini_mode,
                    guard.mini_autohide,
                    guard.mini_hidden_by_hover,
                    guard.mini_rect,
                    guard.mini_grace_until,
                    guard.mini_session_seq,
                )
            };

            if !mini_mode {
                last_hud_inside = None;
                continue;
            }

            if session_seq != last_session_seq {
                last_session_seq = session_seq;
                last_hud_inside = None;
            }

            if !autohide && hidden_by_hover {
                {
                    let mut guard = state.inner.lock().unwrap();
                    guard.mini_hidden_by_hover = false;
                }
                let _ = win.show();
                let _ = win.eval("window.__HG_MINI__?.onHoverShow();");
            }

            let visible = win.is_visible().unwrap_or(false);
            if !visible && !(autohide && hidden_by_hover) {
                last_hud_inside = None;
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

            let (Some(rect), Ok(cursor)) = (rect, win.cursor_position()) else {
                continue;
            };

            let cx = cursor.x as i32;
            let cy = cursor.y as i32;

            // Sync native cursor presence to mini-player HUD (fixes lost WKWebView pointerleave on macOS)
            if visible {
                let hud_inside = is_point_inside_rect(cx, cy, rect, 0);
                if last_hud_inside != Some(hud_inside) {
                    last_hud_inside = Some(hud_inside);
                    let flag = if hud_inside { "true" } else { "false" };
                    let _ = win.eval(format!("window.__HG_MINI__?.setCursorInside({flag});"));
                }
            }

            if !autohide {
                continue;
            }

            let pad = (2.0 * scale) as i32;
            let inside = is_point_inside_rect(cx, cy, rect, pad);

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
                last_hud_inside = Some(false);
                let _ = win.eval("window.__HG_MINI__?.onHoverHide();");
                let _ = win.hide();
            }
        }
    });
}


#[cfg(test)]
mod tests {
    use super::{
        compute_anchored_mini_position, compute_clamped_mini_position, compute_fitted_mini_size,
        is_point_inside_rect,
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

    #[test]
    fn checks_cursor_hit_testing_with_and_without_padding() {
        let rect = (100, 200, 270, 480);
        assert!(is_point_inside_rect(100, 200, rect, 0));
        assert!(is_point_inside_rect(370, 680, rect, 0));
        assert!(!is_point_inside_rect(99, 200, rect, 0));
        assert!(!is_point_inside_rect(371, 680, rect, 0));
        assert!(is_point_inside_rect(98, 200, rect, 2));
        assert!(!is_point_inside_rect(97, 200, rect, 2));
    }
}
