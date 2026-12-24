// Mirror selection, semver comparison, and release URL/asset validation.

use super::{
    builtin_mirrors, current_platform_key, MirrorOption, PlatformAsset, UpdateConfig,
    UpdateManifest, GITHUB_OWNER, GITHUB_REPO,
};
use url::Url;

pub(super) fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(super) fn normalize_mirror_mode(mode: &str) -> String {
    let m = mode.trim();
    if m == "auto" || m == "custom" {
        return m.to_string();
    }
    if builtin_mirrors().iter().any(|opt| opt.id == m) {
        return m.to_string();
    }
    "auto".to_string()
}

pub fn normalize_mirror_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    }
}

pub fn validate_mirror_prefix(raw: &str) -> Result<String, String> {
    let normalized = normalize_mirror_prefix(raw);
    if normalized.is_empty() {
        return Err("自定义镜像地址不能为空".to_string());
    }
    let parsed = Url::parse(&normalized).map_err(|_| "自定义镜像地址格式无效，请以 https:// 开头".to_string())?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err("自定义镜像地址仅支持 http 或 https 协议".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("自定义镜像地址缺少有效域名".to_string());
    }
    Ok(normalized)
}

pub(super) fn sanitize_config(mut cfg: UpdateConfig) -> UpdateConfig {
    cfg.mirror_mode = normalize_mirror_mode(&cfg.mirror_mode);
    if !cfg.custom_mirror.is_empty() {
        match validate_mirror_prefix(&cfg.custom_mirror) {
            Ok(valid) => cfg.custom_mirror = valid,
            Err(_) => cfg.custom_mirror.clear(),
        }
    }
    if let Some(ref last) = cfg.last_working_mirror {
        if !builtin_mirrors().iter().any(|m| m.id == *last) {
            cfg.last_working_mirror = None;
        }
    }
    cfg
}

pub fn build_candidate_mirrors(cfg: &UpdateConfig) -> Result<Vec<MirrorOption>, String> {
    let all = builtin_mirrors();
    match cfg.mirror_mode.as_str() {
        "custom" => {
            let prefix = validate_mirror_prefix(&cfg.custom_mirror)?;
            Ok(vec![MirrorOption {
                id: "custom".to_string(),
                name: "自定义镜像".to_string(),
                prefix,
                description: "用户自定义 GitHub 代理地址".to_string(),
            }])
        }
        "auto" => {
            let mut ordered = Vec::with_capacity(all.len());
            if let Some(ref last_id) = cfg.last_working_mirror {
                if let Some(found) = all.iter().find(|m| m.id == *last_id) {
                    ordered.push(found.clone());
                }
            }
            for m in all {
                if !ordered.iter().any(|o| o.id == m.id) {
                    ordered.push(m);
                }
            }
            Ok(ordered)
        }
        specific => {
            if let Some(found) = all.into_iter().find(|m| m.id == specific) {
                Ok(vec![found])
            } else {
                Ok(builtin_mirrors())
            }
        }
    }
}

pub fn apply_mirror_url(mirror: &MirrorOption, github_url: &str) -> String {
    if mirror.prefix.is_empty() {
        github_url.to_string()
    } else {
        let prefix = normalize_mirror_prefix(&mirror.prefix);
        format!("{prefix}{github_url}")
    }
}

pub(super) fn build_preferred_browser_url(asset: &PlatformAsset, cfg: &UpdateConfig) -> String {
    let canonical = asset.installer_url.as_deref().unwrap_or(&asset.url);
    if let Ok(candidates) = build_candidate_mirrors(cfg) {
        if let Some(first) = candidates.first() {
            return apply_mirror_url(first, canonical);
        }
    }
    canonical.to_string()
}

pub fn normalize_version(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).to_string()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ParsedSemver {
    nums: Vec<u64>,
    prerelease: Option<String>,
}

pub(super) fn parse_semver(raw: &str) -> Option<ParsedSemver> {
    let clean = normalize_version(raw);
    if clean.is_empty() {
        return None;
    }
    let without_build = clean.split('+').next().unwrap_or(&clean);
    let mut parts = without_build.splitn(2, '-');
    let core = parts.next()?;
    let prerelease = parts.next().map(|s| s.to_string()).filter(|s| !s.is_empty());
    let mut nums = Vec::new();
    for seg in core.split('.') {
        if seg.is_empty() || !seg.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        nums.push(seg.parse::<u64>().ok()?);
    }
    if nums.is_empty() {
        return None;
    }
    Some(ParsedSemver { nums, prerelease })
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    let (Some(r), Some(c)) = (parse_semver(remote), parse_semver(current)) else {
        return false;
    };
    let len = r.nums.len().max(c.nums.len());
    for i in 0..len {
        let rv = *r.nums.get(i).unwrap_or(&0);
        let cv = *c.nums.get(i).unwrap_or(&0);
        if rv != cv {
            return rv > cv;
        }
    }
    match (&r.prerelease, &c.prerelease) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(rp), Some(cp)) => rp > cp,
        (None, None) => false,
    }
}

pub(super) fn is_valid_release_asset_url(url_str: &str) -> bool {
    let expected_prefix = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/"
    );
    if !url_str.starts_with(&expected_prefix) {
        return false;
    }
    let Ok(parsed) = Url::parse(url_str) else {
        return false;
    };
    if parsed.scheme() != "https" || parsed.host_str() != Some("github.com") {
        return false;
    }
    !url_str.contains("..") && !url_str.contains('\\') && !url_str.chars().any(|c| c.is_control())
}

pub(super) fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 180
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.starts_with('.')
        && !name.chars().any(|c| c.is_control())
}

pub fn normalize_release_asset_url(raw: &str, tag: &str) -> String {
    let untagged_prefix = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/untagged-"
    );
    if !tag.is_empty() && raw.starts_with(&untagged_prefix) {
        if let Some(rest) = raw.strip_prefix(&untagged_prefix) {
            if let Some((_, file_part)) = rest.split_once('/') {
                if !file_part.is_empty() {
                    return format!(
                        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/download/{tag}/{file_part}"
                    );
                }
            }
        }
    }
    raw.to_string()
}

pub(super) fn normalize_release_page_url(raw: &str, tag: &str) -> String {
    let untagged_prefix = format!(
        "https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/tag/untagged-"
    );
    if raw.is_empty() || raw.starts_with(&untagged_prefix) {
        format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases/tag/{tag}")
    } else {
        raw.to_string()
    }
}

pub(super) fn validate_platform_asset(asset: &PlatformAsset) -> Result<(), String> {
    if !is_safe_filename(&asset.filename) {
        return Err("更新清单中的文件名不合法".to_string());
    }
    if !is_valid_release_asset_url(&asset.url) {
        return Err("更新清单中的下载地址不在官方仓库范围内，已拒绝".to_string());
    }
    if let Some(ref inst_url) = asset.installer_url {
        if !is_valid_release_asset_url(inst_url) {
            return Err("更新清单中的备用安装包地址不合法".to_string());
        }
    }
    if let Some(ref sha) = asset.sha256 {
        let s = sha.trim();
        if !s.is_empty() && (s.len() != 64 || !s.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err("更新清单中的 SHA-256 校验值格式无效".to_string());
        }
    }
    Ok(())
}

pub(super) fn select_platform_asset(manifest: &UpdateManifest) -> Option<PlatformAsset> {
    let key = current_platform_key();
    if let Some(a) = manifest.platforms.get(key) {
        return Some(a.clone());
    }
    // Windows ARM64 can run x64 installer under emulation
    if key == "windows-aarch64" {
        if let Some(a) = manifest.platforms.get("windows-x86_64") {
            return Some(a.clone());
        }
    }
    None
}
