// Tauri IPC command handlers exposed to the injected webview and splash window.

use crate::hg::{
    account::{
        AccountReactionStatus, CloudProgress, CloudWatchHistorySnapshot, DeleteHistoryResult,
        ReactionActionResult,
    },
    api::SeriesEpisodes,
    danmaku::DanmakuResponse,
    BridgeStatus, HgEngine, ResolvedStream,
};
use crate::mini_player::{
    apply_close_mini_player, apply_mini_hover_leave, apply_open_mini_player,
    apply_restore_from_mini, apply_set_mini_orientation, apply_toggle_always_on_top,
    apply_toggle_mini_autohide, apply_toggle_mini_mode, apply_toggle_mini_pin,
};
use crate::shell::{apply_go_home, push_progress_to_main, reveal_main_window_once};
use crate::state::{
    AppState, DesktopStateSnapshot, MiniProgressUpdate, MiniSession, SplashInfo,
};
use crate::updater::{self, InstallResult, UpdateConfigPatch, UpdateSnapshot, UpdaterState};
use std::sync::Arc;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_opener::OpenerExt;
use url::Url;

#[tauri::command]
pub(crate) fn get_desktop_state(state: tauri::State<'_, AppState>) -> DesktopStateSnapshot {
    state.snapshot()
}

#[tauri::command]
pub(crate) fn toggle_always_on_top(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_always_on_top(&app)
}

#[tauri::command]
pub(crate) async fn toggle_mini_mode(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_mini_mode(&app)
}

#[tauri::command]
pub(crate) async fn open_mini_player(app: AppHandle, session: MiniSession) -> Result<DesktopStateSnapshot, String> {
    apply_open_mini_player(&app, session)
}

#[tauri::command]
pub(crate) async fn close_mini_player(
    app: AppHandle,
    update: Option<MiniProgressUpdate>,
) -> Result<DesktopStateSnapshot, String> {
    apply_close_mini_player(&app, update, false)
}

#[tauri::command]
pub(crate) async fn restore_from_mini(
    app: AppHandle,
    update: Option<MiniProgressUpdate>,
) -> Result<DesktopStateSnapshot, String> {
    apply_restore_from_mini(&app, update)
}

#[tauri::command]
pub(crate) fn get_mini_session(state: tauri::State<'_, AppState>) -> Option<MiniSession> {
    state.inner.lock().unwrap().mini_session.clone()
}

#[tauri::command]
pub(crate) async fn toggle_mini_pin(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_mini_pin(&app)
}

#[tauri::command]
pub(crate) fn sync_mini_progress(app: AppHandle, update: MiniProgressUpdate) {
    push_progress_to_main(&app, &update);
}

#[tauri::command]
pub(crate) async fn set_mini_orientation(
    app: AppHandle,
    landscape: bool,
    aspect_ratio: Option<f64>,
) -> Result<DesktopStateSnapshot, String> {
    apply_set_mini_orientation(&app, landscape, aspect_ratio)
}

#[tauri::command]
pub(crate) async fn toggle_mini_autohide(app: AppHandle) -> Result<DesktopStateSnapshot, String> {
    apply_toggle_mini_autohide(&app)
}

#[tauri::command]
pub(crate) fn mini_hover_leave(app: AppHandle) {
    apply_mini_hover_leave(&app);
}

#[tauri::command]
pub(crate) fn boss_hide(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.eval("window.__HONGGUO_DESKTOP__?.bossPause();");
        win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn navigate_home(app: AppHandle) -> Result<(), String> {
    apply_go_home(&app)
}

#[tauri::command]
pub(crate) fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let parsed: Url = url.parse().map_err(|e: url::ParseError| e.to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("仅支持打开 http/https 链接".into());
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn get_bridge_status(engine: tauri::State<'_, Arc<HgEngine>>) -> BridgeStatus {
    engine.status()
}

#[tauri::command]
pub(crate) async fn fetch_full_episodes(
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
) -> Result<SeriesEpisodes, String> {
    engine.fetch_episodes(&series_id).await
}

#[tauri::command]
pub(crate) fn prefetch_series(engine: tauri::State<'_, Arc<HgEngine>>, series_id: String) {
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
pub(crate) async fn get_cloud_progress(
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
pub(crate) async fn get_cloud_watch_history(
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
pub(crate) async fn delete_cloud_watch_history(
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
pub(crate) async fn sync_cloud_progress(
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
pub(crate) async fn get_series_reaction_status(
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
pub(crate) async fn set_series_like(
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
pub(crate) async fn set_account_favorite(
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
pub(crate) async fn fetch_episode_danmaku(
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
pub(crate) async fn resolve_episode_stream(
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
pub(crate) async fn prepare_episode_stream(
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
pub(crate) fn prefetch_episodes(
    engine: tauri::State<'_, Arc<HgEngine>>,
    series_id: String,
    current_vid: Option<String>,
    quality: Option<String>,
    next_vids: Vec<String>,
) {
    engine.prefetch_episodes_bg(series_id, current_vid, quality, next_vids);
}

#[tauri::command]
pub(crate) fn get_update_state(updater: tauri::State<'_, Arc<UpdaterState>>) -> UpdateSnapshot {
    updater.snapshot()
}

#[tauri::command]
pub(crate) async fn check_for_updates(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
    manual: Option<bool>,
) -> Result<UpdateSnapshot, String> {
    updater::check_for_updates(&app, &updater, manual.unwrap_or(true)).await
}

#[tauri::command]
pub(crate) fn download_update(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
) -> Result<UpdateSnapshot, String> {
    updater::start_download_update(app, updater.inner().clone())
}

#[tauri::command]
pub(crate) fn cancel_update_download(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
) -> UpdateSnapshot {
    updater.cancel_download(&app)
}

#[tauri::command]
pub(crate) async fn install_update(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
) -> Result<InstallResult, String> {
    updater::install_downloaded_update(&app, &updater).await
}

#[tauri::command]
pub(crate) fn save_update_config(
    app: AppHandle,
    updater: tauri::State<'_, Arc<UpdaterState>>,
    patch: UpdateConfigPatch,
) -> Result<UpdateSnapshot, String> {
    let snap = updater.save_config(patch)?;
    updater::push_update_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub(crate) fn get_splash_info(state: tauri::State<'_, AppState>) -> SplashInfo {
    state.splash_info()
}

#[tauri::command]
pub(crate) fn main_window_ready(app: AppHandle) {
    reveal_main_window_once(&app);
}

#[tauri::command]
pub(crate) fn reveal_main_window(app: AppHandle) {
    reveal_main_window_once(&app);
}
