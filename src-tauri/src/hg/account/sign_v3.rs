// SPDX-License-Identifier: GPL-3.0-only
// V3 request signing (x-gorgon / helios / xmxor / AesV3 / medusa).

use crate::hg::device::DeviceIdentity;
use crate::hg::sm3::sm3;
use base64::{engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD}, Engine as _};
use md5::{Digest as _, Md5};
use rand::RngCore;
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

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

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1_700_000_000_000)
}

pub(super) fn rand_u32() -> u32 {
    let mut b = [0u8; 4];
    rand::thread_rng().fill_bytes(&mut b);
    u32::from_le_bytes(b)
}

pub(super) fn md5_bytes(data: &[u8]) -> [u8; 16] {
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

pub(super) fn branch_of(query: &str, body_md5: &[u8; 16], khronos: u32) -> u32 {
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

pub(super) fn x_gorgon(query: &str, body: Option<&[u8]>, ts: u32, random: u16) -> String {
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

pub(super) fn helios_v3(khronos: u32) -> String {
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

pub(super) fn build_medusa_v3(query: &str, body: Option<&[u8]>, khronos: u32, identity: &DeviceIdentity, version_name: &str) -> String {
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

