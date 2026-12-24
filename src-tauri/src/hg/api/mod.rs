// SPDX-License-Identifier: GPL-3.0-only
// Native Rust Hongguo App API client: episode list + play URL resolution + Spade URL decryption.

mod episodes;
mod play_url;
mod request;

pub use episodes::fetch_episode_list;
pub use play_url::fetch_play_url;
pub use request::is_valid_numeric_id;

use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::AtomicUsize;

pub(super) static BEST_DETAIL_HOST_IDX: AtomicUsize = AtomicUsize::new(0);
pub(super) static BEST_PLAY_HOST_IDX: AtomicUsize = AtomicUsize::new(0);

pub(super) const SPADE_CONSTANTS_HEX: &str = "4dd4c2e6b83162090e52b3c7a6733ba41cb2462b829ab58a196b39db57177524f49baf7f08e8d68d26a72e37c1a95a2f1f05a51892aef2949732b62a38aadd58";
pub(super) const VIDEO_UA: &str = "com.phoenix.read/71332 (Linux; U; Android 16; zh_CN; 25053RT47C; Build/BP2A.250605.031.A3; Cronet/TTNetVersion:04657795 2026-01-23 QuicVersion:c67e9834 2025-09-08)";
pub(super) const PLAYBACK_UA: &str = "com.phoenix.read/74332 (Linux; U; Android 16; zh_CN; 25053RT47C; Build/BP2A.250605.031.A3; Cronet/TTNetVersion:04657795 2026-01-23 QuicVersion:c67e9834 2025-09-08)";

pub(super) const DETAIL_EDGE_HOSTS: &[&str] = &[
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlinec.fqnovel.com",
    "api5-normal-hl.fqnovel.com",
    "api5-normal-lf.fqnovel.com",
    "api3-normal-hl.fqnovel.com",
    "api3-normal-lq.fqnovel.com",
];

pub(super) const PRELOAD_EDGE_HOSTS: &[&str] = &[
    "reading.snssdk.com",
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-hl.fqnovel.com",
    "api5-normal-lf.fqnovel.com",
];

pub(super) const PLAY_EDGE_HOSTS: &[&str] = &[
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlinec.fqnovel.com",
    "api5-normal-hl.fqnovel.com",
    "api5-normal-lf.fqnovel.com",
];


#[derive(Debug, Clone, Serialize)]
pub struct EpisodeItem {
    pub vid: String,
    pub vid_index: u32,
    pub title: String,
    pub duration: u64,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeriesEpisodes {
    pub ok: bool,
    pub series_id: String,
    pub series_title: String,
    pub cover: String,
    pub total: usize,
    pub episodes: Vec<EpisodeItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QualityOption {
    pub id: String,
    pub label: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct MediaVariant {
    pub url: String,
    pub content_key: Option<[u8; 16]>,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub user_agent: String,
}

#[derive(Debug, Clone)]
pub struct QualityTier {
    pub id: String,
    pub label: String,
    pub pixels: u32,
    pub primary: MediaVariant,
    pub variants: Vec<MediaVariant>,
}

#[derive(Debug, Clone)]
pub struct PlayInfo {
    pub tiers: Vec<QualityTier>,
}

impl PlayInfo {
    pub fn available_qualities(&self) -> Vec<QualityOption> {
        self.tiers
            .iter()
            .map(|t| QualityOption {
                id: t.id.clone(),
                label: t.label.clone(),
                codec: t.primary.codec.clone(),
                width: t.primary.width,
                height: t.primary.height,
            })
            .collect()
    }

    pub fn select_tier(&self, requested: &str) -> Option<&QualityTier> {
        if self.tiers.is_empty() {
            return None;
        }
        let norm = normalize_quality_id(requested);
        if norm == "auto" {
            return self.tiers.first();
        }
        if let Some(exact) = self.tiers.iter().find(|t| t.id == norm) {
            return Some(exact);
        }
        let target_px = quality_id_to_pixels(&norm);
        if target_px > 0 {
            if let Some(lower_or_eq) = self.tiers.iter().find(|t| t.pixels <= target_px) {
                return Some(lower_or_eq);
            }
            return self.tiers.last();
        }
        self.tiers.first()
    }

    pub fn best_pixels(&self) -> u32 {
        self.tiers.first().map(|t| t.pixels).unwrap_or(0)
    }

    fn merge_from(&mut self, other: PlayInfo) {
        for tier in other.tiers {
            if let Some(existing) = self.tiers.iter_mut().find(|t| t.id == tier.id) {
                let mut seen: HashSet<String> = existing
                    .variants
                    .iter()
                    .map(|v| format!("{}:{:?}", v.url, v.content_key))
                    .collect();
                for v in tier.variants {
                    let key = format!("{}:{:?}", v.url, v.content_key);
                    if seen.insert(key) {
                        existing.variants.push(v);
                    }
                }
            } else {
                self.tiers.push(tier);
            }
        }
        self.tiers.sort_by(|a, b| b.pixels.cmp(&a.pixels));
    }
}

pub fn normalize_quality_id(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "" | "auto" => "auto".to_string(),
        "1080" | "1080p" => "1080p".to_string(),
        "720" | "720p" => "720p".to_string(),
        "540" | "540p" => "540p".to_string(),
        "480" | "480p" => "480p".to_string(),
        "360" | "360p" => "360p".to_string(),
        _ => "auto".to_string(),
    }
}

pub(super) fn quality_id_to_pixels(id: &str) -> u32 {
    match id {
        "1080p" => 1080,
        "720p" => 720,
        "540p" => 540,
        "480p" => 480,
        "360p" => 360,
        _ => 0,
    }
}

pub(super) fn canonical_tier_from_pixels(pixels: u32) -> (&'static str, &'static str, u32) {
    if pixels >= 1000 {
        ("1080p", "1080P", 1080)
    } else if pixels >= 680 {
        ("720p", "720P", 720)
    } else if pixels >= 500 {
        ("540p", "540P", 540)
    } else if pixels >= 420 {
        ("480p", "480P", 480)
    } else if pixels > 0 {
        ("360p", "360P", 360)
    } else {
        ("720p", "高清", 720)
    }
}

