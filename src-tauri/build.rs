use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn emit_rerun_recursive(dir: &Path) {
    println!("cargo:rerun-if-changed={}", dir.display());
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                emit_rerun_recursive(&path);
            } else {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}

fn ensure_inject_bundle() {
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    let inject_dir = manifest_dir.join("inject");
    let build_script = manifest_dir.join("../scripts/build-inject.mjs");
    let bundle_path = manifest_dir.join("src/generated/inject.bundle.js");

    emit_rerun_recursive(&inject_dir);
    println!("cargo:rerun-if-changed={}", build_script.display());

    let status = Command::new("node").arg(&build_script).status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            if !bundle_path.exists() {
                panic!(
                    "scripts/build-inject.mjs failed with status {s}. Run `npm install && npm run build:inject` first."
                );
            }
            println!(
                "cargo:warning=scripts/build-inject.mjs exited with {s}; using existing generated bundle"
            );
        }
        Err(err) => {
            if !bundle_path.exists() {
                panic!(
                    "failed to invoke `node scripts/build-inject.mjs` ({err}) and {} is missing. Run `npm run build:inject` first.",
                    bundle_path.display()
                );
            }
            println!(
                "cargo:warning=failed to invoke node ({err}); using existing generated bundle"
            );
        }
    }
}

fn main() {
    ensure_inject_bundle();

    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "get_desktop_state",
                "toggle_always_on_top",
                "toggle_mini_mode",
                "open_mini_player",
                "close_mini_player",
                "restore_from_mini",
                "get_mini_session",
                "toggle_mini_pin",
                "sync_mini_progress",
                "set_mini_orientation",
                "toggle_mini_autohide",
                "mini_hover_leave",
                "boss_hide",
                "navigate_home",
                "open_external_url",
                "get_bridge_status",
                "fetch_full_episodes",
                "prefetch_series",
                "get_cloud_progress",
                "get_cloud_watch_history",
                "delete_cloud_watch_history",
                "sync_cloud_progress",
                "get_series_reaction_status",
                "set_series_like",
                "set_account_favorite",
                "resolve_episode_stream",
                "prepare_episode_stream",
                "prefetch_episodes",
                "fetch_episode_danmaku",
                "get_update_state",
                "check_for_updates",
                "download_update",
                "cancel_update_download",
                "install_update",
                "save_update_config",
                "get_splash_info",
                "main_window_ready",
                "reveal_main_window",
            ]),
        ),
    )
    .expect("failed to run tauri-build");
}
