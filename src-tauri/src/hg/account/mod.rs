// SPDX-License-Identifier: GPL-3.0-only
// Cloud watch progress sync (/reading/bookapi/read_progress/{upload,list}/v1/)
// Ported from hongguo-drama/src/native/app-source.js (signedAccountRequest) & account-session.js.

mod client;
mod history;
mod reactions;
mod sign_v3;

#[cfg(test)]
mod tests;

pub use history::{
    delete_cloud_watch_history, fetch_cloud_progress_list, fetch_cloud_watch_history,
    upload_cloud_progress,
};
pub use reactions::{get_series_reaction_status, set_account_favorite, set_series_like};

use serde::Serialize;

pub(super) const ACCOUNT_HOSTS: &[&str] = &[
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlineb.fqnovel.com",
];
pub(super) const ACCOUNT_READ_HOSTS: &[&str] = &[
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinec.fqnovel.com",
];
pub(super) const ACCOUNT_LIKE_HOSTS: &[&str] = &[
    "api5-normal-lq.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlineb.fqnovel.com",
];
pub(super) const WEB_PASSPORT_INFO_URL: &str = "https://hongguoduanju.com/passport/account/info/v2/?aid=513755&passport_jssdk_version=3.4.10&passport_jssdk_type=normal&account_sdk_source=web&is_from_ttaccountsdk=1&language=zh";
pub(super) const WEB_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize)]
pub struct CloudProgress {
    pub series_id: String,
    pub vid: String,
    pub vid_index: u32,
    pub current_time: f64,
    pub duration: f64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CloudWatchHistoryItem {
    pub series_id: String,
    pub series_title: String,
    pub cover: String,
    pub vid: String,
    pub vid_index: u32,
    pub current_time: f64,
    pub duration: f64,
    pub updated_at: u64,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CloudWatchHistorySnapshot {
    pub signed_in: bool,
    pub items: Vec<CloudWatchHistoryItem>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteHistoryResult {
    pub ok: bool,
    pub signed_in: bool,
    pub confirmed: bool,
    pub deleted_ids: Vec<String>,
    pub remaining_ids: Vec<String>,
    pub items: Vec<CloudWatchHistoryItem>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountReactionStatus {
    pub signed_in: bool,
    pub series_id: String,
    pub liked: bool,
    pub favorited: bool,
    pub on_shelf: bool,
    pub folder_ids: Vec<String>,
    pub like_known: bool,
    pub favorite_known: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReactionActionResult {
    pub ok: bool,
    pub signed_in: bool,
    pub active: bool,
    pub confirmed: bool,
    pub error: Option<String>,
}


