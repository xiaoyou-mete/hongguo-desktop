// MP4 box parsing, CENC sample encryption metadata, in-place CTR decryption, and moov rebuild.

use ctr::cipher::{InnerIvInit, StreamCipher};
use std::collections::HashMap;

type Aes128Ctr = ctr::Ctr128BE<aes::Aes128>;

pub(super) fn is_container_box(typ: &[u8; 4]) -> bool {
    matches!(
        typ,
        b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"edts" | b"dinf" | b"udta" | b"meta"
    )
}


#[derive(Clone)]
pub(super) struct Mp4Box {
    pub(super) typ: [u8; 4],
    pub(super) off: usize,
    pub(super) size: usize,
    hdr: usize,
    pub(super) children: Option<Vec<Mp4Box>>,
}

pub(super) fn read_u32_be(data: &[u8], off: usize) -> u32 {
    u32::from_be_bytes(data[off..off + 4].try_into().unwrap())
}

pub(super) fn read_u64_be(data: &[u8], off: usize) -> u64 {
    u64::from_be_bytes(data[off..off + 8].try_into().unwrap())
}

pub(super) fn read_u16_be(data: &[u8], off: usize) -> u16 {
    u16::from_be_bytes(data[off..off + 2].try_into().unwrap())
}

pub(super) fn parse_boxes(data: &[u8], start: usize, end: usize) -> Vec<Mp4Box> {
    let mut boxes = Vec::new();
    let mut off = start;
    while off + 8 <= end {
        let raw_size = read_u32_be(data, off) as usize;
        let mut typ = [0u8; 4];
        typ.copy_from_slice(&data[off + 4..off + 8]);
        let (size, hdr) = if raw_size == 1 {
            if off + 16 > end {
                break;
            }
            (read_u64_be(data, off + 8) as usize, 16)
        } else if raw_size == 0 {
            (end - off, 8)
        } else {
            (raw_size, 8)
        };
        if size < hdr || off + size > end {
            break;
        }
        let children = if is_container_box(&typ) {
            let child_start = if &typ == b"meta" {
                off + hdr + 4
            } else {
                off + hdr
            };
            if child_start <= off + size {
                Some(parse_boxes(data, child_start, off + size))
            } else {
                None
            }
        } else {
            None
        };
        boxes.push(Mp4Box {
            typ,
            off,
            size,
            hdr,
            children,
        });
        off += size;
    }
    boxes
}

pub(super) fn find_box<'a>(boxes: &'a [Mp4Box], typ: &[u8; 4]) -> Option<&'a Mp4Box> {
    boxes.iter().find(|b| &b.typ == typ)
}

pub(super) fn collect_boxes<'a>(boxes: &'a [Mp4Box], typ: &[u8; 4], out: &mut Vec<&'a Mp4Box>) {
    for b in boxes {
        if let Some(children) = &b.children {
            collect_boxes(children, typ, out);
        }
        if &b.typ == typ {
            out.push(b);
        }
    }
}

pub(super) fn read_default_iv_size(data: &[u8], stbl: &Mp4Box) -> usize {
    let Some(children) = &stbl.children else {
        return 8;
    };
    let Some(stsd) = find_box(children, b"stsd") else {
        return 8;
    };
    if stsd.size < 16 {
        return 8;
    }
    let count = read_u32_be(data, stsd.off + 12) as usize;
    let mut p = stsd.off + 16;
    let end = stsd.off + stsd.size;
    for _ in 0..count {
        if p + 8 > end {
            break;
        }
        let esize = read_u32_be(data, p) as usize;
        if esize < 8 || p + esize > end {
            break;
        }
        let etyp = &data[p + 4..p + 8];
        if etyp == b"encv" || etyp == b"enca" {
            let hdr_size = if etyp == b"encv" { 78 } else { 28 };
            if p + 8 + hdr_size <= p + esize {
                let sub = parse_boxes(data, p + 8 + hdr_size, p + esize);
                if let Some(sinf) = find_box(&sub, b"sinf") {
                    let sinf_sub = parse_boxes(data, sinf.off + sinf.hdr, sinf.off + sinf.size);
                    if let Some(schi) = find_box(&sinf_sub, b"schi") {
                        let schi_sub = parse_boxes(data, schi.off + schi.hdr, schi.off + schi.size);
                        if let Some(tenc) = find_box(&schi_sub, b"tenc") {
                            if tenc.size >= tenc.hdr + 8 {
                                let iv_size = data[tenc.off + tenc.hdr + 7] as usize;
                                if iv_size == 8 || iv_size == 16 {
                                    return iv_size;
                                }
                            }
                        }
                    }
                }
            }
        }
        p += esize;
    }
    8
}

pub(super) struct AuxEntry {
    iv: Vec<u8>,
    subsamples: Option<Vec<(usize, usize)>>,
}

pub(super) fn parse_aux_entries(
    data: &[u8],
    start: usize,
    end: usize,
    count: usize,
    iv_size: usize,
    has_subsamples: bool,
) -> Vec<Option<AuxEntry>> {
    let mut entries = Vec::with_capacity(count);
    let mut p = start;
    for _ in 0..count {
        if p + iv_size > end {
            break;
        }
        let iv = data[p..p + iv_size].to_vec();
        p += iv_size;
        let subsamples = if has_subsamples {
            if p + 2 > end {
                break;
            }
            let sub_count = read_u16_be(data, p) as usize;
            p += 2;
            let mut subs = Vec::with_capacity(sub_count);
            for _ in 0..sub_count {
                if p + 6 > end {
                    break;
                }
                let clear = read_u16_be(data, p) as usize;
                let enc = read_u32_be(data, p + 2) as usize;
                p += 6;
                subs.push((clear, enc));
            }
            Some(subs)
        } else {
            None
        };
        entries.push(Some(AuxEntry { iv, subsamples }));
    }
    entries
}

pub(super) fn parse_track_encryption(data: &[u8], stbl: &Mp4Box, sample_count: usize) -> Vec<Option<AuxEntry>> {
    let iv_size = read_default_iv_size(data, stbl);
    let Some(children) = &stbl.children else {
        return Vec::new();
    };
    if let Some(senc) = find_box(children, b"senc") {
        if senc.size >= 16 {
            let flags = read_u32_be(data, senc.off + 8) & 0x00ff_ffff;
            let count = read_u32_be(data, senc.off + 12) as usize;
            return parse_aux_entries(
                data,
                senc.off + 16,
                senc.off + senc.size,
                count,
                iv_size,
                (flags & 2) != 0,
            );
        }
    }

    let (Some(saiz), Some(saio)) = (find_box(children, b"saiz"), find_box(children, b"saio")) else {
        return Vec::new();
    };
    let saiz_flags = read_u32_be(data, saiz.off + 8) & 0x00ff_ffff;
    let mut sp = saiz.off + 12;
    if (saiz_flags & 1) != 0 {
        sp += 8;
    }
    if sp + 5 > saiz.off + saiz.size {
        return Vec::new();
    }
    let default_size = data[sp] as usize;
    sp += 1;
    let count = read_u32_be(data, sp) as usize;
    sp += 4;
    let mut info_sizes = Vec::with_capacity(count);
    if default_size == 0 {
        for _ in 0..count {
            if sp >= saiz.off + saiz.size {
                break;
            }
            info_sizes.push(data[sp] as usize);
            sp += 1;
        }
    } else {
        info_sizes.resize(count, default_size);
    }

    let saio_ver = data[saio.off + 8];
    let saio_flags = read_u32_be(data, saio.off + 8) & 0x00ff_ffff;
    let mut op = saio.off + 12;
    if (saio_flags & 1) != 0 {
        op += 8;
    }
    if op + 4 > saio.off + saio.size {
        return Vec::new();
    }
    let entry_count = read_u32_be(data, op) as usize;
    op += 4;
    if entry_count < 1 {
        return Vec::new();
    }
    let base_offset = if saio_ver == 0 {
        if op + 4 > saio.off + saio.size {
            return Vec::new();
        }
        read_u32_be(data, op) as usize
    } else {
        if op + 8 > saio.off + saio.size {
            return Vec::new();
        }
        read_u64_be(data, op) as usize
    };
    if base_offset >= data.len() {
        return Vec::new();
    }

    let total_count = count.min(sample_count).min(info_sizes.len());
    let mut entries = Vec::with_capacity(total_count);
    let mut cursor = base_offset;
    for &info_size in info_sizes.iter().take(total_count) {
        if info_size < iv_size || cursor + info_size > data.len() {
            entries.push(None);
            cursor = cursor.saturating_add(info_size);
            continue;
        }
        let iv = data[cursor..cursor + iv_size].to_vec();
        let subsamples = if info_size > iv_size + 2 {
            let sub_count = read_u16_be(data, cursor + iv_size) as usize;
            let mut sub_pos = cursor + iv_size + 2;
            let mut subs = Vec::with_capacity(sub_count);
            for _ in 0..sub_count {
                if sub_pos + 6 > cursor + info_size {
                    break;
                }
                subs.push((read_u16_be(data, sub_pos) as usize, read_u32_be(data, sub_pos + 2) as usize));
                sub_pos += 6;
            }
            Some(subs)
        } else {
            None
        };
        entries.push(Some(AuxEntry { iv, subsamples }));
        cursor += info_size;
    }
    entries
}

pub(super) fn decrypt_sample_in_place(aes_cipher: &aes::Aes128, entry: &AuxEntry, sample: &mut [u8]) {
    if sample.is_empty() {
        return;
    }
    let mut iv16 = [0u8; 16];
    let n = entry.iv.len().min(16);
    iv16[..n].copy_from_slice(&entry.iv[..n]);
    let core = ctr::CtrCore::<aes::Aes128, ctr::flavors::Ctr128BE>::inner_iv_init(
        aes_cipher.clone(),
        &iv16.into(),
    );
    let mut cipher = Aes128Ctr::from_core(core);

    match &entry.subsamples {
        None => cipher.apply_keystream(sample),
        Some(subs) if subs.is_empty() => cipher.apply_keystream(sample),
        Some(subs) => {
            let mut offset = 0usize;
            for &(clear_bytes, enc_bytes) in subs {
                offset = offset.saturating_add(clear_bytes);
                if offset >= sample.len() {
                    break;
                }
                if enc_bytes > 0 {
                    let end = sample.len().min(offset.saturating_add(enc_bytes));
                    cipher.apply_keystream(&mut sample[offset..end]);
                    offset = end;
                }
            }
        }
    }
}

pub(super) fn prune_box(mut b: Mp4Box) -> Mp4Box {
    if let Some(children) = b.children {
        b.children = Some(
            children
                .into_iter()
                .filter(|c| !matches!(&c.typ, b"senc" | b"saio" | b"saiz" | b"sgpd" | b"sbgp"))
                .map(prune_box)
                .collect(),
        );
    }
    b
}

pub(super) fn serialize_box(b: &Mp4Box, data: &[u8], patches: &HashMap<usize, Vec<u8>>) -> Vec<u8> {
    if let Some(children) = &b.children {
        let mut body = Vec::new();
        if &b.typ == b"meta" && b.off + b.hdr + 4 <= data.len() {
            body.extend_from_slice(&data[b.off + b.hdr..b.off + b.hdr + 4]);
        }
        for c in children {
            body.extend_from_slice(&serialize_box(c, data, patches));
        }
        let mut out = Vec::with_capacity(b.hdr + body.len());
        if b.hdr == 8 {
            out.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
            out.extend_from_slice(&b.typ);
        } else {
            out.extend_from_slice(&1u32.to_be_bytes());
            out.extend_from_slice(&b.typ);
            out.extend_from_slice(&((16 + body.len()) as u64).to_be_bytes());
        }
        out.extend_from_slice(&body);
        out
    } else if let Some(patched) = patches.get(&b.off) {
        patched.clone()
    } else {
        data[b.off..b.off + b.size].to_vec()
    }
}

pub(super) fn rebuild_moov(data: &mut [u8], moov: &Mp4Box) -> Result<Vec<u8>, String> {
    let tree = prune_box(moov.clone());
    let mut patches: HashMap<usize, Vec<u8>> = HashMap::new();

    let mut stsd_boxes = Vec::new();
    if let Some(children) = &tree.children {
        collect_boxes(children, b"stsd", &mut stsd_boxes);
    }
    for b in stsd_boxes {
        let content = b.off + 8;
        let count = read_u32_be(data, content + 4) as usize;
        let mut p = content + 8;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let esize = read_u32_be(data, p) as usize;
            let etyp = &data[p + 4..p + 8];
            if etyp == b"encv" || etyp == b"enca" {
                let hdr_size = if etyp == b"encv" { 78 } else { 28 };
                let children = parse_boxes(data, p + 8 + hdr_size, p + esize);
                let new_type: [u8; 4] = if etyp == b"encv" {
                    let original = find_box(&children, b"sinf").and_then(|sinf| {
                        let s_sub = parse_boxes(data, sinf.off + sinf.hdr, sinf.off + sinf.size);
                        find_box(&s_sub, b"frma").and_then(|frma| {
                            if frma.size == frma.hdr + 4 {
                                let mut t = [0u8; 4];
                                t.copy_from_slice(&data[frma.off + frma.hdr..frma.off + frma.hdr + 4]);
                                Some(t)
                            } else {
                                None
                            }
                        })
                    });
                    let has_avc = children.iter().any(|c| &c.typ == b"avcC");
                    let has_hevc = children.iter().any(|c| &c.typ == b"hvcC");
                    let mut chosen = original.or_else(|| {
                        if has_avc && !has_hevc {
                            Some(*b"avc1")
                        } else if has_hevc && !has_avc {
                            Some(*b"hvc1")
                        } else {
                            None
                        }
                    }).ok_or_else(|| "无法识别加密视频编码类型".to_string())?;
                    // Apple WKWebView / AVFoundation requires hvc1 (not hev1) for HEVC hardware decode.
                    if &chosen == b"hev1" && has_hevc {
                        chosen = *b"hvc1";
                    }
                    if !matches!(&chosen, b"avc1" | b"avc3" | b"hvc1" | b"hev1") {
                        return Err("不支持的加密视频编码类型".to_string());
                    }
                    chosen
                } else {
                    *b"mp4a"
                };

                let mut full_entry = Vec::with_capacity(esize);
                full_entry.extend_from_slice(&[0u8; 4]);
                full_entry.extend_from_slice(&new_type);
                full_entry.extend_from_slice(&data[p + 8..p + 8 + hdr_size]);
                for child in &children {
                    if &child.typ != b"sinf" {
                        full_entry.extend_from_slice(&data[child.off..child.off + child.size]);
                    }
                }
                let entry_len = full_entry.len() as u32;
                full_entry[0..4].copy_from_slice(&entry_len.to_be_bytes());
                entries.push(full_entry);
            } else {
                entries.push(data[p..p + esize].to_vec());
            }
            p += esize;
        }

        let mut full_stsd = Vec::new();
        full_stsd.extend_from_slice(&data[b.off..content + 8]);
        full_stsd[12..16].copy_from_slice(&(entries.len() as u32).to_be_bytes());
        for entry in entries {
            full_stsd.extend_from_slice(&entry);
        }
        let stsd_len = full_stsd.len() as u32;
        full_stsd[0..4].copy_from_slice(&stsd_len.to_be_bytes());
        patches.insert(b.off, full_stsd);
    }

    let first = serialize_box(&tree, data, &patches);
    let delta = (moov.size as i64) - (first.len() as i64);
    let moov_end = moov.off + moov.size;

    let mut stco_offs = Vec::new();
    let mut co64_offs = Vec::new();
    if let Some(children) = &tree.children {
        let mut stcos = Vec::new();
        collect_boxes(children, b"stco", &mut stcos);
        for b in stcos {
            stco_offs.push(b.off);
        }
        let mut co64s = Vec::new();
        collect_boxes(children, b"co64", &mut co64s);
        for b in co64s {
            co64_offs.push(b.off);
        }
    }

    for off in stco_offs {
        let nc = read_u32_be(data, off + 12) as usize;
        for i in 0..nc {
            let pos = off + 16 + i * 4;
            let v = read_u32_be(data, pos) as usize;
            if v >= moov_end {
                let updated = ((v as i64) - delta) as u32;
                data[pos..pos + 4].copy_from_slice(&updated.to_be_bytes());
            }
        }
    }

    for off in co64_offs {
        let nc = read_u32_be(data, off + 12) as usize;
        for i in 0..nc {
            let pos = off + 16 + i * 8;
            let v = read_u64_be(data, pos) as usize;
            if v >= moov_end {
                let updated = ((v as i64) - delta) as u64;
                data[pos..pos + 8].copy_from_slice(&updated.to_be_bytes());
            }
        }
    }

    Ok(serialize_box(&tree, data, &patches))
}

