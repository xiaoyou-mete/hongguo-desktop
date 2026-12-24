// Desktop shell: tray icon, macOS menu, global shortcuts, splash & main windows, boss key.

use crate::mini_player::{
    apply_toggle_always_on_top, apply_toggle_mini_autohide, apply_toggle_mini_mode,
    capture_mini_bounds, capture_normal_bounds, save_all_window_state,
};
use crate::state::{AppState, DesktopStateSnapshot, MiniProgressUpdate};
use crate::{HOME_URL, INJECT_SCRIPT, SPLASH_HEIGHT, SPLASH_WIDTH, WEBVIEW_BROWSER_ARGS};
#[cfg(target_os = "macos")]
use crate::MACOS_SAFARI_UA;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::Color;
use tauri::{
    AppHandle, Manager, PhysicalPosition, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use url::Url;

pub(crate) struct TrayHandles {
    pub(crate) pin_item: CheckMenuItem<tauri::Wry>,
    pub(crate) mini_item: CheckMenuItem<tauri::Wry>,
    pub(crate) mini_autohide_item: CheckMenuItem<tauri::Wry>,
}

pub(crate) fn is_allowed_in_app(url: &Url) -> bool {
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

pub(crate) fn sync_frontend_state(app: &AppHandle, snapshot: &DesktopStateSnapshot) {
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

pub(crate) fn show_toast(app: &AppHandle, message: &str) {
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

pub(crate) fn push_progress_to_main(app: &AppHandle, update: &MiniProgressUpdate) {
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

pub(crate) fn update_splash_stage(app: &AppHandle, stage: &str) {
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

pub(crate) fn reveal_main_window_once(app: &AppHandle) {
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

pub(crate) fn show_and_focus_main(app: &AppHandle) {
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


pub(crate) fn apply_boss_toggle(app: &AppHandle) {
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

pub(crate) fn apply_go_home(app: &AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    let url: Url = HOME_URL.parse().map_err(|e: url::ParseError| e.to_string())?;
    win.navigate(url).map_err(|e| e.to_string())
}


pub(crate) fn setup_tray(app: &AppHandle) -> tauri::Result<TrayHandles> {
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
pub(crate) fn setup_macos_menu(app: &AppHandle) -> tauri::Result<()> {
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

pub(crate) fn setup_global_shortcuts(app: &AppHandle) {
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

pub(crate) fn create_splash_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let splash = WebviewWindowBuilder::new(app, "splash", WebviewUrl::App("splash.html".into()))
        .title("红果短剧")
        .inner_size(SPLASH_WIDTH, SPLASH_HEIGHT)
        .decorations(false)
        .transparent(true)
        .background_color(Color(0, 0, 0, 0))
        .resizable(false)
        // On Windows, native undecorated shadow forces a DWM 1px border & 8px frame
        // that shows white corner artifacts outside the CSS border-radius.
        .shadow(cfg!(not(target_os = "windows")))
        .theme(Some(Theme::Dark))
        .additional_browser_args(WEBVIEW_BROWSER_ARGS)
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

pub(crate) fn create_main_window(app: &AppHandle, start_visible: bool) -> tauri::Result<WebviewWindow> {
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
        .additional_browser_args(WEBVIEW_BROWSER_ARGS)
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

