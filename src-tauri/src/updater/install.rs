// Platform-specific package installation (macOS bundle replacement / Windows installer) & marker.

#[cfg(target_os = "macos")]
use super::config::is_safe_filename;
use super::config::{normalize_version, now_unix_secs};
use super::download::compute_file_sha256;
use super::{
    push_update_state, UpdateInfo, UpdaterState, CURRENT_VERSION, JUST_UPDATED_FILENAME,
    JUST_UPDATED_MAX_AGE_SECS,
};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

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
                    crate::save_all_window_state(&app_exit);
                    let state = app_exit.state::<AppState>();
                    if let Some(win) = app_exit.get_webview_window("main") {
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
pub(super) fn resolve_current_macos_app_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法获取当前应用路径: {e}"))?;
    let canon = fs::canonicalize(&exe).unwrap_or(exe);
    resolve_macos_app_bundle_from_exe(&canon)
}

#[cfg(target_os = "macos")]
pub(super) fn is_dir_writable(dir: &Path) -> bool {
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
