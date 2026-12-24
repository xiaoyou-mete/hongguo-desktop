mod commands;
mod hg;
mod mini_player;
mod shell;
mod state;
mod updater;

use hg::HgEngine;
use mini_player::{save_all_window_state, start_mini_autohide_watcher};
use shell::{
    create_main_window, create_splash_window, reveal_main_window_once, setup_global_shortcuts,
    setup_tray,
};
#[cfg(target_os = "macos")]
use shell::{setup_macos_menu, show_and_focus_main};
use state::AppState;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{Manager, RunEvent};
use updater::UpdaterState;

pub(crate) const HOME_URL: &str = "https://hongguoduanju.com/";
pub(crate) const SPLASH_WIDTH: f64 = 340.0;
pub(crate) const SPLASH_HEIGHT: f64 = 248.0;
// Windows WebView2 requires every window sharing the default user data folder
// to be created with identical browser arguments (otherwise it fails with 0x8007139F).
pub(crate) const WEBVIEW_BROWSER_ARGS: &str = "--enable-features=PlatformHEVCDecoderSupport";
pub(crate) const INJECT_SCRIPT: &str = include_str!("generated/inject.bundle.js");
#[cfg(target_os = "macos")]
pub(crate) const MACOS_SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::get_desktop_state,
            commands::toggle_always_on_top,
            commands::toggle_mini_mode,
            commands::open_mini_player,
            commands::close_mini_player,
            commands::restore_from_mini,
            commands::get_mini_session,
            commands::toggle_mini_pin,
            commands::sync_mini_progress,
            commands::set_mini_orientation,
            commands::toggle_mini_autohide,
            commands::mini_hover_leave,
            commands::boss_hide,
            commands::navigate_home,
            commands::open_external_url,
            commands::get_bridge_status,
            commands::fetch_full_episodes,
            commands::prefetch_series,
            commands::get_cloud_progress,
            commands::get_cloud_watch_history,
            commands::delete_cloud_watch_history,
            commands::sync_cloud_progress,
            commands::get_series_reaction_status,
            commands::set_series_like,
            commands::set_account_favorite,
            commands::resolve_episode_stream,
            commands::prepare_episode_stream,
            commands::prefetch_episodes,
            commands::fetch_episode_danmaku,
            commands::get_update_state,
            commands::check_for_updates,
            commands::download_update,
            commands::cancel_update_download,
            commands::install_update,
            commands::save_update_config,
            commands::get_splash_info,
            commands::main_window_ready,
            commands::reveal_main_window,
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

