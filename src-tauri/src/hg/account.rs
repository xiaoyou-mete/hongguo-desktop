// SPDX-License-Identifier: GPL-3.0-only
// Cloud watch progress sync (/reading/bookapi/read_progress/{upload,list}/v1/)
// Ported from hongguo-drama/src/native/app-source.js (signedAccountRequest) & account-session.js.

use super::device::{DeviceIdentity, DeviceManager};
use super::sm3::sm3;
use super::v5::encode_query;
use base64::{engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD}, Engine as _};
use md5::{Digest as _, Md5};
use rand::RngCore;
use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ACCOUNT_HOSTS: &[&str] = &[
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlineb.fqnovel.com",
];
const ACCOUNT_READ_HOSTS: &[&str] = &[
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlineb.fqnovel.com",
    "api5-normal-sinfonlinec.fqnovel.com",
];
const ACCOUNT_LIKE_HOSTS: &[&str] = &[
    "api5-normal-lq.fqnovel.com",
    "api5-normal-sinfonlinea.fqnovel.com",
    "api5-normal-sinfonlineb.fqnovel.com",
];
const WEB_PASSPORT_INFO_URL: &str = "https://hongguoduanju.com/passport/account/info/v2/?aid=513755&passport_jssdk_version=3.4.10&passport_jssdk_type=normal&account_sdk_source=web&is_from_ttaccountsdk=1&language=zh";
const WEB_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

const SBOX_B64: &str = concat!(
    "+n0Ia5xZs0sEXznQOEqRmQBnpiCf9U2Ccybu3xhmgzOAAxn72f6uqqmwUsYL83kl",
    "Tni0NqxdGieeiNu9PGPsSRXBMB/cuFbUbM3KCUPINaPvHvSW0vwOcnuUhNHqRVpi",
    "Aj/TEoE0K91+5ijypUYTATsh9mE3KSoN7Yyvv51cuyR2D3XkU4nhmI2xmmVwT1RM",
    "WKtub4sjxAcRDLrPoKSO2AU9FLLadMPX577Wf95IFj6FkKFVt3dCIsmGUC4X+WQx",
    "LJvxbRxEaOPpqJOXyzJX6+Vxaq3AzMfF/WAdoi1Hp+JRaV56zgpBtpWP97mH4DoG",
    "EIq1+FvV8LyS/3wvwugbQOwb2r26mJEMsiuDQTRn+wrYdrVGBVlhI3WQhyrjUBVM",
    "rLF5667llUcEaPCGPVGLD8qO5LlO8hKCvA7V9+8oJc9bXelqVQLhM76T5/WtnT45",
    "JKji+hdX0HoNCDDWuKON/QeaxB5uImSX0h2wv0VmP2zd2yeApxHcpsVS+MC2yFwA",
    "c2B7oBkTqsk1SEvTpM2fmfMQREBUfin0Bh+iq6EvPPavhWI2IX9e3yAas7Tm/3KE",
    "j2UmlFp36kN4x0rMLBRrxuh0U/zUHM4xcAMYjJY4MonxOl/X+alpt2M3WMI7w3HL",
    "npIBigtNiJu7T21v4P6lSd5WFgntnMEt7oF92XzRLkJbTcGmXepE/UVOG6E/0Ynh",
    "fS+q26utWcuxzpooyeD2cDlK1/8w9d28VzsRjbLuALbmGlp8+d7EzS6Au7lMpZ+E",
    "CMZvQmzwJ+eLOpxR+2chdUExp8ogQyq3v9l68rX4jCwjg0+PYKAEEzcU4wHFY2Zc",
    "dIHfWL1okD3SszT0GZMyKdZJrg1L2AeerB4tC0C4crp2EHGo5FYdSP7lwkeR2ocm",
    "nR+Ia8CYviUJlzOjhRZef9xuVOn3qcjow3fQgivsAmKKkg4+sA8F8/GWeDiGNhg8",
    "JM8KtFPMYWWkx5TVFX5t73kiNRJqjlIGVXtGZFCV4gzt0xcDopuZ6xz8r9Rzafpf",
    "9ywev8jh8592gHFIqpStZPuJxmDDMrNN0uBE3V+oscdoIzTJbRJ/t+sVvqnReJOg",
    "DJKk10fjisJwqyZBmnmn2BSFj8BvVtCMEbkuPOKdzw7eA11GPs04Qw8zWtkaZWwi",
    "O/wwpojqN6K0jY5RnNZA7vn4hPSul+nKCkVnVwQvg1zVxcSCtqORmB9KrJaBbssb",
    "CQivGJVJfVTt+hYxOtq4ZvWl8f4QAQZ0zGPffCgl9s6yT4vlvIdpu4YhBwA25wtQ",
    "WZsc6GJYGWHyvSdeuh3mmUI9DSq13Fsp8C1MU3tqc04/df9LoTUXVXI5INOw/e8C",
    "7Hd+5CvbkMEFnnrUUmskEw=="
);

const TT02: [u32; 64] = [
    0xebb6_4faf, 0x07aa_dcc2, 0xcf31_87bf, 0xe011_38ff, 0x6d0b_fcff, 0x5a30_a3be, 0xb41a_d638,
    0x3418_0eb8, 0xf233_eb6f, 0xb1a5_84cc, 0xccc3_0dc7, 0x47d1_db51, 0xd556_53de, 0x70a8_4fa1,
    0x5747_3c12, 0xf76f_0288, 0x2c07_7f0a, 0xda0d_cad0, 0xfbb8_6f6c, 0xfdc4_cf00, 0x688a_020d,
    0xe676_c6a6, 0x8cd6_338b, 0x1a3c_8d0e, 0xcce8_b06b, 0x6ad0_ed0b, 0xa052_2717, 0xdc71_ac83,
    0x2285_db71, 0xd5b4_dda6, 0x736f_8650, 0x6560_306c, 0x617c_e2a6, 0xe423_417e, 0x0a40_e143,
    0x544e_4032, 0x88df_fb2a, 0x716c_1ae0, 0x4c46_7a88, 0x05b2_3bb3, 0xe1d0_b866, 0xbaa3_dcb8,
    0xae33_74d3, 0xc338_1a50, 0x1702_f75b, 0xfe6d_a368, 0xf0b4_cf48, 0x4e0f_fbb8, 0x72aa_d10d,
    0x26c5_3a3d, 0xf2bc_e0f6, 0xb455_7581, 0x4a25_7fdd, 0x8c31_82a2, 0xab0b_3b86, 0x3d5d_fb14,
    0x4f10_3634, 0xd37b_52d7, 0x444e_ff16, 0xeb0a_33d1, 0x6ca8_6f6e, 0x0028_4ba7, 0x0838_7cfa,
    0x5fb3_7586,
];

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

#[derive(Debug, Clone)]
struct AccountHttpError {
    message: String,
    status: Option<u16>,
}

impl AccountHttpError {
    fn msg(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status: None,
        }
    }

    fn http(status: u16) -> Self {
        Self {
            message: format!("HTTP {status}"),
            status: Some(status),
        }
    }

    fn is_retryable(&self) -> bool {
        matches!(self.status, Some(429 | 502 | 503 | 504))
            || self.message.contains("timed out")
            || self.message.contains("TIMEOUT")
    }
}

#[derive(Debug, Clone)]
struct FolderMembership {
    folder_id: String,
    item_id: String,
    content_type: u32,
    book_type: u32,
}

#[derive(Debug, Clone)]
struct FavoriteEntry {
    series_id: String,
    item_id: String,
    on_shelf: bool,
    folder_ids: Vec<String>,
    memberships: Vec<FolderMembership>,
}

#[derive(Debug, Clone)]
struct FavoritesSnapshot {
    entries: Vec<FavoriteEntry>,
    shelf_ok: bool,
    complete: bool,
    warning: Option<String>,
}

fn sbox_v3() -> &'static [u8] {
    static SBOX: OnceLock<Vec<u8>> = OnceLock::new();
    SBOX.get_or_init(|| BASE64.decode(SBOX_B64.as_bytes()).expect("valid sbox b64"))
}

fn proc_nonce() -> &'static str {
    static NONCE: OnceLock<String> = OnceLock::new();
    NONCE.get_or_init(|| {
        let mut bytes = [0u8; 18];
        rand::thread_rng().fill_bytes(&mut bytes);
        URL_SAFE_NO_PAD.encode(bytes)
    })
}

fn proc_started_ms() -> i64 {
    static STARTED: OnceLock<i64> = OnceLock::new();
    *STARTED.get_or_init(|| now_ms() as i64)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1_700_000_000_000)
}

fn rand_u32() -> u32 {
    let mut b = [0u8; 4];
    rand::thread_rng().fill_bytes(&mut b);
    u32::from_le_bytes(b)
}

fn md5_bytes(data: &[u8]) -> [u8; 16] {
    let d = Md5::digest(data);
    let mut out = [0u8; 16];
    out.copy_from_slice(&d);
    out
}

fn write_varint(out: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        out.push(((n & 127) as u8) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

enum PField<'a> {
    Sint(u64, i64),
    Bytes(u64, &'a [u8]),
    Float(u64, f32),
}

fn encode_proto(fields: &[PField<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for f in fields {
        match *f {
            PField::Sint(tag, val) => {
                write_varint(&mut out, tag << 3);
                let zz = if val < 0 {
                    ((-val as u64) * 2) - 1
                } else {
                    (val as u64) * 2
                };
                write_varint(&mut out, zz);
            }
            PField::Bytes(tag, bytes) => {
                if !bytes.is_empty() {
                    write_varint(&mut out, (tag << 3) | 2);
                    write_varint(&mut out, bytes.len() as u64);
                    out.extend_from_slice(bytes);
                }
            }
            PField::Float(tag, val) => {
                write_varint(&mut out, (tag << 3) | 5);
                out.extend_from_slice(&val.to_le_bytes());
            }
        }
    }
    out
}

fn get_iv(initial: u32, data: &[u8]) -> u32 {
    let mut v = initial;
    for (i, &b) in data.iter().enumerate() {
        if (i & 1) == 0 {
            v = (v >> 4) ^ v ^ (v << 6) ^ (b as u32);
        } else {
            v = !((v >> 7) ^ v ^ ((b as u32) | (v << 12)));
        }
    }
    v
}

fn sum_md5(data: &[u8]) -> u32 {
    let mut check: u32 = 0x2022_0420;
    for i in 0..12 {
        let temp = if (i & 1) == 0 {
            (check >> 3) ^ check
        } else {
            (check >> 5) ^ check
        };
        check = if (i & 1) == 0 {
            ((data[i] as u32) ^ (check << 7)) ^ temp
        } else {
            (!((data[i] as u32) | (check << 11))) ^ temp
        };
    }
    (check | 4) ^ 0x0100_0000
}

fn branch_of(query: &str, body_md5: &[u8; 16], khronos: u32) -> u32 {
    let q = sm3(query.as_bytes());
    let iv = get_iv(get_iv(get_iv(0x2023_0928, &q), body_md5), &khronos.to_le_bytes());
    let low = iv & 15;
    low - (((low * 171) >> 9) * 3)
}

fn hash_f13_branch0(query_sm3: &[u8; 32], body_md5: &[u8; 16], khronos: u32) -> [u8; 20] {
    let ts_bytes = khronos.to_le_bytes();
    let iv = get_iv(get_iv(get_iv(0x2023_0928, query_sm3), body_md5), &ts_bytes);
    let low = iv & 15;
    let iv_v0 = ((low * 171) >> 9) as usize;
    let iv_v1_list: [u32; 6] = [
        0xc4a7_8580,
        0xb3c0_fd39,
        0xc58c_5686,
        0xc9aa_3ba7,
        0xf5a7_adf2,
        0x963c_2ed1,
    ];
    let iv_v1 = iv_v1_list[iv_v0];
    let count_v1 = iv_v1.wrapping_add(khronos).wrapping_add(1) & 255;
    let count_v2 = iv_v1.wrapping_add(khronos);
    let mut tt = [0u32; 64];
    for i in 0..64 {
        tt[i] = TT02[i].rotate_right(count_v1 & 31);
    }
    let n0 = count_v2.wrapping_add(2) & 7;
    let pad = [0xfau32, 0x45, 0x61, 0xd7].map(|v| (((v | (v << 8)) >> n0) & 255) as u8);
    let mut data = Vec::with_capacity(64);
    data.extend_from_slice(query_sm3);
    data.extend_from_slice(body_md5);
    data.extend_from_slice(&ts_bytes);
    data.extend_from_slice(&pad);
    data.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0x01, 0xa0]);

    let mut di = Vec::with_capacity(128);
    for chunk in data.chunks_exact(4) {
        di.push(u32::from_be_bytes(chunk.try_into().unwrap()));
    }
    let mut di0 = di[0];
    for i in 0..112 {
        let di1 = di[i + 1];
        let di14 = di[i + 14];
        let r1 = di1.rotate_left(14) ^ di1.rotate_left(25) ^ (di1 >> 3);
        let r2 = di14.rotate_left(13) ^ di14.rotate_left(15) ^ (di14 >> 10);
        di.push(di0.wrapping_add(di[i + 9]).wrapping_add(r1).wrapping_add(r2));
        di0 = di1;
    }

    let init: [u32; 8] = [
        0x7aba_4fc8,
        0x6716_6507,
        0x6403_fa00,
        0x340f_512f,
        984_304_912,
        3_005_047_866,
        2_874_125_293,
        2_152_413_264,
    ]
    .map(|v: u32| v.rotate_right(count_v2 & 31));
    let chosen: [usize; 11] = [
        [101, 5, 7, 6, 3, 2, 1, 0, 5, 4, 3],
        [96, 0, 6, 7, 5, 3, 2, 1, 5, 4, 4],
        [96, 7, 6, 2, 1, 4, 0, 5, 4, 3, 5],
        [99, 3, 6, 2, 4, 5, 1, 0, 0, 7, 6],
        [96, 0, 5, 6, 7, 3, 1, 2, 5, 4, 4],
        [100, 2, 0, 3, 5, 4, 6, 7, 2, 1, 5],
    ][iv_v0];

    let mut d = init;
    for i in 0..chosen[0] {
        let base = iv_v1.wrapping_add(i as u32);
        let n0v = di[(base & 127) as usize];
        let n1 = ((d[chosen[3]] ^ d[chosen[4]]) & d[chosen[1]]) ^ d[chosen[3]];
        let n2 = d[chosen[1]].rotate_left(26) ^ d[chosen[1]].rotate_left(21) ^ d[chosen[1]].rotate_left(7);
        let n4 = n0v
            .wrapping_add(n1)
            .wrapping_add(n2)
            .wrapping_add(tt[(base & 63) as usize])
            .wrapping_add(d[chosen[5]]);
        let n5 = d[chosen[2]].rotate_left(30) ^ d[chosen[2]].rotate_left(19) ^ d[chosen[2]].rotate_left(10);
        let n6 = (d[chosen[2]] & d[chosen[6]]) | ((d[chosen[2]] | d[chosen[6]]) & d[chosen[7]]);
        let n7 = n5.wrapping_add(n6);
        let old = d[chosen[9]];
        d.rotate_right(1);
        d[chosen[10]] = n7.wrapping_add(n4);
        d[chosen[8]] = old.wrapping_add(n4);
    }

    let mut ret = [0u8; 32];
    for i in 0..8 {
        ret[i * 4..i * 4 + 4].copy_from_slice(&d[i].wrapping_add(init[i]).to_be_bytes());
    }
    let mut folded = [0u8; 16];
    for i in 0..16 {
        folded[i] = ret[i] ^ ret[i + 16];
    }
    let mut out = [0u8; 20];
    out[..16].copy_from_slice(&folded);
    out[16..20].copy_from_slice(&sum_md5(&folded).to_le_bytes());
    out
}

fn x_gorgon(query: &str, body: Option<&[u8]>, ts: u32, random: u16) -> String {
    let mut input = Vec::with_capacity(20);
    input.extend_from_slice(&md5_bytes(query.as_bytes())[..4]);
    if let Some(b) = body {
        input.extend_from_slice(&md5_bytes(b)[..4]);
    } else {
        input.extend_from_slice(&[0u8; 4]);
    }
    input.extend_from_slice(&[0u8; 4]);
    input.extend_from_slice(&67_503_104u32.to_le_bytes());
    input.extend_from_slice(&ts.to_be_bytes());

    let key = [
        0x4a,
        0x40,
        0x16,
        ((random >> 8) & 255) as u8,
        0x47,
        0x6c,
        0x01,
        (random & 255) as u8,
    ];
    let mut s = [0u8; 256];
    for i in 0..256 {
        s[i] = i as u8;
    }
    let mut j: usize = 0;
    for i in 0..256 {
        j = (j + s[i] as usize + key[i % key.len()] as usize) & 255;
        s[i] = s[j];
    }
    let mut ii: usize = 0;
    j = 0;
    let mut out = Vec::with_capacity(input.len());
    for &val in &input {
        ii += 1;
        let x = s[ii];
        j = (j + x as usize) & 255;
        let y = s[j];
        s[ii] = y;
        out.push(val ^ s[((y as usize) + (y as usize)) & 255]);
    }
    for i in 0..out.len() {
        let swapped = out[i].rotate_left(4);
        let next = if i + 1 < out.len() { out[i + 1] } else { out[0] };
        out[i] = !((next ^ swapped).reverse_bits() ^ 20);
    }

    let mut final_bytes = Vec::with_capacity(6 + out.len());
    final_bytes.extend_from_slice(&[0x84, 0x04, (random & 255) as u8, ((random >> 8) & 255) as u8, 0x40, 0x01]);
    final_bytes.extend_from_slice(&out);
    hex::encode(final_bytes)
}

fn helios_v3(khronos: u32) -> String {
    let nonce = rand_u32().to_le_bytes();
    let mut md5_in = Vec::with_capacity(8);
    md5_in.extend_from_slice(&nonce);
    md5_in.extend_from_slice(b"8662");
    let digest_hex = hex::encode(md5_bytes(&md5_in));
    let ascii = digest_hex.as_bytes();
    let mut words = VecDeque::from([
        u64::from_le_bytes(ascii[0..8].try_into().unwrap()),
        u64::from_le_bytes(ascii[8..16].try_into().unwrap()),
        u64::from_le_bytes(ascii[16..24].try_into().unwrap()),
        u64::from_le_bytes(ascii[24..32].try_into().unwrap()),
    ]);
    let mut table = Vec::with_capacity(35);
    table.push(words[0]);
    let mut b0 = words.pop_front().unwrap();
    let mut b8 = words.pop_front().unwrap();
    for i in 0..34u64 {
        let mut x8 = b8.rotate_right(8).wrapping_add(b0) ^ i;
        words.push_back(x8);
        x8 ^= b0.rotate_right(61);
        table.push(x8);
        b0 = x8;
        b8 = words.pop_front().unwrap();
    }
    let text = format!("{khronos}-1588093228-8662");
    let pad_len = 16 - (text.len() % 16);
    let mut data = Vec::with_capacity(text.len() + pad_len);
    data.extend_from_slice(text.as_bytes());
    data.resize(text.len() + pad_len, pad_len as u8);
    let mut out = Vec::with_capacity(4 + data.len());
    out.extend_from_slice(&nonce);
    for chunk in data.chunks_exact(16) {
        let mut a = u64::from_le_bytes(chunk[0..8].try_into().unwrap());
        let mut b = u64::from_le_bytes(chunk[8..16].try_into().unwrap());
        for i in 0..34 {
            b = table[i] ^ a.wrapping_add(b.rotate_right(8));
            a = b ^ a.rotate_right(61);
        }
        out.extend_from_slice(&a.to_le_bytes());
        out.extend_from_slice(&b.to_le_bytes());
    }
    BASE64.encode(out)
}

fn xmxor_v3(data: &[u8], key: &[u8; 32]) -> Vec<u8> {
    let n = data.len();
    let mut encoded = vec![0u8; n];
    for i in 0..n {
        let at = (i * 4) & 28;
        let d0 = key[at];
        let d1 = key[at + 1];
        let d2 = data[i].rotate_left(4).wrapping_add(d0);
        let d2 = (!d2) ^ d1;
        let d2 = d2.rotate_left(3).wrapping_add(d1) ^ d0;
        encoded[n - i - 1] = !d2;
    }
    let last = encoded[n - 1] ^ encoded[n - 2];
    let first = encoded[0];
    encoded[0] = (!last).wrapping_add(first);
    encoded[1] = (encoded[0] ^ encoded[n - 1] ^ 254).wrapping_add(encoded[1]);
    encoded[2] = encoded[2].wrapping_add(last.wrapping_sub(first) ^ encoded[1].rotate_left(3) ^ 2);
    for i in 0..n - 4 {
        let temp = encoded[i + 2].rotate_left(3) ^ encoded[i + 1] ^ ((i + 3) as u8);
        encoded[i + 3] = (!temp).wrapping_add(encoded[i + 3]);
    }
    encoded[n - 1] ^= encoded[n - 2];
    let mut sum: u8 = 0;
    for &b in &encoded[1..] {
        sum = sum.wrapping_add(b);
    }
    encoded[0] = (encoded[0] ^ encoded[1]).wrapping_add(sum);
    encoded
}

struct AesV3 {
    sbox: [u8; 256],
    con2: [usize; 4],
    order: [usize; 16],
    keys: [[u8; 4]; 12],
}

impl AesV3 {
    fn new(key: &[u8; 16], khronos: u32) -> Self {
        let ws = (khronos & 3) as usize;
        let all = sbox_v3();
        let mut sbox = [0u8; 256];
        sbox.copy_from_slice(&all[ws * 256..(ws + 1) * 256]);
        let con2 = [[1, 0, 2, 3], [2, 0, 3, 1], [0, 1, 3, 2], [1, 0, 2, 3]][ws];
        let order = [
            [0, 9, 14, 11, 4, 13, 2, 7, 8, 1, 6, 15, 12, 5, 10, 3],
            [0, 9, 14, 15, 4, 13, 2, 7, 8, 1, 6, 3, 12, 5, 10, 11],
            [0, 9, 14, 7, 4, 13, 2, 11, 8, 1, 6, 3, 12, 5, 10, 15],
            [0, 9, 14, 11, 4, 13, 2, 7, 8, 1, 6, 15, 12, 5, 10, 3],
        ][ws];
        let init: u32 = [0xca02_5ddc, 0x823d_c546, 0xc942_0583, 0xc298_225f][ws];
        let init_le = init.to_le_bytes();
        let mut expanded = [0u8; 48];
        for i in 0..16 {
            expanded[i] = init_le[i & 3] ^ key[i];
        }
        let mut rounds: u32 = 8;
        for i in 4..12 {
            let at = 4 * (i - 1);
            let mut a = expanded[at];
            let mut b = expanded[at + 1];
            let mut c = expanded[at + 2];
            let mut d = expanded[at + 3];
            if (i & 3) == 0 {
                let t = ((init >> (rounds & 24)) as u8) ^ sbox[b as usize];
                b = sbox[c as usize];
                c = sbox[d as usize];
                d = sbox[a as usize];
                a = t;
            }
            rounds += 2;
            expanded[at + 4] = a ^ expanded[at - 12];
            expanded[at + 5] = b ^ expanded[at - 11];
            expanded[at + 6] = c ^ expanded[at - 10];
            expanded[at + 7] = d ^ expanded[at - 9];
        }
        let mut keys = [[0u8; 4]; 12];
        for i in 0..12 {
            keys[i].copy_from_slice(&expanded[i * 4..i * 4 + 4]);
        }
        Self { sbox, con2, order, keys }
    }

    fn block(&self, value: [u8; 16]) -> [u8; 16] {
        let mut rows = [[0u8; 4]; 4];
        for i in 0..4 {
            rows[i].copy_from_slice(&value[i * 4..i * 4 + 4]);
        }
        let add_con = |rows: &mut [[u8; 4]; 4], offset: usize| {
            for i in 0..4 {
                for j in 0..4 {
                    rows[i][j] ^= self.keys[offset + i][self.con2[j]];
                }
            }
        };
        add_con(&mut rows, 0);
        for round in 1..=2 {
            let mut subbed = [[0u8; 4]; 4];
            for i in 0..4 {
                for j in 0..4 {
                    subbed[i][j] = self.sbox[rows[i][j] as usize];
                }
            }
            let mut flat = [0u8; 16];
            for i in 0..4 {
                flat[i * 4..i * 4 + 4].copy_from_slice(&subbed[self.con2[i]]);
            }
            for i in 0..4 {
                for j in 0..4 {
                    rows[i][j] = flat[self.order[i * 4 + j]];
                }
            }
            if round == 1 {
                for i in 0..4 {
                    let prev = rows[i];
                    for j in 0..4 {
                        rows[i][j] = prev[self.con2[j]];
                    }
                }
                let xt = |x: u8| -> u8 { (x << 1) ^ if (x & 128) != 0 { 0x1b } else { 0 } };
                for i in 0..4 {
                    let t = rows[0][i] ^ rows[1][i] ^ rows[2][i] ^ rows[3][i];
                    let u = rows[0][i];
                    rows[0][i] ^= t ^ xt(rows[0][i] ^ rows[1][i]);
                    rows[1][i] ^= t ^ xt(rows[1][i] ^ rows[2][i]);
                    rows[2][i] ^= t ^ xt(rows[2][i] ^ rows[3][i]);
                    rows[3][i] ^= t ^ xt(rows[3][i] ^ u);
                }
            }
            add_con(&mut rows, round * 4);
        }
        for i in 0..4 {
            for j in 0..4 {
                rows[i][j] ^= self.keys[4 + i][j];
            }
        }
        let mut out = [0u8; 16];
        for i in 0..4 {
            out[i * 4..i * 4 + 4].copy_from_slice(&rows[i]);
        }
        out
    }

    fn encrypt(&self, source: &[u8], iv: &[u8; 16]) -> Vec<u8> {
        let mut plaintext = [0u8; 32];
        for i in 0..31 {
            let at = i * 8;
            let n0 = (source[at] >> 4) & 2;
            let n1 = n0 | (source[at + 1] & 64);
            let n2 = n1 | ((source[at + 2] >> 2) & 1);
            let n3 = n2 | ((source[at + 3] << 3) & 128);
            let n4 = n3 | ((source[at + 4] >> 1) & 4);
            let n5 = n4 | ((source[at + 5] << 3) & 16);
            let n6 = n5 | ((source[at + 6] << 5) & 32);
            plaintext[i] = n6 | ((source[at + 7] >> 4) & 8);
        }
        plaintext[31] = 1;
        let mut x0 = [0u8; 16];
        for i in 0..16 {
            x0[i] = plaintext[i] ^ iv[i];
        }
        let first = self.block(x0);
        let mut x1 = [0u8; 16];
        for i in 0..16 {
            x1[i] = plaintext[16 + i] ^ first[i];
        }
        let second = self.block(x1);
        let mut key = [0u8; 32];
        key[..16].copy_from_slice(&first);
        key[16..].copy_from_slice(&second);

        let mut out = Vec::with_capacity(1 + source.len());
        out.push(key[31]);
        out.extend_from_slice(source);
        for i in 0..31 {
            let at = 1 + i * 8;
            let k = key[i];
            out[at] = (out[at] & 0xdf) | ((k << 4) & 32);
            out[at + 1] = (out[at + 1] & 0xbf) | (k & 64);
            out[at + 2] = (out[at + 2] & 0xfb) | ((k << 2) & 4);
            out[at + 3] = (out[at + 3] & 0xef) | ((k >> 3) & 16);
            out[at + 4] = (out[at + 4] & 0xf7) | ((k.wrapping_add(k)) & 8);
            out[at + 5] = (out[at + 5] & 0xfd) | ((k >> 3) & 2);
            out[at + 6] = (out[at + 6] & 0xfe) | ((k >> 5) & 1);
            out[at + 7] = (out[at + 7] & 0x7f) | ((k << 4) & 128);
        }
        out
    }
}

fn build_medusa_v3(query: &str, body: Option<&[u8]>, khronos: u32, identity: &DeviceIdentity, version_name: &str) -> String {
    let body_md5 = match body {
        Some(b) => md5_bytes(b),
        None => [0u8; 16],
    };
    let query_sm3 = sm3(query.as_bytes());
    let f13 = hash_f13_branch0(&query_sm3, &body_md5, khronos);

    let p = &identity.profile;
    let started = proc_started_ms();
    let device_proto = encode_proto(&[
        PField::Sint(1, 1),
        PField::Sint(2, 2),
        PField::Bytes(3, b"8662"),
        PField::Bytes(4, identity.device_id.as_bytes()),
        PField::Bytes(5, proc_nonce().as_bytes()),
        PField::Bytes(6, b"!noperm!"),
        PField::Sint(7, -888_888),
        PField::Sint(8, -888_888),
        PField::Sint(9, 3),
        PField::Sint(10, -888_888),
        PField::Bytes(11, b"!notset!"),
        PField::Bytes(12, b"Asia/Shanghai,8"),
        PField::Bytes(13, b"zh_CN"),
        PField::Sint(14, 4),
        PField::Float(16, 0.0),
        PField::Float(17, 0.0),
        PField::Float(18, 0.0),
        PField::Float(19, 0.0),
        PField::Float(20, 0.0),
        PField::Float(21, 0.0),
        PField::Bytes(22, p.os_version.as_bytes()),
        PField::Sint(23, 41),
        PField::Sint(24, p.os_api as i64),
        PField::Sint(25, started),
        PField::Sint(26, started),
        PField::Sint(27, started),
        PField::Sint(28, started),
        PField::Sint(29, -1),
        PField::Bytes(30, p.device_model.as_bytes()),
        PField::Bytes(31, p.device_brand.as_bytes()),
        PField::Bytes(32, p.device_model.as_bytes()),
        PField::Bytes(33, p.device_model.as_bytes()),
        PField::Bytes(34, p.device_manufacturer.as_bytes()),
        PField::Bytes(35, p.device_brand.as_bytes()),
        PField::Bytes(36, p.device_brand.as_bytes()),
        PField::Sint(38, 31),
    ]);

    let env_launch = 100 + (rand_u32() % 21) as i64;
    let env_pid = 10_001 + (rand_u32() % 2000) as i64;
    let env_time = encode_proto(&[
        PField::Sint(1, khronos as i64),
        PField::Sint(2, -2),
        PField::Sint(4, 200),
    ]);
    let env = encode_proto(&[
        PField::Sint(1, env_launch),
        PField::Sint(2, 146_331_399),
        PField::Sint(3, 146_331_396),
        PField::Sint(5, 7),
        PField::Bytes(6, b"v04.06.04.03-bugfix"),
        PField::Sint(7, env_pid),
        PField::Bytes(12, &device_proto),
        PField::Bytes(13, &env_time),
        PField::Bytes(14, version_name.as_bytes()),
    ]);
    let nested = encode_proto(&[
        PField::Sint(1, 111),
        PField::Sint(2, 10),
        PField::Sint(3, 694_367),
        PField::Sint(5, 586_952_199),
    ]);

    let mut qh_in = Vec::with_capacity(query.len() + 20);
    qh_in.extend_from_slice(query.as_bytes());
    qh_in.extend_from_slice(&body_md5);
    qh_in.extend_from_slice(b"none");
    let query_hash = sm3(&qh_in);

    let magic_v3 = hex::decode("f7e85ffad7d7dc3bd62ac87057cf6118").unwrap();
    let flags_v3 = [0x40, 0x01, 0, 0, 0, 0, 0, 0];
    let message = encode_proto(&[
        PField::Bytes(1, &magic_v3),
        PField::Sint(2, 3),
        PField::Sint(3, rand_u32() as i64),
        PField::Bytes(4, b"8662"),
        PField::Bytes(5, identity.device_id.as_bytes()),
        PField::Bytes(6, b"1588093228"),
        PField::Bytes(7, version_name.as_bytes()),
        PField::Bytes(8, b"v04.06.04-ml-android"),
        PField::Sint(9, 67_503_104),
        PField::Bytes(10, &flags_v3),
        PField::Sint(12, khronos as i64),
        PField::Bytes(13, &f13),
        PField::Bytes(14, &query_sm3[..6]),
        PField::Bytes(15, &nested),
        PField::Bytes(16, proc_nonce().as_bytes()),
        PField::Sint(17, khronos as i64),
        PField::Bytes(19, &query_hash),
        PField::Bytes(20, b"none"),
        PField::Sint(21, 312),
        PField::Bytes(23, &env),
        PField::Bytes(
            24,
            br#"{"cmr":16777216,"cmr2":16777216,"un_h":1879194040,"vpn":0,"kd":0,"fkd":3672518972,"pd":-1872573247,"dyn":"","do":0,"tk":true}"#,
        ),
    ]);

    let random = rand_u32();
    let sign_key = hex::decode("8ebdfa3806ecc5cee79423e6029ed82540bc2218bb7eaef71cb691f7aa8aa2f5").unwrap();
    let mut kh_in = Vec::with_capacity(68);
    kh_in.extend_from_slice(&sign_key);
    kh_in.extend_from_slice(&random.to_le_bytes());
    kh_in.extend_from_slice(&sign_key);
    let hash = sm3(&kh_in);
    let d1 = (random >> 16) & 255;
    let d2 = !(((d1 << 11) | (random >> 24)) ^ (d1 >> 5) ^ d1);
    let seed = d2.to_le_bytes();

    let xored = xmxor_v3(&message, &hash);
    let mut transformed = Vec::with_capacity(8 + xored.len());
    transformed.extend_from_slice(&flags_v3);
    transformed.extend_from_slice(&xored);
    transformed.reverse();
    for i in 0..transformed.len() {
        transformed[i] ^= seed[(!i) & 3];
    }

    let check = (((query_sm3[0] as u32) & 63) << 14) | 0x1800_0001 | (((f13[0] as u32) & 63) << 8);
    let mut packed = Vec::with_capacity(11 + transformed.len());
    packed.push(0x35);
    packed.extend_from_slice(&rand_u32().to_le_bytes());
    packed.extend_from_slice(&check.to_le_bytes());
    packed.extend_from_slice(&transformed);
    packed.push((random >> 16) as u8);
    packed.push((random >> 24) as u8);

    let aes_key: [u8; 16] = hex::decode("f1593376766ea98d34f31b057a9d5be4").unwrap().try_into().unwrap();
    let aes_iv: [u8; 16] = hex::decode("1fe109a4125283f418de9e051a969e12").unwrap().try_into().unwrap();
    let encrypted = AesV3::new(&aes_key, khronos).encrypt(&packed, &aes_iv);

    let version_bytes = hex::decode("03000000f7e85ffad7d7dc3bd62ac87057cf6118").unwrap();
    let mut prefix = [0u8; 20];
    for i in (0..20).step_by(4) {
        let word = u32::from_le_bytes(version_bytes[i..i + 4].try_into().unwrap()) ^ khronos;
        prefix[i..i + 4].copy_from_slice(&word.to_le_bytes());
    }

    let mut out = Vec::with_capacity(24 + encrypted.len());
    out.extend_from_slice(&prefix);
    out.push((random & 255) as u8);
    out.push(((random >> 8) & 255) as u8);
    out.push(0);
    out.push(1);
    out.extend_from_slice(&encrypted);
    BASE64.encode(out)
}

fn extract_csrf_token(cookie: &str) -> Option<String> {
    for part in cookie.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("passport_csrf_token=") {
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn is_valid_numeric_id(value: &str, min_len: usize, max_len: usize) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= min_len
        && bytes.len() <= max_len
        && bytes[0] != b'0'
        && bytes.iter().all(|b| b.is_ascii_digit())
}

fn value_to_id_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(i) = n.as_i64() {
                i.to_string()
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

fn pick_id_field(obj: &Value, keys: &[&str], min_len: usize) -> String {
    for &key in keys {
        let candidate = value_to_id_string(obj.get(key));
        if is_valid_numeric_id(&candidate, min_len, 30) {
            return candidate;
        }
    }
    String::new()
}

fn pick_positive_u32(obj: &Value, keys: &[&str]) -> u32 {
    for &key in keys {
        if let Some(v) = obj.get(key) {
            if let Some(u) = v.as_u64() {
                if u > 0 {
                    return u.min(u32::MAX as u64) as u32;
                }
            } else if let Some(s) = v.as_str() {
                if let Ok(u) = s.trim().parse::<u64>() {
                    if u > 0 {
                        return u.min(u32::MAX as u64) as u32;
                    }
                }
            }
        }
    }
    0
}

fn check_account_payload_ok(json: &Value, api_path: &str) -> Result<(), String> {
    if !json.is_object() {
        return Err("红果账号接口返回格式异常".to_string());
    }
    let data_err_code = json
        .get("data")
        .and_then(|d| d.get("error_code"))
        .filter(|v| !v.is_null())
        .map(|v| value_to_id_string(Some(v)))
        .filter(|s| !s.is_empty() && s != "0");
    if let Some(code) = data_err_code {
        eprintln!("[CloudSync] {api_path} rejected data.error_code={code} body={}", json_preview(json));
        return Err(format!("云端返回错误 (code={code})"));
    }
    let raw_top_code = json
        .get("code")
        .or_else(|| json.get("Code"))
        .or_else(|| json.get("error_code"))
        .filter(|v| !v.is_null())
        .map(|v| value_to_id_string(Some(v)))
        .filter(|s| !s.is_empty());
    if let Some(ref code) = raw_top_code {
        if code != "0" {
            eprintln!("[CloudSync] {api_path} rejected code={code} body={}", json_preview(json));
            let msg = json
                .get("data")
                .and_then(|d| d.get("description"))
                .or_else(|| json.get("message"))
                .or_else(|| json.get("msg"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            return Err(match msg {
                Some(m) => m.chars().take(120).collect(),
                None => format!("云端返回错误 (code={code})"),
            });
        }
        // Explicitly code == 0 (e.g. /novel/articleapi/do_action/v1/ returns message="请求成功").
        return Ok(());
    }
    if let Some(msg) = json.get("message").and_then(|v| v.as_str()) {
        let trimmed = msg.trim();
        let is_ok_msg = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("success")
            || trimmed.eq_ignore_ascii_case("ok")
            || trimmed == "请求成功"
            || trimmed == "操作成功";
        if !is_ok_msg {
            let desc = json
                .get("data")
                .and_then(|d| d.get("description"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(trimmed);
            eprintln!("[CloudSync] {api_path} rejected message={desc} body={}", json_preview(json));
            return Err(desc.chars().take(120).collect());
        }
    }
    Ok(())
}

fn json_preview(value: &Value) -> String {
    let raw = value.to_string();
    raw.chars().take(240).collect()
}

async fn send_account_request_with_hosts(
    client: &Client,
    devices: &DeviceManager,
    api_path: &str,
    extra_params: &[(&str, &str)],
    payload: Option<Vec<u8>>,
    cookie: &str,
    hosts: &[&str],
) -> Result<Value, AccountHttpError> {
    let identity = devices
        .get_or_register(client)
        .await
        .map_err(AccountHttpError::msg)?;
    let write = payload.is_some();
    let version_code = if write { "73932" } else { "72232" };
    let version_name = if write { "7.3.9.32" } else { "7.2.2.32" };

    let mut base_params: Vec<(String, String)> = extra_params
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    base_params.extend([
        ("ac".into(), "wifi".into()),
        ("channel".into(), "update_64".into()),
        ("aid".into(), "8662".into()),
        ("app_name".into(), "novelread".into()),
        ("version_code".into(), version_code.into()),
        ("version_name".into(), version_name.into()),
        ("device_platform".into(), "android".into()),
        ("os".into(), "android".into()),
        ("ssmix".into(), "a".into()),
        ("device_type".into(), identity.profile.device_model.into()),
        ("device_brand".into(), identity.profile.device_brand.into()),
        ("language".into(), "zh".into()),
        ("os_api".into(), identity.profile.os_api.to_string()),
        ("os_version".into(), identity.profile.os_version.into()),
        ("manifest_version_code".into(), version_code.into()),
        ("resolution".into(), identity.profile.resolution.replace('x', "*")),
        ("dpi".into(), identity.profile.density_dpi.to_string()),
        ("update_version_code".into(), version_code.into()),
        ("host_abi".into(), "arm64-v8a".into()),
        ("dragon_device_type".into(), "phone".into()),
        ("pv_player".into(), version_code.into()),
        ("compliance_status".into(), "0".into()),
        ("need_personal_recommend".into(), "1".into()),
        ("player_so_load".into(), "1".into()),
        ("is_android_pad_screen".into(), "0".into()),
        ("iid".into(), identity.iid.clone()),
        ("device_id".into(), identity.device_id.clone()),
        ("cdid".into(), identity.cdid.clone()),
    ]);

    let body_md5 = match &payload {
        Some(b) => md5_bytes(b),
        None => [0u8; 16],
    };

    let ticket_base = now_ms();
    let khronos = (ticket_base / 1000) as u32;
    let mut selected: Option<(String, u64)> = None;
    for n in 0..128u64 {
        let ticket = ticket_base + n;
        let mut params = base_params.clone();
        params.push(("ts".into(), khronos.to_string()));
        params.push(("_rticket".into(), ticket.to_string()));
        let q = encode_query(&params);
        if branch_of(&q, &body_md5, khronos) == 0 {
            selected = Some((q, ticket));
            break;
        }
    }
    let (query, request_ticket) =
        selected.ok_or_else(|| AccountHttpError::msg("无法生成账号同步签名"))?;

    let ua = format!(
        "com.phoenix.read/{} (Linux; U; Android {}; zh_CN; {}; Build/{})",
        version_code, identity.profile.os_version, identity.profile.device_model, identity.profile.build_id
    );
    let gorgon = x_gorgon(&query, payload.as_deref(), khronos, (rand_u32() & 0xffff) as u16);
    let helios = helios_v3(khronos);
    let medusa = build_medusa_v3(&query, payload.as_deref(), khronos, &identity, version_name);
    let csrf = extract_csrf_token(cookie);

    let mut last_err = AccountHttpError::msg("云端请求失败");
    for &host in hosts {
        let url = format!("https://{host}{api_path}?{query}");
        let mut req = if write {
            client.post(&url)
        } else {
            client.get(&url)
        };
        req = req
            .timeout(Duration::from_secs(10))
            .header("User-Agent", &ua)
            .header("Accept", "application/json; charset=utf-8,application/x-protobuf")
            .header("x-ss-req-ticket", request_ticket.to_string())
            .header("x-tt-request-tag", "t=0;n=0")
            .header("sdk-version", "2")
            .header("passport-sdk-version", "50561")
            .header("x-xs-from-web", "0")
            .header("x-khronos", khronos.to_string())
            .header("x-ladon", BASE64.encode(khronos.to_be_bytes()))
            .header("x-argus", BASE64.encode(khronos.to_le_bytes()))
            .header("x-gorgon", &gorgon)
            .header("x-helios", &helios)
            .header("x-medusa", &medusa)
            .header("x-tt-dt", "")
            .header("Cookie", cookie);
        if let Some(ref token) = csrf {
            req = req.header("x-tt-passport-csrf-token", token);
        }
        if let Some(ref body) = payload {
            req = req
                .header("Content-Type", "application/json; charset=utf-8")
                .header("x-ss-stub", hex::encode_upper(body_md5))
                .body(body.clone());
        }

        match req.send().await {
            Ok(resp) => {
                if !resp.status().is_success() {
                    last_err = AccountHttpError::http(resp.status().as_u16());
                    continue;
                }
                let text = resp
                    .text()
                    .await
                    .map_err(|e| AccountHttpError::msg(e.to_string()))?;
                if text.trim().is_empty() {
                    last_err = AccountHttpError::msg("EMPTY_RESPONSE");
                    continue;
                }
                let json: Value = serde_json::from_str(&text)
                    .map_err(|e| AccountHttpError::msg(format!("解析云端响应失败: {e}")))?;
                check_account_payload_ok(&json, api_path).map_err(AccountHttpError::msg)?;
                eprintln!("[CloudSync] {api_path} ok (host={host})");
                return Ok(json);
            }
            Err(e) => last_err = AccountHttpError::msg(e.to_string()),
        }
    }

    Err(last_err)
}

async fn send_account_request(
    client: &Client,
    devices: &DeviceManager,
    api_path: &str,
    extra_params: &[(&str, &str)],
    payload: Option<Vec<u8>>,
    cookie: &str,
) -> Result<Value, String> {
    send_account_request_with_hosts(
        client,
        devices,
        api_path,
        extra_params,
        payload,
        cookie,
        ACCOUNT_HOSTS,
    )
    .await
    .map_err(|e| e.message)
}

async fn fetch_passport_user_id(client: &Client, cookie: &str) -> Option<String> {
    let mut req = client
        .get(WEB_PASSPORT_INFO_URL)
        .timeout(Duration::from_secs(5))
        .header("User-Agent", WEB_UA)
        .header("Accept", "application/json, text/plain, */*")
        .header("Referer", "https://hongguoduanju.com/")
        .header("Cookie", cookie);
    if let Some(csrf) = extract_csrf_token(cookie) {
        req = req.header("x-tt-passport-csrf-token", csrf);
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    let data = json.get("data")?;
    let id = pick_id_field(data, &["user_id_str", "user_id"], 1);
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

pub async fn upload_cloud_progress(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
    vid: &str,
    vid_index: u32,
    current_sec: f64,
    duration_sec: f64,
    episode_count: u32,
) -> Result<(), String> {
    if !duration_sec.is_finite() || duration_sec <= 0.0 || !current_sec.is_finite() || current_sec < 0.0 {
        return Ok(());
    }
    let time_ms = (current_sec.min(duration_sec) * 1000.0).round() as u64;
    let total_ms = (duration_sec * 1000.0).round() as u64;
    if total_ms == 0 {
        return Ok(());
    }
    let rate = (time_ms as f64) / (total_ms as f64);
    let ts_ms = now_ms();
    let payload = json!({
        "books": [{
            "book_id": series_id,
            "item_id": vid,
            "vid_index": vid_index,
            "current_play_time": time_ms,
            "current_total_time": total_ms,
            "episode_count": episode_count,
            "read_timestamp_ms": ts_ms,
            "book_type": 2,
            "progress_rate": rate.to_string(),
            "player_cumulative_total_duration": time_ms,
        }],
        "write_mode": 1,
    });
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    send_account_request(
        client,
        devices,
        "/reading/bookapi/read_progress/upload/v1/",
        &[],
        Some(body),
        cookie,
    )
    .await?;

    if let Ok(history_body) = build_history_upsert_payload(series_id, vid, vid_index, time_ms, ts_ms, ts_ms) {
        match send_account_request(
            client,
            devices,
            "/reading/bookapi/read_history/update/v1/",
            &[],
            Some(history_body),
            cookie,
        )
        .await
        {
            Ok(_) => {
                eprintln!("[CloudSync] read_history/update ok sid={series_id} ep={vid_index}");
            }
            Err(err) => {
                eprintln!("[CloudSync] read_history/update warn sid={series_id} ep={vid_index} err={err}");
            }
        }
    }
    Ok(())
}

fn is_deleted_history_row(row: &Value) -> bool {
    let flag = |key: &str| match row.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_u64() == Some(1),
        Some(Value::String(s)) => matches!(s.trim(), "1" | "true" | "TRUE"),
        _ => false,
    };
    flag("is_delete") || flag("is_deleted") || flag("delete_status")
}

fn clean_text_field(row: &Value, keys: &[&str]) -> String {
    for &key in keys {
        if let Some(s) = row.get(key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn clean_cover_field(row: &Value, keys: &[&str]) -> String {
    for &key in keys {
        if let Some(s) = row.get(key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn parse_watch_history_rows(rows: &[Value]) -> Vec<CloudWatchHistoryItem> {
    let mut parsed = Vec::with_capacity(rows.len());
    for row in rows {
        if is_deleted_history_row(row) {
            continue;
        }
        let sid = pick_id_field(row, &["book_id_str", "book_id", "series_id_str", "series_id"], 1);
        if sid.is_empty() {
            continue;
        }
        let vid_raw = pick_id_field(row, &["vid", "item_id"], 1);
        let vid = if !vid_raw.is_empty() {
            vid_raw
        } else {
            row.get("vid")
                .or_else(|| row.get("item_id"))
                .and_then(|v| v.as_str().map(str::trim).map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())))
                .filter(|s| !s.is_empty() && s.len() <= 30 && s.bytes().all(|b| b.is_ascii_digit()))
                .unwrap_or_default()
        };
        if vid.is_empty() {
            continue;
        }
        let vid_index = row.get("vid_index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let pos_ms = row
            .get("current_play_position")
            .or_else(|| row.get("current_play_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let dur_ms = row
            .get("duration")
            .or_else(|| row.get("current_total_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let raw_ts = row
            .get("read_timestamp_ms")
            .or_else(|| row.get("last_watch_time"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let updated_at = if raw_ts > 0 && raw_ts < 10_000_000_000 {
            raw_ts * 1000
        } else {
            raw_ts
        };
        let total = row
            .get("episode_cnt")
            .or_else(|| row.get("episode_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        parsed.push(CloudWatchHistoryItem {
            series_id: sid,
            series_title: clean_text_field(row, &["series_title", "book_name", "title"]),
            cover: clean_cover_field(row, &["series_cover_url", "thumb_url", "cover"]),
            vid,
            vid_index,
            current_time: (pos_ms / 1000.0).max(0.0),
            duration: (dur_ms / 1000.0).max(0.0),
            updated_at,
            total,
        });
    }
    parsed.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let mut seen = HashSet::new();
    parsed.retain(|item| seen.insert(item.series_id.clone()));
    parsed
}

fn parse_read_history_payload(payload: &Value) -> Result<(Vec<CloudWatchHistoryItem>, bool), String> {
    let data = payload
        .get("data")
        .filter(|v| v.is_object())
        .ok_or_else(|| "APP 观看记录格式已变化".to_string())?;
    let rows = data
        .get("data_list")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "APP 观看记录格式已变化".to_string())?;
    let has_more = data
        .get("has_more")
        .or_else(|| payload.get("has_more"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok((parse_watch_history_rows(rows), has_more))
}

fn parse_read_progress_history_payload(payload: &Value) -> Result<Vec<CloudWatchHistoryItem>, String> {
    let rows = payload
        .get("data")
        .and_then(|d| d.get("video_data").or_else(|| d.get("data_list")))
        .or_else(|| payload.get("video_data"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| "APP 播放进度格式已变化".to_string())?;
    Ok(parse_watch_history_rows(rows))
}

fn merge_cloud_watch_history(
    history_rows: Option<Vec<CloudWatchHistoryItem>>,
    progress_rows: Option<Vec<CloudWatchHistoryItem>>,
) -> Vec<CloudWatchHistoryItem> {
    let history_readable = history_rows.is_some();
    let mut by_series: HashMap<String, CloudWatchHistoryItem> = HashMap::new();
    if let Some(rows) = history_rows {
        for row in rows {
            by_series.insert(row.series_id.clone(), row);
        }
    }
    if let Some(rows) = progress_rows {
        for row in rows {
            if history_readable {
                // Only enrich entries still present in read_history; do not resurrect deleted history rows.
                if let Some(existing) = by_series.get_mut(&row.series_id) {
                    if row.updated_at >= existing.updated_at {
                        let series_title = if !existing.series_title.is_empty() {
                            existing.series_title.clone()
                        } else {
                            row.series_title
                        };
                        let cover = if !existing.cover.is_empty() {
                            existing.cover.clone()
                        } else {
                            row.cover
                        };
                        let total = if row.total > 0 { row.total } else { existing.total };
                        *existing = CloudWatchHistoryItem {
                            series_title,
                            cover,
                            total,
                            ..row
                        };
                    }
                }
            } else {
                match by_series.get(&row.series_id) {
                    Some(old) if old.updated_at > row.updated_at => {}
                    Some(old) => {
                        let series_title = if !old.series_title.is_empty() {
                            old.series_title.clone()
                        } else {
                            row.series_title
                        };
                        let cover = if !old.cover.is_empty() {
                            old.cover.clone()
                        } else {
                            row.cover
                        };
                        let total = if row.total > 0 { row.total } else { old.total };
                        by_series.insert(
                            row.series_id.clone(),
                            CloudWatchHistoryItem {
                                series_title,
                                cover,
                                total,
                                ..row
                            },
                        );
                    }
                    None => {
                        by_series.insert(row.series_id.clone(), row);
                    }
                }
            }
        }
    }
    let mut all: Vec<CloudWatchHistoryItem> = by_series.into_values().collect();
    all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    all
}

fn build_history_upsert_payload(
    series_id: &str,
    vid: &str,
    vid_index: u32,
    play_ms: u64,
    read_ms: u64,
    update_ms: u64,
) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(series_id, 1, 30) {
        return Err("无效的剧集编号".to_string());
    }
    let vid_clean = if is_valid_numeric_id(vid, 1, 30) { vid } else { "0" };
    let safe_index = vid_index.max(1);
    let safe_play_ms = play_ms.max(1000);
    let safe_read_ms = if read_ms > 0 { read_ms } else { update_ms };
    let raw = format!(
        r#"{{"update_datas":[{{"book_id":{series_id},"book_type":2,"vid":{vid_clean},"vid_index":{safe_index},"current_play_position":{safe_play_ms},"player_accumulate_total_time":{safe_play_ms},"read_timestamp_ms":{safe_read_ms},"update_timestamp_ms":{update_ms},"is_delete":false}}]}}"#
    );
    Ok(raw.into_bytes())
}

struct HistoryDeleteEntry {
    series_id: String,
    vid: String,
    vid_index: u32,
    current_time: f64,
    updated_at: u64,
}

fn build_history_delete_payload(entries: &[HistoryDeleteEntry], update_ms: u64) -> Result<Vec<u8>, String> {
    let mut serialized = Vec::new();
    let mut seen = HashSet::new();
    for item in entries {
        let sid = item.series_id.trim();
        if !is_valid_numeric_id(sid, 1, 30) || !seen.insert(sid.to_string()) {
            continue;
        }
        let vid_trim = item.vid.trim();
        let vid_clean = if is_valid_numeric_id(vid_trim, 1, 30) {
            vid_trim
        } else {
            "0"
        };
        let play_ms = if item.current_time.is_finite() && item.current_time > 0.0 {
            (item.current_time * 1000.0).round() as u64
        } else {
            0
        };
        let read_ms = if item.updated_at > 0 {
            item.updated_at
        } else {
            update_ms
        };
        serialized.push(format!(
            r#"{{"book_id":{sid},"book_type":2,"vid":{vid_clean},"vid_index":{},"current_play_position":{play_ms},"player_accumulate_total_time":{play_ms},"read_timestamp_ms":{read_ms},"update_timestamp_ms":{update_ms},"is_delete":true,"use_soft_delete":true}}"#,
            item.vid_index
        ));
    }
    if serialized.is_empty() {
        return Err("请选择要删除的云端观看记录".to_string());
    }
    Ok(format!(r#"{{"update_datas":[{}]}}"#, serialized.join(",")).into_bytes())
}

struct InternalWatchHistory {
    items: Vec<CloudWatchHistoryItem>,
    cloud_history_rows: Vec<CloudWatchHistoryItem>,
    history_readable: bool,
    history_complete: bool,
    warning: Option<String>,
}

async fn fetch_cloud_watch_history_internal(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<InternalWatchHistory, String> {
    let history_fut = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/read_history/list/v1/",
        &[
            ("book_type", "2"),
            ("limit", "0"),
            ("offset", "0"),
            ("last_min_read_timestamp_ms", "0"),
            ("full_field", "true"),
            ("is_first_load", "true"),
            ("query_soft_deleted", "false"),
        ],
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    );
    let progress_fut = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/read_progress/list/v1/",
        &[("book_types", "2"), ("limit", "50")],
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    );
    let (hist_res, prog_res) = tokio::join!(history_fut, progress_fut);

    let parsed_hist = match hist_res {
        Ok(val) => parse_read_history_payload(&val),
        Err(e) => Err(e.message),
    };
    let parsed_prog = match prog_res {
        Ok(val) => parse_read_progress_history_payload(&val),
        Err(e) => Err(e.message),
    };

    if let (Err(h_err), Err(_p_err)) = (&parsed_hist, &parsed_prog) {
        return Err(h_err.clone());
    }

    let (history_rows_opt, history_readable, history_complete, cloud_history_rows) = match parsed_hist {
        Ok((rows, has_more)) => (Some(rows.clone()), true, !has_more, rows),
        Err(err) => {
            eprintln!("[CloudSync] read_history/list failed: {err}");
            (None, false, false, Vec::new())
        }
    };
    let progress_rows_opt = match parsed_prog {
        Ok(rows) => Some(rows),
        Err(err) => {
            eprintln!("[CloudSync] read_progress/list failed: {err}");
            None
        }
    };

    let warning = if !history_readable {
        Some("观看历史暂时无法读取，已展示播放进度记录".to_string())
    } else if progress_rows_opt.is_none() {
        Some("最新播放进度暂时无法读取".to_string())
    } else {
        None
    };

    let mut merged = merge_cloud_watch_history(history_rows_opt, progress_rows_opt);
    merged.truncate(100);
    Ok(InternalWatchHistory {
        items: merged,
        cloud_history_rows,
        history_readable,
        history_complete,
        warning,
    })
}

pub async fn fetch_cloud_watch_history(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<CloudWatchHistorySnapshot, String> {
    let internal = fetch_cloud_watch_history_internal(client, devices, cookie).await?;
    Ok(CloudWatchHistorySnapshot {
        signed_in: true,
        items: internal.items,
        warning: internal.warning,
    })
}

pub async fn delete_cloud_watch_history(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_ids: &[String],
) -> DeleteHistoryResult {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for raw in series_ids {
        let sid = raw.trim();
        if is_valid_numeric_id(sid, 1, 30) && seen.insert(sid.to_string()) {
            ids.push(sid.to_string());
            if ids.len() >= 50 {
                break;
            }
        }
    }
    if ids.is_empty() {
        return DeleteHistoryResult {
            ok: false,
            signed_in: true,
            confirmed: false,
            deleted_ids: Vec::new(),
            remaining_ids: Vec::new(),
            items: Vec::new(),
            error: Some("请选择要删除的云端观看记录".to_string()),
        };
    }

    let before_map: HashMap<String, CloudWatchHistoryItem> =
        match fetch_cloud_watch_history_internal(client, devices, cookie).await {
            Ok(snap) => snap
                .items
                .into_iter()
                .map(|row| (row.series_id.clone(), row))
                .collect(),
            Err(_) => HashMap::new(),
        };

    let entries: Vec<HistoryDeleteEntry> = ids
        .iter()
        .map(|sid| {
            if let Some(row) = before_map.get(sid) {
                HistoryDeleteEntry {
                    series_id: sid.clone(),
                    vid: row.vid.clone(),
                    vid_index: row.vid_index,
                    current_time: row.current_time,
                    updated_at: row.updated_at,
                }
            } else {
                HistoryDeleteEntry {
                    series_id: sid.clone(),
                    vid: "0".to_string(),
                    vid_index: 0,
                    current_time: 0.0,
                    updated_at: 0,
                }
            }
        })
        .collect();

    let payload = match build_history_delete_payload(&entries, now_ms()) {
        Ok(bytes) => bytes,
        Err(err) => {
            return DeleteHistoryResult {
                ok: false,
                signed_in: true,
                confirmed: false,
                deleted_ids: Vec::new(),
                remaining_ids: ids,
                items: Vec::new(),
                error: Some(err),
            };
        }
    };

    let write_err = send_account_request(
        client,
        devices,
        "/reading/bookapi/read_history/update/v1/",
        &[],
        Some(payload),
        cookie,
    )
    .await
    .err();

    if let Some(ref err) = write_err {
        eprintln!("[CloudSync] delete_cloud_watch_history write failed: {err}");
    }

    let after = match fetch_cloud_watch_history_internal(client, devices, cookie).await {
        Ok(snap) => snap,
        Err(err) => {
            return DeleteHistoryResult {
                ok: false,
                signed_in: true,
                confirmed: false,
                deleted_ids: Vec::new(),
                remaining_ids: ids,
                items: Vec::new(),
                error: Some(write_err.unwrap_or(err)),
            };
        }
    };

    let remaining_set: HashSet<&str> = if after.history_readable {
        after
            .cloud_history_rows
            .iter()
            .map(|r| r.series_id.as_str())
            .collect()
    } else {
        HashSet::new()
    };
    let remaining_ids: Vec<String> = if after.history_readable {
        ids.iter()
            .filter(|id| remaining_set.contains(id.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let deleted_ids: Vec<String> = if after.history_complete {
        ids.iter()
            .filter(|id| !remaining_set.contains(id.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let confirmed = write_err.is_none() && after.history_complete && remaining_ids.is_empty();
    let effective_ok = confirmed || (write_err.is_none() && after.history_readable && remaining_ids.is_empty());

    DeleteHistoryResult {
        ok: effective_ok,
        signed_in: true,
        confirmed,
        deleted_ids: if effective_ok && deleted_ids.is_empty() {
            ids.clone()
        } else {
            deleted_ids
        },
        remaining_ids: remaining_ids.clone(),
        items: after.items,
        error: if effective_ok {
            None
        } else {
            Some(write_err.unwrap_or_else(|| {
                if !remaining_ids.is_empty() {
                    "云端观看记录未确认删除，请刷新后重试".to_string()
                } else {
                    "读取云端观看记录不完整，未确认删除".to_string()
                }
            }))
        },
    }
}

pub async fn fetch_cloud_progress_list(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<Vec<CloudProgress>, String> {
    let json = send_account_request(
        client,
        devices,
        "/reading/bookapi/read_progress/list/v1/",
        &[("book_types", "2"), ("limit", "50")],
        None,
        cookie,
    )
    .await?;

    let rows = json
        .get("data")
        .and_then(|d| d.get("video_data").or_else(|| d.get("data_list")))
        .or_else(|| json.get("video_data"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for row in rows {
        let sid = row
            .get("book_id_str")
            .or_else(|| row.get("book_id"))
            .or_else(|| row.get("series_id"))
            .and_then(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        let vid = row
            .get("vid")
            .or_else(|| row.get("item_id"))
            .and_then(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        if sid.is_empty() || vid.is_empty() {
            continue;
        }
        let vid_index = row.get("vid_index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let pos_ms = row
            .get("current_play_position")
            .or_else(|| row.get("current_play_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let dur_ms = row
            .get("duration")
            .or_else(|| row.get("current_total_time"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let raw_ts = row
            .get("read_timestamp_ms")
            .or_else(|| row.get("last_watch_time"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let updated_at = if raw_ts > 0 && raw_ts < 10_000_000_000 {
            raw_ts * 1000
        } else {
            raw_ts
        };
        out.push(CloudProgress {
            series_id: sid,
            vid,
            vid_index,
            current_time: (pos_ms / 1000.0).max(0.0),
            duration: (dur_ms / 1000.0).max(0.0),
            updated_at,
        });
    }
    Ok(out)
}

fn parse_shelf_favorites(payload: &Value) -> Result<Vec<FavoriteEntry>, String> {
    let Some(data) = payload.get("data").filter(|v| !v.is_null()) else {
        return Ok(Vec::new());
    };
    let Some(data_obj) = data.as_object() else {
        return Err("官方收藏数据格式已变化".to_string());
    };
    if !data_obj.contains_key("video_shelf_info") {
        return Err("官方收藏数据格式已变化".to_string());
    }
    let rows = match data_obj.get("video_shelf_info") {
        Some(Value::Array(arr)) => arr,
        Some(Value::Null) | None => return Ok(Vec::new()),
        _ => return Err("官方收藏数据格式已变化".to_string()),
    };

    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        let video = row
            .get("video_data")
            .filter(|v| v.is_object())
            .unwrap_or(row);
        let sid = pick_id_field(video, &["series_id_str", "series_id"], 1);
        let sid = if sid.is_empty() {
            pick_id_field(row, &["series_id_str", "series_id", "book_id_str", "book_id"], 1)
        } else {
            sid
        };
        if sid.is_empty() || !seen.insert(sid.clone()) {
            continue;
        }
        let item_id = pick_id_field(
            row,
            &["book_id_str", "book_id", "series_id_str", "series_id"],
            1,
        );
        entries.push(FavoriteEntry {
            item_id: if item_id.is_empty() { sid.clone() } else { item_id },
            series_id: sid,
            on_shelf: true,
            folder_ids: Vec::new(),
            memberships: Vec::new(),
        });
    }
    Ok(entries)
}

fn parse_folder_ids(payload: &Value) -> (Vec<String>, bool, Option<u64>) {
    let Some(data) = payload.get("data").filter(|v| v.is_object()) else {
        return (Vec::new(), false, None);
    };
    let mut ids = Vec::new();
    if let Some(folders) = data.get("folders").and_then(|v| v.as_array()) {
        for row in folders {
            let fid = pick_id_field(row, &["folder_id_str", "folder_id"], 1);
            if !fid.is_empty() {
                ids.push(fid);
            }
        }
    }
    let has_more = data.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
    let next_offset = data.get("next_offset").and_then(|v| v.as_u64());
    (ids, has_more, next_offset)
}

fn build_folder_detail_payload(folder_id: &str, offset: u64, limit: u64) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(folder_id, 1, 30) {
        return Err("收藏夹编号无效".to_string());
    }
    Ok(format!(
        r#"{{"folder_id":{folder_id},"offset":{offset},"limit":{limit},"has_detail":true}}"#
    )
    .into_bytes())
}

fn parse_folder_items(payload: &Value, folder_id: &str) -> (Vec<FavoriteEntry>, bool, Option<u64>) {
    let Some(data) = payload.get("data").filter(|v| v.is_object()) else {
        return (Vec::new(), false, None);
    };
    let mut entries = Vec::new();
    if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
        for row in items {
            let video = row.get("video_detail").filter(|v| v.is_object());
            let video_data = video.and_then(|v| v.get("video_data")).filter(|v| v.is_object());
            let mut sid = video_data
                .map(|vd| pick_id_field(vd, &["series_id_str", "series_id", "book_id_str", "book_id"], 1))
                .unwrap_or_default();
            if sid.is_empty() {
                sid = video
                    .map(|v| pick_id_field(v, &["series_id_str", "series_id", "book_id_str", "book_id"], 1))
                    .unwrap_or_default();
            }
            if sid.is_empty() {
                sid = pick_id_field(row, &["series_id_str", "series_id", "book_id_str", "book_id"], 1);
            }
            if sid.is_empty() {
                continue;
            }
            let item_id = pick_id_field(row, &["item_id_str", "item_id", "book_id_str", "book_id"], 1);
            let item_id = if item_id.is_empty() { sid.clone() } else { item_id };
            let book_type = pick_positive_u32(row, &["book_type"])
                .max(video.map(|v| pick_positive_u32(v, &["book_type"])).unwrap_or(0))
                .max(2);
            let content_type = pick_positive_u32(row, &["content_type"])
                .max(video.map(|v| pick_positive_u32(v, &["content_type"])).unwrap_or(0))
                .max(1);
            entries.push(FavoriteEntry {
                series_id: sid,
                item_id: item_id.clone(),
                on_shelf: false,
                folder_ids: vec![folder_id.to_string()],
                memberships: vec![FolderMembership {
                    folder_id: folder_id.to_string(),
                    item_id,
                    content_type,
                    book_type,
                }],
            });
        }
    }
    let has_more = data.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
    let next_offset = data.get("next_offset").and_then(|v| v.as_u64());
    (entries, has_more, next_offset)
}

fn merge_favorite_entries(shelf: Vec<FavoriteEntry>, folder_rows: Vec<FavoriteEntry>) -> Vec<FavoriteEntry> {
    let mut by_id: HashMap<String, FavoriteEntry> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for row in shelf.into_iter().chain(folder_rows.into_iter()) {
        if let Some(existing) = by_id.get_mut(&row.series_id) {
            if row.on_shelf {
                existing.on_shelf = true;
            }
            if existing.item_id.is_empty() && !row.item_id.is_empty() {
                existing.item_id = row.item_id;
            }
            for fid in row.folder_ids {
                if !existing.folder_ids.contains(&fid) {
                    existing.folder_ids.push(fid);
                }
            }
            for mem in row.memberships {
                if !existing
                    .memberships
                    .iter()
                    .any(|m| m.folder_id == mem.folder_id && m.item_id == mem.item_id)
                {
                    existing.memberships.push(mem);
                }
            }
        } else {
            order.push(row.series_id.clone());
            by_id.insert(row.series_id.clone(), row);
        }
    }
    order.into_iter().filter_map(|id| by_id.remove(&id)).collect()
}

fn parse_liked_series_ids(payload: &Value) -> (Vec<String>, bool, u64) {
    let Some(data) = payload.get("data").filter(|v| v.is_object()) else {
        return (Vec::new(), false, 0);
    };
    let mut ids = Vec::new();
    if let Some(rows) = data.get("mixed_data_list").and_then(|v| v.as_array()) {
        for row in rows {
            let Some(video) = row.get("video_data").filter(|v| v.is_object()) else {
                continue;
            };
            let detail = video.get("video_detail").filter(|v| v.is_object());
            let mut sid = detail
                .map(|d| pick_id_field(d, &["series_id_str", "series_id"], 6))
                .unwrap_or_default();
            if sid.is_empty() {
                sid = pick_id_field(video, &["series_id_str", "series_id"], 6);
            }
            if !sid.is_empty() {
                ids.push(sid);
            }
        }
    }
    let has_more = data.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
    let next_offset = data.get("next_offset").and_then(|v| v.as_u64()).unwrap_or(0);
    (ids, has_more, next_offset)
}

fn build_series_like_payload(series_id: &str, video_id: Option<&str>, liked: bool) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(series_id, 6, 30) {
        return Err("剧集编号无效".to_string());
    }
    let vid = video_id
        .map(str::trim)
        .filter(|v| is_valid_numeric_id(v, 6, 30))
        .unwrap_or(series_id);
    let payload = json!({
        "action_type": if liked { 3 } else { 4 },
        "object_type": 6,
        "object_id": vid,
        "book_id": series_id,
        "video_id": vid,
        "action_category": 0,
        "action_reason_remark": "",
        "has_aigc_content": false,
        "modify_count": 1,
        "business_param": {
            "shark_param": {
                "enter_from": "ShortSeriesDetailActivity",
                "previous_page": "MainFragmentActivity",
                "page_list": "MainFragmentActivity,ShortSeriesDetailActivity",
            }
        }
    });
    serde_json::to_vec(&payload).map_err(|e| e.to_string())
}

fn build_favorite_update_payload(series_id: &str, favorite: bool, modify_time: u64) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(series_id, 1, 30) {
        return Err("红果收藏剧集编号无效".to_string());
    }
    let mut entry = json!({
        "book_id": series_id,
        "book_type": 2,
        "modify_time": modify_time,
        "video_shelf_operate_type": if favorite { 0 } else { 1 },
    });
    if !favorite {
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("group_name".to_string(), Value::String(String::new()));
        }
    }
    let payload = if favorite {
        json!({
            "is_cancelled": false,
            "shark_extra": {
                "enter_from": "MainFragmentActivity",
                "previous_page": "",
                "page_list": "MainFragmentActivity",
                "is_active_behavior": "true",
                "inactive_type": "0",
            },
            "update_bookshelf_video_list": [entry],
        })
    } else {
        json!({
            "is_cancelled": false,
            "update_bookshelf_video_list": [entry],
        })
    };
    serde_json::to_vec(&payload).map_err(|e| e.to_string())
}

fn build_folder_remove_payload(
    item_id: &str,
    folder_ids: &[String],
    content_type: u32,
    book_type: u32,
) -> Result<Vec<u8>, String> {
    if !is_valid_numeric_id(item_id, 1, 30) {
        return Err("收藏条目编号无效".to_string());
    }
    let item_json = serde_json::to_string(item_id).map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    let mut seen = HashSet::new();
    for fid in folder_ids {
        if is_valid_numeric_id(fid, 1, 30) && seen.insert(fid.as_str()) {
            ops.push(format!(
                r#"{{"operate_type":2,"item_id":{item_json},"folder_id":{fid},"book_type":{},"content_type":{}}}"#,
                book_type.max(1),
                content_type.max(1),
            ));
        }
    }
    if ops.is_empty() {
        return Err("未找到收藏夹成员关系".to_string());
    }
    Ok(format!(r#"{{"operators":[{}]}}"#, ops.join(",")).into_bytes())
}

async fn fetch_shelf_favorites(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    user_id: Option<&str>,
) -> Result<Vec<FavoriteEntry>, AccountHttpError> {
    let params_owned: Vec<(&str, &str)> = match user_id {
        Some(uid) if !uid.is_empty() => vec![("target_user_id", uid)],
        _ => vec![],
    };
    let list_res = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/bookshelf/video/list/v1/",
        &params_owned,
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    )
    .await;
    if let Ok(json) = list_res {
        if let Ok(entries) = parse_shelf_favorites(&json) {
            return Ok(entries);
        }
    }
    let info_json = send_account_request_with_hosts(
        client,
        devices,
        "/reading/bookapi/bookshelf/video/info/v1/",
        &[],
        None,
        cookie,
        ACCOUNT_READ_HOSTS,
    )
    .await?;
    parse_shelf_favorites(&info_json).map_err(AccountHttpError::msg)
}

async fn fetch_folder_favorites(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> (Vec<FavoriteEntry>, bool, Option<String>) {
    let mut folder_ids = Vec::new();
    let mut offset: u64 = 0;
    let mut list_complete = false;
    let mut list_error: Option<AccountHttpError> = None;

    for _ in 0..50 {
        let payload = match serde_json::to_vec(&json!({
            "offset": offset,
            "count": 20,
            "preview_items_limit": 0,
            "has_detail": false,
        })) {
            Ok(b) => b,
            Err(e) => {
                list_error = Some(AccountHttpError::msg(e.to_string()));
                break;
            }
        };
        match send_account_request_with_hosts(
            client,
            devices,
            "/reading/distribution/bookshelf_folder/list/v1/",
            &[],
            Some(payload),
            cookie,
            ACCOUNT_HOSTS,
        )
        .await
        {
            Ok(json) => {
                let (page_ids, has_more, next_offset) = parse_folder_ids(&json);
                folder_ids.extend(page_ids);
                if !has_more {
                    list_complete = true;
                    break;
                }
                match next_offset {
                    Some(next) if next > offset => offset = next,
                    _ => {
                        list_error = Some(AccountHttpError::msg("收藏夹列表分页数据无效"));
                        break;
                    }
                }
            }
            Err(e) => {
                if matches!(e.status, Some(404 | 405)) {
                    // Server does not expose bookshelf folders; treat as empty cleanly.
                    return (Vec::new(), true, None);
                }
                list_error = Some(e);
                break;
            }
        }
    }

    if !list_complete {
        return (
            Vec::new(),
            false,
            Some(list_error.map(|e| e.message).unwrap_or_else(|| "收藏夹读取超时".to_string())),
        );
    }

    let mut all_items = Vec::new();
    let mut complete = true;
    let mut first_warning: Option<String> = None;
    for fid in folder_ids {
        let mut item_offset: u64 = 0;
        let mut limit: u64 = 20;
        let mut folder_ok = false;
        for _ in 0..200 {
            let payload = match build_folder_detail_payload(&fid, item_offset, limit) {
                Ok(b) => b,
                Err(e) => {
                    first_warning.get_or_insert(e);
                    break;
                }
            };
            match send_account_request_with_hosts(
                client,
                devices,
                "/reading/distribution/bookshelf_folder/detail/v1/",
                &[],
                Some(payload),
                cookie,
                ACCOUNT_HOSTS,
            )
            .await
            {
                Ok(json) => {
                    let (page_items, has_more, next_offset) = parse_folder_items(&json, &fid);
                    all_items.extend(page_items);
                    if !has_more {
                        folder_ok = true;
                        break;
                    }
                    match next_offset {
                        Some(next) if next > item_offset => item_offset = next,
                        _ => {
                            first_warning.get_or_insert_with(|| "收藏夹分页数据无效".to_string());
                            break;
                        }
                    }
                }
                Err(e) => {
                    if e.is_retryable() && limit > 5 {
                        limit = (limit / 2).max(5);
                        continue;
                    }
                    first_warning.get_or_insert(e.message);
                    break;
                }
            }
        }
        if !folder_ok {
            complete = false;
        }
    }

    (all_items, complete, first_warning)
}

async fn fetch_favorites_snapshot(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
) -> Result<FavoritesSnapshot, String> {
    let user_id = fetch_passport_user_id(client, cookie).await;
    let (shelf_res, folder_res) = tokio::join!(
        fetch_shelf_favorites(client, devices, cookie, user_id.as_deref()),
        fetch_folder_favorites(client, devices, cookie),
    );
    let (folder_rows, folder_complete, folder_warning) = folder_res;
    let (shelf_rows, shelf_warning) = match shelf_res {
        Ok(rows) => (rows, None),
        Err(e) => (Vec::new(), Some(e.message)),
    };
    let entries = merge_favorite_entries(shelf_rows, folder_rows);
    if entries.is_empty() {
        if let Some(ref err) = shelf_warning {
            return Err(err.clone());
        }
    }
    let warning = match (shelf_warning.as_ref(), folder_warning.as_ref()) {
        (Some(s), Some(f)) => Some(format!("{s}；{f}")),
        (Some(s), None) => Some(s.clone()),
        (None, Some(f)) => Some(f.clone()),
        (None, None) => None,
    };
    Ok(FavoritesSnapshot {
        entries,
        shelf_ok: shelf_warning.is_none(),
        complete: shelf_warning.is_none() && folder_complete,
        warning,
    })
}

async fn fetch_liked_series_ids(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    target_series_id: Option<&str>,
) -> Result<HashSet<String>, String> {
    let mut liked = HashSet::new();
    let mut offset: u64 = 0;
    for _ in 0..5 {
        let offset_str = offset.to_string();
        let json = send_account_request_with_hosts(
            client,
            devices,
            "/reading/ugc/action/mget/v",
            &[
                ("object_type_list", "6,15,10"),
                ("action_type", "3"),
                ("offset", &offset_str),
                ("count", "100"),
            ],
            None,
            cookie,
            ACCOUNT_LIKE_HOSTS,
        )
        .await
        .map_err(|e| e.message)?;
        let (page_ids, has_more, next_offset) = parse_liked_series_ids(&json);
        let found_target = target_series_id.is_some_and(|sid| page_ids.iter().any(|id| id == sid));
        liked.extend(page_ids);
        if found_target || !has_more || next_offset <= offset {
            break;
        }
        offset = next_offset;
    }
    Ok(liked)
}

pub async fn get_series_reaction_status(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
) -> AccountReactionStatus {
    let (fav_res, like_res) = tokio::join!(
        fetch_favorites_snapshot(client, devices, cookie),
        fetch_liked_series_ids(client, devices, cookie, Some(series_id)),
    );
    let mut warnings = Vec::new();
    let (favorited, on_shelf, folder_ids, favorite_known) = match fav_res {
        Ok(snap) => {
            if let Some(w) = snap.warning {
                warnings.push(w);
            }
            if let Some(entry) = snap.entries.into_iter().find(|e| e.series_id == series_id) {
                (true, entry.on_shelf, entry.folder_ids, true)
            } else {
                (false, false, Vec::new(), snap.complete)
            }
        }
        Err(e) => {
            warnings.push(format!("读取收藏状态失败: {e}"));
            (false, false, Vec::new(), false)
        }
    };
    let (liked, like_known) = match like_res {
        Ok(ids) => (ids.contains(series_id), true),
        Err(e) => {
            warnings.push(format!("读取点赞状态失败: {e}"));
            (false, false)
        }
    };
    AccountReactionStatus {
        signed_in: true,
        series_id: series_id.to_string(),
        liked,
        favorited,
        on_shelf,
        folder_ids,
        like_known,
        favorite_known,
        warning: if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("；"))
        },
    }
}

pub async fn set_series_like(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
    video_id: Option<&str>,
    liked: bool,
) -> Result<(), String> {
    let body = build_series_like_payload(series_id, video_id, liked)?;
    match send_account_request(
        client,
        devices,
        "/novel/articleapi/do_action/v1/",
        &[],
        Some(body),
        cookie,
    )
    .await
    {
        Ok(_) => {
            eprintln!("[CloudSync] set_series_like ok sid={series_id} vid={video_id:?} liked={liked}");
            Ok(())
        }
        Err(err) => {
            eprintln!("[CloudSync] set_series_like failed sid={series_id} vid={video_id:?} liked={liked} err={err}");
            Err(err)
        }
    }
}

pub async fn set_account_favorite(
    client: &Client,
    devices: &DeviceManager,
    cookie: &str,
    series_id: &str,
    favorite: bool,
) -> ReactionActionResult {
    if !is_valid_numeric_id(series_id, 1, 30) {
        return ReactionActionResult {
            ok: false,
            signed_in: true,
            active: !favorite,
            confirmed: false,
            error: Some("红果收藏剧集编号无效".to_string()),
        };
    }

    let before = match fetch_favorites_snapshot(client, devices, cookie).await {
        Ok(snap) => snap,
        Err(e) => {
            return ReactionActionResult {
                ok: false,
                signed_in: true,
                active: !favorite,
                confirmed: false,
                error: Some(e),
            };
        }
    };

    let existing = before.entries.iter().find(|e| e.series_id == series_id);
    if !favorite && !before.complete && !existing.is_some_and(|e| e.on_shelf) {
        eprintln!(
            "[CloudSync] set_account_favorite refused unfavorite sid={series_id}: incomplete read ({:?})",
            before.warning
        );
        return ReactionActionResult {
            ok: false,
            signed_in: true,
            active: true,
            confirmed: false,
            error: Some(
                before
                    .warning
                    .unwrap_or_else(|| "官方收藏读取不完整，未执行取消收藏".to_string()),
            ),
        };
    }

    if favorite && existing.is_some_and(|e| e.on_shelf) {
        return ReactionActionResult {
            ok: true,
            signed_in: true,
            active: true,
            confirmed: true,
            error: None,
        };
    }
    if !favorite && existing.is_none() {
        return ReactionActionResult {
            ok: true,
            signed_in: true,
            active: false,
            confirmed: true,
            error: None,
        };
    }

    let mut write_err: Option<String> = None;
    if favorite {
        match build_favorite_update_payload(series_id, true, now_ms()) {
            Ok(payload) => {
                if let Err(e) = send_account_request(
                    client,
                    devices,
                    "/reading/bookapi/bookshelf/video/update/v1/",
                    &[],
                    Some(payload),
                    cookie,
                )
                .await
                {
                    write_err = Some(e);
                }
            }
            Err(e) => write_err = Some(e),
        }
    } else if let Some(row) = existing {
        if row.on_shelf {
            match build_favorite_update_payload(series_id, false, now_ms()) {
                Ok(payload) => {
                    if let Err(e) = send_account_request(
                        client,
                        devices,
                        "/reading/bookapi/bookshelf/video/update/v1/",
                        &[],
                        Some(payload),
                        cookie,
                    )
                    .await
                    {
                        write_err = Some(e);
                    }
                }
                Err(e) => write_err = Some(e),
            }
        }
        // Group memberships by item_id so we remove from every folder carrying this series.
        let mut by_item: HashMap<String, (Vec<String>, u32, u32)> = HashMap::new();
        for mem in &row.memberships {
            let entry = by_item
                .entry(mem.item_id.clone())
                .or_insert_with(|| (Vec::new(), mem.content_type, mem.book_type));
            if !entry.0.contains(&mem.folder_id) {
                entry.0.push(mem.folder_id.clone());
            }
        }
        for (item_id, (folder_ids, content_type, book_type)) in by_item {
            match build_folder_remove_payload(&item_id, &folder_ids, content_type, book_type) {
                Ok(payload) => {
                    if let Err(e) = send_account_request(
                        client,
                        devices,
                        "/reading/distribution/bookshelf_folder/item/update/v1/",
                        &[],
                        Some(payload),
                        cookie,
                    )
                    .await
                    {
                        write_err.get_or_insert(e);
                    }
                }
                Err(e) => {
                    write_err.get_or_insert(e);
                }
            }
        }
    }

    let after = match fetch_favorites_snapshot(client, devices, cookie).await {
        Ok(snap) => snap,
        Err(e) => {
            return ReactionActionResult {
                ok: false,
                signed_in: true,
                active: !favorite,
                confirmed: false,
                error: Some(write_err.unwrap_or(e)),
            };
        }
    };

    let matched: Vec<&FavoriteEntry> = after
        .entries
        .iter()
        .filter(|e| e.series_id == series_id)
        .collect();
    let present = !matched.is_empty();
    let on_shelf = matched.iter().any(|e| e.on_shelf);
    let confirmed = after.complete && if favorite { on_shelf } else { !present };
    // For shelf-backed toggle operations, trust a clean shelf readback even if an unrelated folder timed out.
    let had_folders_before = before
        .entries
        .iter()
        .any(|e| e.series_id == series_id && !e.folder_ids.is_empty());
    let effective_ok = if favorite {
        on_shelf
    } else {
        confirmed || (write_err.is_none() && after.shelf_ok && !present && !had_folders_before)
    };
    let effective_active = if effective_ok {
        favorite
    } else if after.complete {
        present
    } else if favorite {
        present
    } else {
        true
    };
    if !effective_ok {
        eprintln!(
            "[CloudSync] set_account_favorite unconfirmed sid={series_id} favorite={favorite} write_err={write_err:?} after_complete={} shelf_ok={} present={present} on_shelf={on_shelf} warning={:?}",
            after.complete, after.shelf_ok, after.warning
        );
    }
    ReactionActionResult {
        ok: effective_ok,
        signed_in: true,
        active: effective_active,
        confirmed,
        error: if effective_ok {
            None
        } else {
            Some(write_err.unwrap_or_else(|| {
                if favorite {
                    "加入收藏结果未确认，请稍后重试".to_string()
                } else {
                    "取消收藏结果未确认，请稍后重试".to_string()
                }
            }))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_series_like_payload_matching_contract() {
        let bytes = build_series_like_payload("7412345678901234567", Some("7498765432109876543"), true).unwrap();
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["action_type"], 3);
        assert_eq!(v["object_type"], 6);
        assert_eq!(v["object_id"], "7498765432109876543");
        assert_eq!(v["book_id"], "7412345678901234567");
        assert_eq!(v["video_id"], "7498765432109876543");

        let unlike = build_series_like_payload("7412345678901234567", None, false).unwrap();
        let u: Value = serde_json::from_slice(&unlike).unwrap();
        assert_eq!(u["action_type"], 4);
        assert_eq!(u["object_id"], "7412345678901234567");
    }

    #[test]
    fn preserves_19_digit_folder_id_in_raw_json_payloads() {
        let fid = "7456789012345678901";
        let detail = String::from_utf8(build_folder_detail_payload(fid, 20, 10).unwrap()).unwrap();
        assert!(detail.contains(&format!(r#""folder_id":{fid}"#)));
        assert!(!detail.contains(&format!(r#""folder_id":"{fid}""#)));

        let remove = String::from_utf8(
            build_folder_remove_payload("7411111111111111111", &[fid.to_string()], 4, 5).unwrap(),
        )
        .unwrap();
        assert!(remove.contains(&format!(r#""folder_id":{fid}"#)));
        assert!(remove.contains(r#""operate_type":2"#));
        assert!(remove.contains(r#""content_type":4"#));
        assert!(remove.contains(r#""book_type":5"#));
    }

    #[test]
    fn parses_shelf_folders_and_likes_with_large_integers() {
        let shelf = json!({
            "code": 0,
            "data": {
                "video_shelf_info": [
                    { "video_data": { "series_id": 7456789012345678901u64, "title": "测试剧" }, "book_type": 2, "content_type": 1 }
                ]
            }
        });
        let parsed_shelf = parse_shelf_favorites(&shelf).unwrap();
        assert_eq!(parsed_shelf.len(), 1);
        assert_eq!(parsed_shelf[0].series_id, "7456789012345678901");
        assert!(parsed_shelf[0].on_shelf);

        let empty_shelf = json!({ "code": 0, "data": { "video_shelf_info": null } });
        assert!(parse_shelf_favorites(&empty_shelf).unwrap().is_empty());

        let folder = json!({
            "code": 0,
            "data": {
                "items": [{
                    "item_id": 7499999999999999999u64,
                    "book_type": 5,
                    "content_type": 4,
                    "video_detail": {
                        "video_data": { "series_id": 7456789012345678901u64 }
                    }
                }],
                "has_more": false
            }
        });
        let (items, has_more, _) = parse_folder_items(&folder, "7488888888888888888");
        assert!(!has_more);
        assert_eq!(items[0].series_id, "7456789012345678901");
        assert_eq!(items[0].item_id, "7499999999999999999");

        let merged = merge_favorite_entries(parsed_shelf, items);
        assert_eq!(merged.len(), 1);
        assert!(merged[0].on_shelf);
        assert_eq!(merged[0].folder_ids, vec!["7488888888888888888"]);
        assert_eq!(merged[0].memberships[0].content_type, 4);
        assert_eq!(merged[0].memberships[0].book_type, 5);

        let likes = json!({
            "code": 0,
            "data": {
                "mixed_data_list": [{
                    "video_data": {
                        "video_detail": { "series_id_str": "7412345678901234567" }
                    }
                }],
                "has_more": true,
                "next_offset": 100
            }
        });
        let (like_ids, more, next) = parse_liked_series_ids(&likes);
        assert_eq!(like_ids, vec!["7412345678901234567"]);
        assert!(more);
        assert_eq!(next, 100);
    }

    #[test]
    fn checks_nested_data_error_code_and_message() {
        assert!(check_account_payload_ok(&json!({"code": 0, "data": {"error_code": 0}}), "/test").is_ok());
        assert!(check_account_payload_ok(&json!({"code": 0, "message": "请求成功", "data": {}}), "/test").is_ok());
        assert!(check_account_payload_ok(&json!({"message": "请求成功", "data": {}}), "/test").is_ok());
        assert!(check_account_payload_ok(&json!({"code": 0, "data": {"error_code": 1001}}), "/test").is_err());
        assert!(check_account_payload_ok(&json!({"code": 1002, "message": "未登录"}), "/test").is_err());
        assert!(check_account_payload_ok(&json!({"message": "error", "data": {"description": "未登录"}}), "/test").is_err());
    }

    #[test]
    fn builds_and_merges_cloud_watch_history_correctly() {
        let sid = "7456789012345678901";
        let vid = "7498765432109876543";
        let upsert = String::from_utf8(
            build_history_upsert_payload(sid, vid, 5, 45_000, 1_700_000_000_000, 1_700_000_001_000).unwrap(),
        )
        .unwrap();
        assert!(upsert.contains(&format!(r#""book_id":{sid}"#)));
        assert!(upsert.contains(&format!(r#""vid":{vid}"#)));
        assert!(upsert.contains(r#""is_delete":false"#));

        let del = String::from_utf8(
            build_history_delete_payload(
                &[HistoryDeleteEntry {
                    series_id: sid.to_string(),
                    vid: vid.to_string(),
                    vid_index: 5,
                    current_time: 45.0,
                    updated_at: 1_700_000_000_000,
                }],
                1_700_000_002_000,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(del.contains(&format!(r#""book_id":{sid}"#)));
        assert!(del.contains(r#""is_delete":true,"use_soft_delete":true"#));

        let hist_json = json!({
            "code": 0,
            "data": {
                "has_more": false,
                "data_list": [
                    {
                        "book_id": 7456789012345678901u64,
                        "series_title": "测试短剧A",
                        "series_cover_url": "https://p3.douyinpic.com/a.jpg",
                        "vid": 7498765432109876543u64,
                        "vid_index": 3,
                        "current_play_position": 12000,
                        "duration": 90000,
                        "episode_cnt": 60,
                        "read_timestamp_ms": 1700000000000u64,
                        "is_delete": false
                    },
                    {
                        "book_id": 7456789012345678999u64,
                        "series_title": "已删剧集",
                        "vid": 7498765432109876999u64,
                        "vid_index": 1,
                        "is_delete": true
                    }
                ]
            }
        });
        let (hist_rows, has_more) = parse_read_history_payload(&hist_json).unwrap();
        assert!(!has_more);
        assert_eq!(hist_rows.len(), 1);
        assert_eq!(hist_rows[0].series_id, sid);

        let prog_json = json!({
            "code": 0,
            "data": {
                "video_data": [
                    {
                        "book_id": 7456789012345678901u64,
                        "vid": 7498765432109876544u64,
                        "vid_index": 4,
                        "current_play_position": 25000,
                        "duration": 95000,
                        "read_timestamp_ms": 1700000005000u64
                    },
                    {
                        "book_id": 7456789012345678999u64,
                        "vid": 7498765432109876999u64,
                        "vid_index": 1,
                        "current_play_position": 5000,
                        "read_timestamp_ms": 1700000009000u64
                    }
                ]
            }
        });
        let prog_rows = parse_read_progress_history_payload(&prog_json).unwrap();
        let merged = merge_cloud_watch_history(Some(hist_rows), Some(prog_rows));
        // Deleted series 7456789012345678999 must not be resurrected; existing series gets newer ep 4 while preserving title/cover/total
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].series_id, sid);
        assert_eq!(merged[0].series_title, "测试短剧A");
        assert_eq!(merged[0].cover, "https://p3.douyinpic.com/a.jpg");
        assert_eq!(merged[0].vid_index, 4);
        assert_eq!(merged[0].total, 60);
        assert_eq!(merged[0].current_time, 25.0);
    }
}
