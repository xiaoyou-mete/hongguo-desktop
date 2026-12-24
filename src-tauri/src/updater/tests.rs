use super::config::normalize_release_page_url;
use super::manifest::{match_github_api_asset, GithubReleaseAsset};
use super::*;
use std::path::Path;

#[test]
fn test_semver_comparison() {
    assert!(is_newer_version("0.1.2", "0.1.1"));
    assert!(is_newer_version("v0.1.10", "0.1.2"));
    assert!(is_newer_version("0.2.0", "0.1.9"));
    assert!(is_newer_version("1.0.0", "0.9.9"));
    assert!(is_newer_version("0.2.0", "0.2.0-beta.1"));
    assert!(!is_newer_version("0.1.1", "0.1.1"));
    assert!(!is_newer_version("v0.1.1", "0.1.1"));
    assert!(!is_newer_version("0.1.0", "0.1.1"));
    assert!(!is_newer_version("0.2.0-beta.1", "0.2.0"));
    assert!(!is_newer_version("invalid", "0.1.1"));
}

#[test]
fn test_mirror_url_rewriting() {
    let url = "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe";
    let ghproxy = MirrorOption {
        id: "gh-proxy-com".into(),
        name: "GH-Proxy".into(),
        prefix: "https://gh-proxy.com/".into(),
        description: String::new(),
    };
    assert_eq!(
        apply_mirror_url(&ghproxy, url),
        "https://gh-proxy.com/https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe"
    );

    let no_slash = MirrorOption {
        id: "custom".into(),
        name: "Custom".into(),
        prefix: "https://proxy.example.com".into(),
        description: String::new(),
    };
    assert_eq!(
        apply_mirror_url(&no_slash, url),
        "https://proxy.example.com/https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe"
    );

    let direct = MirrorOption {
        id: "direct".into(),
        name: "Direct".into(),
        prefix: String::new(),
        description: String::new(),
    };
    assert_eq!(apply_mirror_url(&direct, url), url);
}

#[test]
fn test_release_url_validation() {
    assert!(is_valid_release_asset_url(
        "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_windows_x64.exe"
    ));
    assert!(!is_valid_release_asset_url(
        "https://evil.example.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/app.exe"
    ));
    assert!(!is_valid_release_asset_url(
        "https://github.com/other/repo/releases/download/v0.1.2/app.exe"
    ));
    assert!(!is_valid_release_asset_url(
        "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/../../evil.exe"
    ));
}

#[test]
fn test_untagged_draft_url_normalization() {
    assert_eq!(
        normalize_release_asset_url(
            "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/untagged-bfdae9a8c4cb09794b00/hongguo-desktop_0.2.1_macos_arm64.app.zip",
            "v0.2.1"
        ),
        "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.2.1/hongguo-desktop_0.2.1_macos_arm64.app.zip"
    );
    assert_eq!(
        normalize_release_page_url(
            "https://github.com/xiaoyou-mete/hongguo-desktop/releases/tag/untagged-bfdae9a8c4cb09794b00",
            "v0.2.1"
        ),
        "https://github.com/xiaoyou-mete/hongguo-desktop/releases/tag/v0.2.1"
    );
}

#[test]
fn test_github_api_asset_matching() {
    let assets = vec![
        GithubReleaseAsset {
            name: "hongguo-desktop_0.1.2_macos_arm64.dmg".into(),
            browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_macos_arm64.dmg".into(),
            size: 1000,
        },
        GithubReleaseAsset {
            name: "hongguo-desktop_0.1.2_macos_arm64.app.zip".into(),
            browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_macos_arm64.app.zip".into(),
            size: 900,
        },
        GithubReleaseAsset {
            name: "hongguo-desktop_0.1.2_macos_x64.dmg".into(),
            browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_macos_x64.dmg".into(),
            size: 1100,
        },
        GithubReleaseAsset {
            name: "hongguo-desktop_0.1.2_windows_x64.exe".into(),
            browser_download_url: "https://github.com/xiaoyou-mete/hongguo-desktop/releases/download/v0.1.2/hongguo-desktop_0.1.2_windows_x64.exe".into(),
            size: 1200,
        },
    ];

    let mac_arm = match_github_api_asset(&assets, "darwin-aarch64").unwrap();
    assert_eq!(mac_arm.kind, "macos-zip");
    assert!(mac_arm.filename.ends_with(".app.zip"));
    assert!(mac_arm.installer_url.as_deref().unwrap().ends_with(".dmg"));

    let mac_x64 = match_github_api_asset(&assets, "darwin-x86_64").unwrap();
    assert_eq!(mac_x64.kind, "macos-dmg");

    let win = match_github_api_asset(&assets, "windows-x86_64").unwrap();
    assert_eq!(win.kind, "windows-nsis");
    assert!(win.filename.ends_with(".exe"));
}

#[cfg(target_os = "macos")]
#[test]
fn test_macos_bundle_path_resolution() {
    assert_eq!(
        resolve_macos_app_bundle_from_exe(Path::new(
            "/Applications/HongguoDesktop.app/Contents/MacOS/hongguo-desktop"
        ))
        .unwrap(),
        PathBuf::from("/Applications/HongguoDesktop.app")
    );
    assert!(resolve_macos_app_bundle_from_exe(Path::new(
        "/Volumes/HongguoDesktop/HongguoDesktop.app/Contents/MacOS/hongguo-desktop"
    ))
    .is_err());
    assert!(resolve_macos_app_bundle_from_exe(Path::new(
        "/private/var/folders/xx/AppTranslocation/abc/d/HongguoDesktop.app/Contents/MacOS/hongguo-desktop"
    ))
    .is_err());
    assert!(resolve_macos_app_bundle_from_exe(Path::new(
        "/Users/dev/project/target/debug/hongguo-desktop"
    ))
    .is_err());
}
