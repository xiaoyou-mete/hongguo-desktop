// SPDX-License-Identifier: GPL-3.0-only
// V5 Medusa/Helios playback signing ported from hongguo-drama/src/native/playback-v5.js.

use super::sm3::sm3;
use base64::{engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD}, Engine as _};
use md5::{Digest as _, Md5};
use rand::RngCore;
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const MAGIC: [u8; 16] = [
    0x2d, 0x4b, 0x4f, 0xca, 0x49, 0x75, 0x0d, 0x43, 0x3f, 0xb5, 0xae, 0x2c, 0x22, 0x6d, 0xcc, 0x56,
];
const SIGN_KEY: [u8; 32] = [
    0xb2, 0x3c, 0x2a, 0x47, 0x0a, 0x20, 0xd1, 0x05, 0xdc, 0x3f, 0x8c, 0x44, 0x38, 0xf8, 0x27, 0x2e,
    0xd4, 0x6d, 0x6c, 0x89, 0xff, 0xdc, 0xde, 0xdd, 0x51, 0x08, 0x69, 0x8d, 0x26, 0xe9, 0x48, 0x9d,
];
const SBOX_HEX: &str = concat!(
    "53290fe9e51f316f90f74a7e034d367784ab49237cd0135cdc632c322fd3be0e",
    "2624a417ecd9151a7ff64f60730a87f9445ec6ada2f865d22b696c4188f24c0d",
    "f37b75510b939f6bc2fe6883e68bc8c722181ba0bdb08c9871b50c9a16b46eea",
    "8eed20ba4b8a14e0fcf1468dbbef05a93e5a9d7dcf06898635c1fd99f5de287a",
    "80c594daaab19b6279fbd75070cb52eb2555c456e39e7839853874e2f0013ac0",
    "b64742d8ca10e4b79c955de8b843ce4ed464a6a72ed508091c92e7b3eedd1e1d",
    "d12afac321618fa3d65f9167c982f43d66a53c6a1997585b346dbf9672ff37cd",
    "bc073b2dae11453304df00815476b2a13fccdb30b957a8acafe1274002485912",
    "38922563e36406d37a24100b7902a028044e218453c2a399199c9d13dc40c55b",
    "a67e502273850ebdc1a2e2188b8f2d9e3cb909b8c46a2a9f4a6dd93007eafa65",
    "b7b3a881aa908cc74f0ad76bbbb58617c37012ca05a469fd44e62eecf1e4272c",
    "e860c0ae5eadf99b20d8f0234174006f3f110d7657d01645d4eff8f71471cbfe",
    "1cb2f52648727bf3c9de55153e031b4d61757db63dbf7782eeafe9018a889136",
    "2fb14759ac32bab03b349aeb5a377c5156be4c8dfbe13a684bda39cf836697c8",
    "94545fe0f2491acea9fc6252f4ff1e0fe72bd2df6e67a7f635e5bcc6d1a5dd95",
    "1d89960887a18eb40c785cdb1f80ed42299333ab98cdd67f316cd54346585dcc",
    "d759fb722789b08807cc0fda293f7e5e1819bb0353517020b31d3d00374952be",
    "a2c421e862040a9ec892a05b266b7a0d0cc316f483b81af39715657ffe32ad8d",
    "e0c13077646035236ee5363e5f900e9a7cf850a81cd9960b6df73317226f99ea",
    "a6fff15cec34acb98246639b918ab2851466a7cdfc4ad1b52c2ae95a58d3734e",
    "47ddd5b7560193f644ef9c408b7dee39b4d6aabf4de761e3252d4c7ba3843187",
    "745d55e6a5db05d42b45caed43c0c5d0b64bfa9d94a4a9d8f2f0e1a108dcfd28",
    "8fd2bc1fc7bd675412138169cb09249875ba3b68cfb11180afae104fc9789571",
    "c6dfce02413886796ae21e3c488cc21b9f423a066c2eabf98e2fdeeb5776e4f5",
    "d09a515ba58cbbab3e37b09fd4f6d9244df80512e84cd7956be301cf64f1429d",
    "58577cc241f3a2c655144f81aaf95a4e108da894b38970561ae9002619fbbac9",
    "1fa922ed202bfc62cb08e0de2a7f3631435f8b47c8a3c563b4db4071ce74c46d",
    "a6fa696a9e282d1e825d663b93bfd56c48dce1884bb10fccea063929f746443f",
    "d830a4232e53da21a1f2d1bdfebc3a02c10a1b8ad31d04fd616590d272ac737e",
    "98eb33af60528716bee78ec0ee8699031177277d9cff32542c67caf5f4459168",
    "1335ae0e178f3409a7803db83892dde5b9b7f0c750e24aef077badd678a09b85",
    "0b84ec1597e4963cb5e675df1c0d6fb618496ecd76c35c798325590c2fb27a5e"
);
const HASH_TABLE: [u32; 64] = [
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

fn sbox_bytes() -> &'static [u8] {
    static SBOX: OnceLock<Vec<u8>> = OnceLock::new();
    SBOX.get_or_init(|| hex::decode(SBOX_HEX).expect("valid sbox hex"))
}

pub const DEFAULT_V5_FIELD21: i64 = 369;

fn device_token() -> &'static str {
    static TOKEN: OnceLock<String> = OnceLock::new();
    TOKEN.get_or_init(|| {
        let mut bytes = [0u8; 18];
        rand::thread_rng().fill_bytes(&mut bytes);
        format!("A{}", URL_SAFE_NO_PAD.encode(bytes))
    })
}

fn process_started_ms() -> i64 {
    static STARTED: OnceLock<i64> = OnceLock::new();
    *STARTED.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(1_700_000_000_000)
    })
}

fn random32() -> u32 {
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

fn write_varint64(out: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        out.push(((n & 127) as u8) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

enum Field<'a> {
    Sint(u64, i64),
    Float(u64, f32),
    Bytes(u64, &'a [u8]),
}

fn encode_proto(fields: &[Field<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for field in fields {
        match *field {
            Field::Sint(tag, value) => {
                write_varint64(&mut out, tag * 8);
                let zz = if value < 0 {
                    ((-value as u64) * 2) - 1
                } else {
                    (value as u64) * 2
                };
                write_varint64(&mut out, zz);
            }
            Field::Float(tag, value) => {
                write_varint64(&mut out, tag * 8 + 5);
                out.extend_from_slice(&value.to_le_bytes());
            }
            Field::Bytes(tag, bytes) => {
                if !bytes.is_empty() {
                    write_varint64(&mut out, tag * 8 + 2);
                    write_varint64(&mut out, bytes.len() as u64);
                    out.extend_from_slice(bytes);
                }
            }
        }
    }
    out
}

fn get_iv(initial: u32, bytes: &[u8]) -> u32 {
    let mut value = initial;
    for (i, &b) in bytes.iter().enumerate() {
        if (i & 1) == 0 {
            value = (value >> 4) ^ value ^ (value << 6) ^ (b as u32);
        } else {
            value = !((value >> 7) ^ value ^ ((b as u32) | (value << 12)));
        }
    }
    value
}

fn branch(query: &[u8; 32], body: &[u8; 16], ts: u32) -> u32 {
    get_iv(
        get_iv(get_iv(0x2023_0928, query), body),
        &ts.to_le_bytes(),
    ) & 15
}

fn sum_md5(bytes: &[u8]) -> u32 {
    let mut check: u32 = 0x2022_0420;
    for i in 0..12 {
        let temp = (check >> if (i & 1) == 0 { 3 } else { 5 }) ^ check;
        check = if (i & 1) == 0 {
            ((bytes[i] as u32) ^ (check << 7)) ^ temp
        } else {
            (!((bytes[i] as u32) | (check << 11))) ^ temp
        };
    }
    (check | 4) ^ 0x0100_0000
}

fn hash_f13(query: &[u8; 32], body: &[u8; 16], ts: u32) -> [u8; 20] {
    let seed: u32 = 0x9d4a_97c2;
    let count = seed.wrapping_add(ts);
    let mut table = [0u32; 64];
    for i in 0..64 {
        table[i] = HASH_TABLE[i].rotate_right(count.wrapping_add(1) & 31);
    }
    let shift = count.wrapping_add(2) & 7;
    let pad = [0xfau32, 0x45, 0x61, 0xd7].map(|v| (((v | (v << 8)) >> shift) & 255) as u8);

    let mut data = Vec::with_capacity(64);
    data.extend_from_slice(query);
    data.extend_from_slice(body);
    data.extend_from_slice(&ts.to_le_bytes());
    data.extend_from_slice(&pad);
    data.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xa0]);

    let mut schedule = Vec::with_capacity(128);
    for chunk in data.chunks_exact(4) {
        schedule.push(u32::from_be_bytes(chunk.try_into().unwrap()));
    }
    for i in 0..112 {
        let x = schedule[i + 1];
        let y = schedule[i + 14];
        let next = schedule[i]
            .wrapping_add(schedule[i + 9])
            .wrapping_add(x.rotate_left(14) ^ x.rotate_left(25) ^ (x >> 3))
            .wrapping_add(y.rotate_left(13) ^ y.rotate_left(15) ^ (y >> 10));
        schedule.push(next);
    }

    let initial: [u32; 8] = [
        0x7aba_4fc8,
        0x6716_6507,
        0x6403_fa00,
        0x340f_512f,
        984_304_912,
        3_005_047_866,
        2_874_125_293,
        2_152_413_264,
    ]
    .map(|v: u32| v.rotate_right(count & 31));

    let mut state = initial;
    for i in 0..96u32 {
        let base = seed.wrapping_add(i);
        let n1 = ((state[4] ^ state[0]) & state[1]) ^ state[4];
        let n2 = state[1].rotate_left(26) ^ state[1].rotate_left(21) ^ state[1].rotate_left(7);
        let n4 = schedule[(base & 127) as usize]
            .wrapping_add(n1)
            .wrapping_add(n2)
            .wrapping_add(table[(base & 63) as usize])
            .wrapping_add(state[6]);
        let n5 = state[3].rotate_left(30) ^ state[3].rotate_left(19) ^ state[3].rotate_left(10);
        let n6 = (state[3] & state[5]) | ((state[3] | state[5]) & state[2]);
        let old = state[7];
        state.rotate_right(1);
        state[7] = n5.wrapping_add(n6).wrapping_add(n4);
        state[0] = old.wrapping_add(n4);
    }

    let mut output = [0u8; 32];
    for i in 0..8 {
        output[i * 4..i * 4 + 4].copy_from_slice(&state[i].wrapping_add(initial[i]).to_be_bytes());
    }
    let mut folded = [0u8; 16];
    for i in 0..16 {
        folded[i] = output[i] ^ output[i + 16];
    }
    let mut res = [0u8; 20];
    res[..16].copy_from_slice(&folded);
    res[16..20].copy_from_slice(&(sum_md5(&folded) | 0x20).to_le_bytes());
    res
}

struct CarrierV5 {
    sbox: [u8; 256],
    con: [usize; 4],
    order: [usize; 16],
    keys: [[u8; 4]; 12],
}

impl CarrierV5 {
    fn new(key: &[u8; 16], ts: u32) -> Self {
        let word = (ts & 3) as usize;
        let all_sbox = sbox_bytes();
        let mut sbox = [0u8; 256];
        sbox.copy_from_slice(&all_sbox[word * 256..(word + 1) * 256]);
        let con = [
            [2, 0, 3, 1],
            [1, 3, 2, 0],
            [3, 2, 1, 0],
            [2, 3, 1, 0],
        ][word];
        let order = [
            [0, 9, 14, 15, 4, 13, 2, 7, 8, 1, 6, 3, 12, 5, 10, 11],
            [0, 9, 14, 11, 4, 13, 2, 3, 8, 1, 6, 15, 12, 5, 10, 7],
            [0, 9, 14, 3, 4, 13, 2, 15, 8, 1, 6, 11, 12, 5, 10, 7],
            [0, 9, 14, 15, 4, 13, 2, 3, 8, 1, 6, 11, 12, 5, 10, 7],
        ][word];
        let initial: u32 = [0xbbb5_de72, 0xd463_8d5b, 0x92a5_f73b, 0x89f8_a1c9][word];
        let init_le = initial.to_le_bytes();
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
                let temp = ((initial >> (rounds & 24)) as u8) ^ sbox[b as usize];
                b = sbox[c as usize];
                c = sbox[d as usize];
                d = sbox[a as usize];
                a = temp;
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
        Self {
            sbox,
            con,
            order,
            keys,
        }
    }

    fn block(&self, value: [u8; 16]) -> [u8; 16] {
        let mut rows = [[0u8; 4]; 4];
        for i in 0..4 {
            rows[i].copy_from_slice(&value[i * 4..i * 4 + 4]);
        }
        let add = |rows: &mut [[u8; 4]; 4], offset: usize| {
            for i in 0..4 {
                for j in 0..4 {
                    rows[i][j] ^= self.keys[offset + i][self.con[j]];
                }
            }
        };
        add(&mut rows, 0);
        for round in 1..=2 {
            let mut before = [[0u8; 4]; 4];
            for i in 0..4 {
                for j in 0..4 {
                    before[i][j] = self.sbox[rows[i][j] as usize];
                }
            }
            let mut flat = [0u8; 16];
            for (idx, &ci) in self.con.iter().enumerate() {
                flat[idx * 4..idx * 4 + 4].copy_from_slice(&before[ci]);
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
                        rows[i][j] = prev[self.con[j]];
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
            add(&mut rows, round * 4);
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
        let wire: [u8; 8] = [6, 5, 3, 4, 2, 7, 1, 0];
        let compact: [u8; 8] = [1, 7, 3, 6, 2, 0, 4, 5];
        let mut plaintext = [0u8; 32];
        for i in 0..31 {
            for j in 0..8 {
                plaintext[i] |= ((source[i * 8 + j] >> wire[j]) & 1) << compact[j];
            }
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
            for j in 0..8 {
                let at = 1 + i * 8 + j;
                out[at] = (out[at] & !(1 << wire[j])) | (((key[i] >> compact[j]) & 1) << wire[j]);
            }
        }
        out
    }
}

fn xmxor(data: &[u8], key: &[u8; 32]) -> Vec<u8> {
    let n = data.len();
    let mut encoded = vec![0u8; n];
    for i in 0..n {
        let at = (i * 4) & 28;
        let d0 = key[at];
        let d1 = key[at + 1];
        let rot = data[i].rotate_left(4);
        let mut value = (!rot.wrapping_add(d0)) ^ d1;
        value = value.rotate_left(3);
        encoded[n - i - 1] = !(value.wrapping_add(d1) ^ d0);
    }
    let last = encoded[n - 1] ^ encoded[n - 2];
    let first = encoded[0];
    encoded[0] = (!last).wrapping_add(first);
    encoded[1] = (encoded[0] ^ encoded[n - 1] ^ 254).wrapping_add(encoded[1]);
    encoded[2] = encoded[2]
        .wrapping_add(last.wrapping_sub(first) ^ encoded[1].rotate_left(3) ^ 2);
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

#[allow(clippy::too_many_arguments)]
fn medusa(
    query: &[u8; 32],
    f13: &[u8; 20],
    ts: u32,
    who: &HashMap<&str, &str>,
    field21: i64,
    now_ms: i64,
    r_msg: u32,
    nonce: u32,
    r_pack: u32,
    env_launch: i64,
    env_pid: i64,
    dev_token: &str,
    proc_started: i64,
) -> String {
    let flags = [0u8; 8];
    let device_id = who.get("device_id").copied().unwrap_or("");
    let os_version = who.get("os_version").copied().unwrap_or("12");
    let device_type = who.get("device_type").copied().unwrap_or("PGT-AN10");
    let brand = who
        .get("device_brand")
        .copied()
        .filter(|s| !s.is_empty())
        .unwrap_or("HONOR");
    let channel = who.get("channel").copied().unwrap_or("update_64");
    let version_name = who.get("version_name").copied().unwrap_or("7.4.3.32");

    let device = encode_proto(&[
        Field::Sint(1, 1),
        Field::Sint(2, 2),
        Field::Bytes(3, b"8662"),
        Field::Bytes(4, device_id.as_bytes()),
        Field::Bytes(5, dev_token.as_bytes()),
        Field::Bytes(6, b"!noperm!"),
        Field::Sint(7, -888_888),
        Field::Sint(8, -888_888),
        Field::Sint(9, 3),
        Field::Sint(10, -888_888),
        Field::Bytes(11, b"!notset!"),
        Field::Bytes(12, b"Asia/Shanghai,8"),
        Field::Bytes(13, b"zh_CN"),
        Field::Sint(14, 4),
        Field::Float(16, 0.0),
        Field::Float(17, 0.0),
        Field::Float(18, 0.0),
        Field::Float(19, 0.0),
        Field::Float(20, 0.0),
        Field::Float(21, 0.0),
        Field::Bytes(22, os_version.as_bytes()),
        Field::Sint(23, 41),
        Field::Sint(24, 36),
        Field::Sint(25, proc_started),
        Field::Sint(26, proc_started),
        Field::Sint(27, proc_started),
        Field::Sint(28, now_ms),
        Field::Sint(29, -1),
        Field::Bytes(30, device_type.as_bytes()),
        Field::Bytes(31, brand.as_bytes()),
        Field::Bytes(32, device_type.as_bytes()),
        Field::Bytes(33, device_type.as_bytes()),
        Field::Bytes(34, brand.as_bytes()),
        Field::Bytes(35, brand.as_bytes()),
        Field::Bytes(36, brand.as_bytes()),
        Field::Sint(38, 31),
    ]);
    let env_tail = encode_proto(&[
        Field::Sint(1, ts as i64),
        Field::Sint(2, -2),
        Field::Sint(4, 200),
    ]);
    let env = encode_proto(&[
        Field::Sint(1, env_launch),
        Field::Sint(2, 247_235_599),
        Field::Sint(3, 247_235_596),
        Field::Sint(5, 7),
        Field::Bytes(6, b"v04.10.03.04-bugfix"),
        Field::Sint(7, env_pid),
        Field::Bytes(8, channel.as_bytes()),
        Field::Bytes(12, &device),
        Field::Bytes(13, &env_tail),
        Field::Bytes(14, version_name.as_bytes()),
    ]);
    let nested15 = encode_proto(&[
        Field::Sint(1, 305),
        Field::Sint(2, 4),
        Field::Sint(3, 694_367),
        Field::Sint(5, 1_621_072_674),
    ]);
    let message = encode_proto(&[
        Field::Bytes(1, &MAGIC),
        Field::Sint(2, 5),
        Field::Sint(3, r_msg as i64),
        Field::Bytes(4, b"8662"),
        Field::Bytes(5, device_id.as_bytes()),
        Field::Bytes(6, b"646637794"),
        Field::Bytes(7, version_name.as_bytes()),
        Field::Bytes(8, b"v04.10.03-ml-android"),
        Field::Sint(9, 0x040a_0300),
        Field::Bytes(10, &flags),
        Field::Sint(12, ts as i64),
        Field::Bytes(13, f13),
        Field::Bytes(14, &query[..6]),
        Field::Bytes(15, &nested15),
        Field::Bytes(16, dev_token.as_bytes()),
        Field::Sint(17, ts as i64),
        Field::Bytes(20, b"none"),
        Field::Sint(21, field21),
        Field::Bytes(23, &env),
        Field::Bytes(
            24,
            br#"{"cmr":16777216,"cmr2":16777216,"un_h":11,"vpn":0,"kd":0,"dyn":"","do":1,"tk":true}"#,
        ),
    ]);

    let high = (nonce >> 16) & 255;
    let mut hash_in = Vec::with_capacity(68);
    hash_in.extend_from_slice(&SIGN_KEY);
    hash_in.extend_from_slice(&nonce.to_le_bytes());
    hash_in.extend_from_slice(&SIGN_KEY);
    let hash = sm3(&hash_in);

    let seed = (!(((high << 11) | (nonce >> 24)) ^ (high >> 5) ^ high)).to_le_bytes();
    let xored = xmxor(&message, &hash);
    let mut transformed = Vec::with_capacity(8 + xored.len());
    transformed.extend_from_slice(&flags);
    transformed.extend_from_slice(&xored);
    transformed.reverse();
    for i in 0..transformed.len() {
        transformed[i] ^= seed[(!i) & 3];
    }

    let check = 0x1800_0001u32
        | (((query[0] as u32) & 63) << 14)
        | (((f13[0] as u32) & 63) << 8);
    let mut packed = Vec::with_capacity(11 + transformed.len());
    packed.push(0xca);
    packed.extend_from_slice(&r_pack.to_le_bytes());
    packed.extend_from_slice(&check.to_le_bytes());
    packed.extend_from_slice(&transformed);
    packed.push((nonce >> 16) as u8);
    packed.push((nonce >> 24) as u8);

    let carrier = CarrierV5::new(&md5_bytes(&SIGN_KEY[..16]), ts);
    let encrypted = carrier.encrypt(&packed, &md5_bytes(&SIGN_KEY[16..]));

    let mut prefix = [0u8; 20];
    prefix[0..4].copy_from_slice(&5u32.to_le_bytes());
    prefix[4..20].copy_from_slice(&MAGIC);
    let time_le = ts.to_le_bytes();
    for i in 0..20 {
        prefix[i] ^= time_le[i & 3];
    }

    let mut out = Vec::with_capacity(24 + encrypted.len());
    out.extend_from_slice(&prefix);
    out.push((nonce & 255) as u8);
    out.push(((nonce >> 8) & 255) as u8);
    out.push(0);
    out.push(1);
    out.extend_from_slice(&encrypted);
    BASE64.encode(&out)
}

pub fn helios_deterministic(ts: u32, nonce_u32: u32) -> String {
    let nonce = nonce_u32.to_le_bytes();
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
        let mut value = b8.rotate_right(8).wrapping_add(b0) ^ i;
        words.push_back(value);
        value ^= b0.rotate_right(61);
        table.push(value);
        b0 = value;
        b8 = words.pop_front().unwrap();
    }

    let text = format!("{ts}-646637794-8662");
    let padding = 16 - (text.len() % 16);
    let mut data = Vec::with_capacity(text.len() + padding);
    data.extend_from_slice(text.as_bytes());
    data.resize(text.len() + padding, padding as u8);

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
    BASE64.encode(&out)
}

/// Match JS `encodeURIComponent(value).replace(/[!'()]/g, ...)`:
/// Keeps A-Z a-z 0-9 - _ . ~ * literal, percent-encodes everything else uppercase.
pub fn encode_query_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'*');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn encode_query(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode_query_component(k), encode_query_component(v)))
        .collect::<Vec<_>>()
        .join("&")
}

pub struct SignedV5 {
    pub url: String,
    pub headers: HashMap<String, String>,
}

pub fn sign_playback_v5(
    base: &str,
    values: &[(String, String)],
    body: Option<&[u8]>,
    now_ms: u64,
    field21: i64,
) -> Result<SignedV5, String> {
    let ts = (now_ms / 1000) as u32;
    let body_hash = match body {
        Some(b) => md5_bytes(b),
        None => md5_bytes(&[]),
    };

    let mut base_pairs: Vec<(String, String)> = values.to_vec();
    for (k, v) in &mut base_pairs {
        if k == "ts" {
            *v = ts.to_string();
        }
    }

    let who: HashMap<&str, &str> = base_pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();

    for offset in 0..1024u64 {
        let ticket = (now_ms + offset).to_string();
        let mut pairs = base_pairs.clone();
        if let Some(existing) = pairs.iter_mut().find(|(k, _)| k == "_rticket") {
            existing.1 = ticket;
        } else {
            pairs.push(("_rticket".to_string(), ticket));
        }
        let query = encode_query(&pairs);
        let query_hash = sm3(query.as_bytes());
        if branch(&query_hash, &body_hash, ts) != 12 {
            continue;
        }
        let f13 = hash_f13(&query_hash, &body_hash, ts);
        let mut headers = HashMap::new();
        headers.insert("x-khronos".to_string(), ts.to_string());
        headers.insert("x-helios".to_string(), helios_deterministic(ts, random32()));
        let env_launch = (random32() % 21) as i64 + 100;
        let env_pid = (random32() % 2000) as i64 + 10001;
        headers.insert(
            "x-medusa".to_string(),
            medusa(
                &query_hash,
                &f13,
                ts,
                &who,
                field21,
                now_ms as i64,
                random32(),
                random32(),
                random32(),
                env_launch,
                env_pid,
                device_token(),
                process_started_ms(),
            ),
        );
        if body.is_some() {
            headers.insert("x-ss-stub".to_string(), hex::encode_upper(body_hash));
        }
        return Ok(SignedV5 {
            url: format!("{base}?{query}"),
            headers,
        });
    }

    Err("Unable to select V5 playback signature branch within 1024 tickets".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v5_branch_and_medusa_structure() {
        let pairs = vec![
            ("aid".into(), "8662".into()),
            ("app_name".into(), "novelread".into()),
            ("version_code".into(), "74532".into()),
            ("version_name".into(), "7.4.5.32".into()),
            ("channel".into(), "update_64".into()),
            ("device_platform".into(), "android".into()),
            ("device_type".into(), "25053RT47C".into()),
            ("device_brand".into(), "Redmi".into()),
            ("os_version".into(), "16".into()),
            ("iid".into(), "123456789".into()),
            ("cdid".into(), "11111111-2222-3333-4444-555555555555".into()),
            ("device_id".into(), "987654321".into()),
        ];
        let signed = sign_playback_v5(
            "https://reading.snssdk.com/novel/player/multi_video_model/preload/v1",
            &pairs,
            None,
            1_750_000_000_000,
            DEFAULT_V5_FIELD21,
        )
        .expect("v5 sign should succeed");
        assert!(signed.headers.contains_key("x-medusa"));
        assert!(signed.headers.contains_key("x-helios"));
        assert!(signed.headers.contains_key("x-khronos"));
        assert!(device_token().starts_with('A'));
    }
}
