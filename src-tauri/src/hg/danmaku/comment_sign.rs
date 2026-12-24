// Comment/danmaku request signing (x-gorgon / x-ladon / x-argus).

use crate::hg::sm3::sm3;
use aes::cipher::{block_padding::NoPadding, BlockEncryptMut, KeyIvInit};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use md5::{Digest as _, Md5};
use rand::RngCore;
use std::collections::VecDeque;

type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;

const ARGUS_KEY: [u8; 32] = [
    0xac, 0x1a, 0xda, 0xae, 0x95, 0xa7, 0xaf, 0x94, 0xa5, 0x11, 0x4a, 0xb3, 0xb3, 0xa9, 0x7d, 0xd8,
    0x00, 0x50, 0xaa, 0x0a, 0x39, 0x31, 0x4c, 0x40, 0x52, 0x8c, 0xae, 0xc9, 0x52, 0x56, 0xc2, 0x8c,
];

pub struct CommentSignHeaders {
    pub x_gorgon: String,
    pub x_khronos: String,
    pub x_ss_req_ticket: String,
    pub x_ss_stub: String,
    pub x_argus: String,
    pub x_ladon: String,
}

fn md5_bytes(data: &[u8]) -> [u8; 16] {
    let mut hasher = Md5::new();
    hasher.update(data);
    hasher.finalize().into()
}

fn pad16(data: &[u8]) -> Vec<u8> {
    let padding = 16 - (data.len() % 16);
    let mut out = Vec::with_capacity(data.len() + padding);
    out.extend_from_slice(data);
    out.resize(data.len() + padding, padding as u8);
    out
}

fn push_uvarint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7F) as u8;
        v >>= 7;
        if v != 0 {
            out.push(byte | 0x80);
        } else {
            out.push(byte);
            return;
        }
    }
}

fn reverse8(mut v: u8) -> u8 {
    v = ((v & 0xF0) >> 4) | ((v & 0x0F) << 4);
    v = ((v & 0xCC) >> 2) | ((v & 0x33) << 2);
    v = ((v & 0xAA) >> 1) | ((v & 0x55) << 1);
    v
}

pub fn new_device_id() -> String {
    let mut raw_bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut raw_bytes);
    let raw = u64::from_be_bytes(raw_bytes);
    (1_000_000_000_000_000_000u64 + (raw % 8_000_000_000_000_000_000u64)).to_string()
}

fn quote_plus(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn build_query(stamp_ms: u64, device_id: &str, install_id: &str) -> String {
    let ticket = stamp_ms.to_string();
    let mut pairs: Vec<(&str, &str)> = vec![
        ("_rticket", &ticket),
        ("ac", "wifi"),
        ("aid", "8662"),
        ("app_name", "novelread"),
        ("channel", "update_64"),
        ("device_brand", "Redmi"),
        ("device_id", device_id),
        ("device_platform", "android"),
        ("device_type", "25053RT47C"),
        ("dpi", "520"),
        ("iid", install_id),
        ("language", "zh"),
        ("manifest_version_code", "73532"),
        ("os", "android"),
        ("os_api", "36"),
        ("os_version", "16"),
        ("resolution", "1280*2772"),
        ("ssmix", "a"),
        ("update_version_code", "73532"),
        ("version_code", "73532"),
        ("version_name", "7.3.5.32"),
    ];
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    pairs
        .into_iter()
        .map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// X-Gorgon variant for comment/danmaku API.
/// Note: `box_arr[i] = box_arr[j]` is intentionally assignment (not swap) to match upstream.
pub fn comment_x_gorgon(raw_query: &str, stamp: u64, nonce: &[u8; 11]) -> String {
    let head2 = ((nonce[0] % 7) + 1) << 5;
    let head3 = 0xE0 | (nonce[1] & 0x0F);

    let mut seed = [0u8; 20];
    let digest = md5_bytes(raw_query.as_bytes());
    seed[0..4].copy_from_slice(&digest[0..4]);
    seed[12..16].copy_from_slice(&[0, 1, 7, 4]);
    seed[16..20].copy_from_slice(&(stamp as u32).to_be_bytes());

    let key = [0x4Au8, 0x00, 0x16, head3, 0x47, 0x6C, 0x00, head2];

    let mut box_arr = [0u8; 256];
    for (i, slot) in box_arr.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let mut j: u8 = 0;
    for i in 0..256 {
        j = j.wrapping_add(box_arr[i]).wrapping_add(key[i & 7]);
        box_arr[i] = box_arr[j as usize];
    }

    j = 0;
    for offset in 0..20 {
        let i = (offset + 1) & 0xFF;
        j = j.wrapping_add(box_arr[i]);
        box_arr[i] = box_arr[j as usize];
        let idx = box_arr[i].wrapping_add(box_arr[j as usize]) as usize;
        seed[offset] ^= box_arr[idx];
    }

    for i in 0..20 {
        let next = seed[(i + 1) % 20];
        seed[i] = reverse8(seed[i].rotate_left(4) ^ next) ^ 0xEB;
    }

    let mut out = [0u8; 26];
    out[0..6].copy_from_slice(&[0x84, 0x04, head2, head3, 0x00, 0x00]);
    out[6..26].copy_from_slice(&seed);
    hex::encode(out)
}

pub fn comment_ladon(aid: &str, timestamp: u64, prefix: &[u8; 4]) -> String {
    let mut md5_in = Vec::with_capacity(4 + aid.len());
    md5_in.extend_from_slice(prefix);
    md5_in.extend_from_slice(aid.as_bytes());
    let digest_hex = hex::encode(md5_bytes(&md5_in));
    let d = digest_hex.as_bytes();

    let mut left = u64::from_le_bytes(d[0..8].try_into().unwrap());
    let mut right = u64::from_le_bytes(d[8..16].try_into().unwrap());
    let mut queue = VecDeque::from([
        u64::from_le_bytes(d[16..24].try_into().unwrap()),
        u64::from_le_bytes(d[24..32].try_into().unwrap()),
    ]);

    let mut keys = [0u64; 34];
    for (i, slot) in keys.iter_mut().enumerate() {
        *slot = left;
        let mixed = right.rotate_right(8).wrapping_add(left) ^ (i as u64);
        queue.push_back(mixed);
        left = mixed ^ left.rotate_left(3);
        right = queue.pop_front().unwrap();
    }

    let plain = format!("{timestamp}-1611921764-3019");
    let mut data = pad16(plain.as_bytes());
    for chunk in data.chunks_exact_mut(16) {
        let mut bl = u64::from_le_bytes(chunk[0..8].try_into().unwrap());
        let mut br = u64::from_le_bytes(chunk[8..16].try_into().unwrap());
        for &key in &keys {
            br = key ^ bl.wrapping_add(br.rotate_right(8));
            bl = br ^ bl.rotate_left(3);
        }
        chunk[0..8].copy_from_slice(&bl.to_le_bytes());
        chunk[8..16].copy_from_slice(&br.to_le_bytes());
    }

    let mut out = Vec::with_capacity(4 + data.len());
    out.extend_from_slice(prefix);
    out.extend_from_slice(&data);
    BASE64.encode(out)
}

pub fn comment_argus(raw_query: &str, timestamp: u64, nonce: &[u8; 11]) -> String {
    let mut parts: Vec<u8> = Vec::with_capacity(256);

    let put_varint = |out: &mut Vec<u8>, field: u64, value: u64| {
        push_uvarint(out, field * 8);
        push_uvarint(out, value);
    };
    let put_bytes = |out: &mut Vec<u8>, field: u64, value: &[u8]| {
        push_uvarint(out, field * 8 + 2);
        push_uvarint(out, value.len() as u64);
        out.extend_from_slice(value);
    };

    put_varint(&mut parts, 1, 0x2020_0929u64 * 2);
    put_varint(&mut parts, 2, 2);
    let nonce_u32 = u32::from_le_bytes(nonce[6..10].try_into().unwrap());
    put_varint(&mut parts, 3, nonce_u32 as u64);
    put_bytes(&mut parts, 4, b"3019");
    put_bytes(&mut parts, 6, b"1611921764");
    put_bytes(&mut parts, 7, b"6.8.1.32");
    put_bytes(&mut parts, 8, b"v04.07.01-ml-android");
    put_varint(&mut parts, 9, 135_135_744);
    put_bytes(&mut parts, 10, &[0u8; 8]);
    put_varint(&mut parts, 12, timestamp.wrapping_mul(2));

    let body_hash = sm3(&[0u8; 16]);
    let query_hash = sm3(raw_query.as_bytes());
    put_bytes(&mut parts, 13, &body_hash[..6]);
    put_bytes(&mut parts, 14, &query_hash[..6]);

    let mut nested = vec![0x08u8, 2u8.wrapping_add((nonce[10] % 49).wrapping_mul(2))];
    for field in [2u64, 3, 4] {
        push_uvarint(&mut nested, field * 8);
        push_uvarint(&mut nested, 1_388_734);
    }
    put_bytes(&mut parts, 15, &nested);
    put_bytes(&mut parts, 20, b"none");
    put_varint(&mut parts, 21, 738);

    let mut data = pad16(&parts);

    let mut derive_in = Vec::with_capacity(68);
    derive_in.extend_from_slice(&ARGUS_KEY);
    derive_in.extend_from_slice(&[0x3C, 0xCC, 0x56, 0x7B]);
    derive_in.extend_from_slice(&ARGUS_KEY);
    let derived = sm3(&derive_in);

    let mut rounds = [0u64; 72];
    for i in 0..4 {
        rounds[i] = u64::from_le_bytes(derived[i * 8..i * 8 + 8].try_into().unwrap());
    }
    for i in 4..72 {
        let mut mixed = rounds[i - 1].rotate_right(3) ^ rounds[i - 3];
        mixed ^= mixed.rotate_right(1);
        let bit = (0x3DC9_4C3A_046D_678Bu64 >> ((i - 4) % 62)) & 1;
        rounds[i] = (!rounds[i - 4]) ^ mixed ^ bit ^ 3;
    }

    for chunk in data.chunks_exact_mut(16) {
        let mut left = u64::from_le_bytes(chunk[0..8].try_into().unwrap());
        let mut right = u64::from_le_bytes(chunk[8..16].try_into().unwrap());
        for &round in &rounds {
            let next = left ^ (right.rotate_left(1) & right.rotate_left(8)) ^ right.rotate_left(2) ^ round;
            left = right;
            right = next;
        }
        chunk[0..8].copy_from_slice(&left.to_le_bytes());
        chunk[8..16].copy_from_slice(&right.to_le_bytes());
    }

    let xor = [0xD0u8, 0x4F, 0xFD, 0xFF, 0xD0, 0x4F, 0xFD, 0xFF];
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= xor[i % 8];
    }

    let mut reversed = Vec::with_capacity(8 + data.len());
    reversed.extend_from_slice(&xor);
    reversed.extend_from_slice(&data);
    reversed.reverse();

    let mut container_raw = Vec::with_capacity(9 + reversed.len() + 2);
    container_raw.extend_from_slice(&[0xA6, 0xE7, 0x83, 0xEE, 0x70, 0x01, 0x10, 0x09, 0x18]);
    container_raw.extend_from_slice(&reversed);
    container_raw.extend_from_slice(&[0x56, 0x7B]);
    let mut container = pad16(&container_raw);

    let aes_key = md5_bytes(&ARGUS_KEY[..16]);
    let aes_iv = md5_bytes(&ARGUS_KEY[16..]);
    let enc = Aes128CbcEnc::new((&aes_key).into(), (&aes_iv).into());
    let plain_len = container.len();
    enc.encrypt_padded_mut::<NoPadding>(&mut container, plain_len)
        .expect("container is already padded to 16-byte multiple");

    let mut out = Vec::with_capacity(2 + container.len());
    out.extend_from_slice(&[0x3C, 0xCC]);
    out.extend_from_slice(&container);
    BASE64.encode(out)
}

pub fn sign_comment_headers(
    raw_query: &str,
    stamp: u64,
    nonce: &[u8; 11],
    aid: &str,
) -> CommentSignHeaders {
    let prefix: [u8; 4] = nonce[2..6].try_into().unwrap();
    CommentSignHeaders {
        x_gorgon: comment_x_gorgon(raw_query, stamp, nonce),
        x_khronos: stamp.to_string(),
        x_ss_req_ticket: (stamp.saturating_mul(1000)).to_string(),
        x_ss_stub: String::new(),
        x_argus: comment_argus(raw_query, stamp, nonce),
        x_ladon: comment_ladon(aid, stamp, &prefix),
    }
}

