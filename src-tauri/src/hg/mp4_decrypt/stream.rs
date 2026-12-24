// Full-buffer MP4 decryption and incremental streaming decryption plan.

use super::boxes::{
    collect_boxes, decrypt_sample_in_place, find_box, parse_boxes, parse_track_encryption,
    read_u32_be, read_u64_be, rebuild_moov, AuxEntry,
};
use aes::cipher::KeyInit;

pub fn decrypt_mp4_buffer(mut data: Vec<u8>, key: &[u8; 16]) -> Result<Vec<u8>, String> {
    let total = data.len();
    let top = parse_boxes(&data, 0, total);
    let moov = find_box(&top, b"moov")
        .ok_or_else(|| "MP4 缺少 moov 结构".to_string())?
        .clone();

    struct SamplePlan {
        entries: Vec<(usize, usize, AuxEntry)>,
    }

    let mut plans = Vec::new();
    let mut stbls = Vec::new();
    collect_boxes(&top, b"stbl", &mut stbls);

    for stbl in stbls {
        let Some(children) = &stbl.children else {
            continue;
        };
        let Some(stsz) = find_box(children, b"stsz") else {
            continue;
        };
        let stco = find_box(children, b"stco");
        let co64 = find_box(children, b"co64");
        let Some(stsc) = find_box(children, b"stsc") else {
            continue;
        };
        if stco.is_none() && co64.is_none() {
            continue;
        }

        let sample_size = read_u32_be(&data, stsz.off + 12) as usize;
        let sample_count = read_u32_be(&data, stsz.off + 16) as usize;
        let mut sizes = Vec::with_capacity(sample_count);
        if sample_size == 0 {
            for i in 0..sample_count {
                sizes.push(read_u32_be(&data, stsz.off + 20 + i * 4) as usize);
            }
        } else {
            sizes.resize(sample_count, sample_size);
        }

        let (nc, chunk_offs) = if let Some(stco) = stco {
            let nc = read_u32_be(&data, stco.off + 12) as usize;
            let mut offs = Vec::with_capacity(nc);
            for i in 0..nc {
                offs.push(read_u32_be(&data, stco.off + 16 + i * 4) as usize);
            }
            (nc, offs)
        } else {
            let co64 = co64.unwrap();
            let nc = read_u32_be(&data, co64.off + 12) as usize;
            let mut offs = Vec::with_capacity(nc);
            for i in 0..nc {
                offs.push(read_u64_be(&data, co64.off + 16 + i * 8) as usize);
            }
            (nc, offs)
        };

        let ns = read_u32_be(&data, stsc.off + 12) as usize;
        let mut stsc_tab = Vec::with_capacity(ns);
        for i in 0..ns {
            stsc_tab.push((
                read_u32_be(&data, stsc.off + 16 + i * 12) as usize,
                read_u32_be(&data, stsc.off + 20 + i * 12) as usize,
            ));
        }

        let mut chunk_spc = vec![1usize; nc];
        for i in 0..stsc_tab.len() {
            let (fc, spc) = stsc_tab[i];
            let nxt = if i + 1 < stsc_tab.len() {
                stsc_tab[i + 1].0
            } else {
                nc + 1
            };
            if fc >= 1 {
                for ci in (fc - 1)..nc.min(nxt.saturating_sub(1)) {
                    chunk_spc[ci] = spc;
                }
            }
        }

        let mut aux_entries = parse_track_encryption(&data, stbl, sample_count);
        if aux_entries.is_empty() {
            continue;
        }

        let mut plan_entries = Vec::with_capacity(sample_count);
        let mut si = 0usize;
        for ci in 0..nc {
            if si >= sample_count {
                break;
            }
            let mut off = chunk_offs[ci];
            let spc = chunk_spc[ci];
            for _ in 0..spc {
                if si >= sample_count {
                    break;
                }
                let sz = sizes[si];
                if off + sz <= total && si < aux_entries.len() {
                    if let Some(entry) = aux_entries[si].take() {
                        plan_entries.push((off, sz, entry));
                    }
                }
                off += sz;
                si += 1;
            }
        }
        plans.push(SamplePlan {
            entries: plan_entries,
        });
    }

    let aes_cipher = aes::Aes128::new(key.into());
    for plan in plans {
        for (off, sz, entry) in plan.entries {
            decrypt_sample_in_place(&aes_cipher, &entry, &mut data[off..off + sz]);
        }
    }

    let new_moov = rebuild_moov(&mut data, &moov)?;

    let mut out = Vec::with_capacity(total);
    let mut off = 0usize;
    while off + 8 <= total {
        let raw_size = read_u32_be(&data, off) as usize;
        let typ = &data[off + 4..off + 8];
        let (size, hdr) = if raw_size == 1 {
            if off + 16 > total {
                break;
            }
            (read_u64_be(&data, off + 8) as usize, 16)
        } else if raw_size == 0 {
            (total - off, 8)
        } else {
            (raw_size, 8)
        };
        if size < hdr || off + size > total {
            break;
        }
        if typ == b"moov" {
            out.extend_from_slice(&new_moov);
        } else {
            out.extend_from_slice(&data[off..off + size]);
        }
        off += size;
    }

    Ok(out)
}

const MAX_STREAMING_MOOV_END: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoovPrefixStatus {
    Ready { moov_end: usize },
    NeedMore { moov_end: usize },
    Fallback,
}

/// Inspects a downloaded prefix of an MP4 file to determine whether `moov` appears
/// before `mdat` (fast-start layout suitable for progressive streaming decryption).
pub fn inspect_moov_prefix(prefix: &[u8], orig_total: usize) -> MoovPrefixStatus {
    let mut off = 0usize;
    while off + 8 <= prefix.len() {
        let raw_size = read_u32_be(prefix, off) as usize;
        let typ = &prefix[off + 4..off + 8];
        let (size, hdr) = if raw_size == 1 {
            if off + 16 > prefix.len() {
                return MoovPrefixStatus::Fallback;
            }
            (read_u64_be(prefix, off + 8) as usize, 16)
        } else if raw_size == 0 {
            (orig_total.saturating_sub(off), 8)
        } else {
            (raw_size, 8)
        };
        if size < hdr || off.saturating_add(size) > orig_total {
            return MoovPrefixStatus::Fallback;
        }
        if typ == b"moov" {
            let moov_end = off + size;
            if moov_end <= prefix.len() {
                return MoovPrefixStatus::Ready { moov_end };
            } else if moov_end <= MAX_STREAMING_MOOV_END {
                return MoovPrefixStatus::NeedMore { moov_end };
            } else {
                return MoovPrefixStatus::Fallback;
            }
        }
        if typ == b"mdat" {
            return MoovPrefixStatus::Fallback;
        }
        off += size;
    }
    MoovPrefixStatus::Fallback
}

struct StreamSample {
    out_off: usize,
    size: usize,
    entry: AuxEntry,
}

pub struct StreamingDecryptPlan {
    pub header_prefix: Vec<u8>,
    pub orig_moov_end: usize,
    pub delta: i64,
    pub out_total: usize,
    aes_cipher: aes::Aes128,
    samples: Vec<StreamSample>,
}

impl StreamingDecryptPlan {
    /// Builds a progressive decryption plan from a prefix covering `[0..moov_end]`.
    /// Returns `Err` if the file layout requires full-file buffering (caller should fall back).
    pub fn from_prefix(
        prefix: &[u8],
        orig_total: usize,
        key: &[u8; 16],
    ) -> Result<Self, String> {
        let MoovPrefixStatus::Ready { moov_end } = inspect_moov_prefix(prefix, orig_total) else {
            return Err("MP4 非 fast-start 布局".to_string());
        };

        let mut head = prefix[..moov_end].to_vec();
        let top = parse_boxes(&head, 0, moov_end);
        let moov = find_box(&top, b"moov")
            .ok_or_else(|| "MP4 缺少 moov 结构".to_string())?
            .clone();

        let mut raw_samples: Vec<(usize, usize, AuxEntry)> = Vec::new();
        let mut stbls = Vec::new();
        collect_boxes(&top, b"stbl", &mut stbls);

        for stbl in stbls {
            let Some(children) = &stbl.children else {
                continue;
            };
            let Some(stsz) = find_box(children, b"stsz") else {
                continue;
            };
            let stco = find_box(children, b"stco");
            let co64 = find_box(children, b"co64");
            let Some(stsc) = find_box(children, b"stsc") else {
                continue;
            };
            if stco.is_none() && co64.is_none() {
                continue;
            }

            // If this track uses saio pointing past `head`, fall back to full-buffer decrypt.
            if find_box(children, b"senc").is_none() {
                if let Some(saio) = find_box(children, b"saio") {
                    let saio_ver = head[saio.off + 8];
                    let saio_flags = read_u32_be(&head, saio.off + 8) & 0x00ff_ffff;
                    let mut op = saio.off + 12;
                    if (saio_flags & 1) != 0 {
                        op += 8;
                    }
                    if op + 4 <= saio.off + saio.size {
                        let entry_count = read_u32_be(&head, op) as usize;
                        op += 4;
                        if entry_count >= 1 {
                            let base_offset = if saio_ver == 0 && op + 4 <= saio.off + saio.size {
                                read_u32_be(&head, op) as usize
                            } else if saio_ver != 0 && op + 8 <= saio.off + saio.size {
                                read_u64_be(&head, op) as usize
                            } else {
                                usize::MAX
                            };
                            if base_offset >= head.len() {
                                return Err("saio 偏移超出头部缓冲".to_string());
                            }
                        }
                    }
                }
            }

            let sample_size = read_u32_be(&head, stsz.off + 12) as usize;
            let sample_count = read_u32_be(&head, stsz.off + 16) as usize;
            let mut sizes = Vec::with_capacity(sample_count);
            if sample_size == 0 {
                for i in 0..sample_count {
                    sizes.push(read_u32_be(&head, stsz.off + 20 + i * 4) as usize);
                }
            } else {
                sizes.resize(sample_count, sample_size);
            }

            let (nc, chunk_offs) = if let Some(stco) = stco {
                let nc = read_u32_be(&head, stco.off + 12) as usize;
                let mut offs = Vec::with_capacity(nc);
                for i in 0..nc {
                    offs.push(read_u32_be(&head, stco.off + 16 + i * 4) as usize);
                }
                (nc, offs)
            } else {
                let co64 = co64.unwrap();
                let nc = read_u32_be(&head, co64.off + 12) as usize;
                let mut offs = Vec::with_capacity(nc);
                for i in 0..nc {
                    offs.push(read_u64_be(&head, co64.off + 16 + i * 8) as usize);
                }
                (nc, offs)
            };

            let ns = read_u32_be(&head, stsc.off + 12) as usize;
            let mut stsc_tab = Vec::with_capacity(ns);
            for i in 0..ns {
                stsc_tab.push((
                    read_u32_be(&head, stsc.off + 16 + i * 12) as usize,
                    read_u32_be(&head, stsc.off + 20 + i * 12) as usize,
                ));
            }

            let mut chunk_spc = vec![1usize; nc];
            for i in 0..stsc_tab.len() {
                let (fc, spc) = stsc_tab[i];
                let nxt = if i + 1 < stsc_tab.len() {
                    stsc_tab[i + 1].0
                } else {
                    nc + 1
                };
                if fc >= 1 {
                    for ci in (fc - 1)..nc.min(nxt.saturating_sub(1)) {
                        chunk_spc[ci] = spc;
                    }
                }
            }

            let mut aux_entries = parse_track_encryption(&head, stbl, sample_count);
            if aux_entries.is_empty() {
                continue;
            }

            let mut si = 0usize;
            for ci in 0..nc {
                if si >= sample_count {
                    break;
                }
                let mut off = chunk_offs[ci];
                let spc = chunk_spc[ci];
                for _ in 0..spc {
                    if si >= sample_count {
                        break;
                    }
                    let sz = sizes[si];
                    if off < moov_end {
                        return Err("采样偏移位于 moov 之前".to_string());
                    }
                    if off + sz <= orig_total && si < aux_entries.len() {
                        if let Some(entry) = aux_entries[si].take() {
                            raw_samples.push((off, sz, entry));
                        }
                    }
                    off += sz;
                    si += 1;
                }
            }
        }

        let new_moov = rebuild_moov(&mut head, &moov)?;
        let delta = (moov.size as i64) - (new_moov.len() as i64);
        let out_total_i64 = (orig_total as i64) - delta;
        if out_total_i64 <= 0 {
            return Err("重建 MP4 长度异常".to_string());
        }
        let out_total = out_total_i64 as usize;

        let mut header_prefix = Vec::with_capacity(moov.off + new_moov.len());
        let mut off = 0usize;
        while off + 8 <= moov_end {
            let raw_size = read_u32_be(&head, off) as usize;
            let typ = &head[off + 4..off + 8];
            let (size, hdr) = if raw_size == 1 {
                if off + 16 > moov_end {
                    break;
                }
                (read_u64_be(&head, off + 8) as usize, 16)
            } else if raw_size == 0 {
                (moov_end - off, 8)
            } else {
                (raw_size, 8)
            };
            if size < hdr || off + size > moov_end {
                break;
            }
            if typ == b"moov" {
                header_prefix.extend_from_slice(&new_moov);
            } else {
                header_prefix.extend_from_slice(&head[off..off + size]);
            }
            off += size;
        }

        let expected_header_len = ((moov_end as i64) - delta) as usize;
        if header_prefix.len() != expected_header_len {
            return Err("重建头部长度与偏移差不一致".to_string());
        }

        let mut samples: Vec<StreamSample> = raw_samples
            .into_iter()
            .map(|(orig_off, size, entry)| StreamSample {
                out_off: ((orig_off as i64) - delta) as usize,
                size,
                entry,
            })
            .collect();
        samples.sort_by_key(|s| s.out_off);

        Ok(Self {
            header_prefix,
            orig_moov_end: moov_end,
            delta,
            out_total,
            aes_cipher: aes::Aes128::new(key.into()),
            samples,
        })
    }

    /// Decrypts all complete samples whose byte range fits within `buf[..raw_out_end]`,
    /// advancing `*next_sample_idx`. Returns the safe decrypted prefix length (`ready_end`).
    pub fn decrypt_available(
        &self,
        buf: &mut [u8],
        raw_out_end: usize,
        next_sample_idx: &mut usize,
    ) -> usize {
        let limit = raw_out_end.min(buf.len());
        while *next_sample_idx < self.samples.len() {
            let s = &self.samples[*next_sample_idx];
            let s_end = s.out_off.saturating_add(s.size);
            if s_end <= limit {
                decrypt_sample_in_place(&self.aes_cipher, &s.entry, &mut buf[s.out_off..s_end]);
                *next_sample_idx += 1;
            } else {
                break;
            }
        }
        if *next_sample_idx < self.samples.len() {
            limit.min(self.samples[*next_sample_idx].out_off)
        } else {
            limit
        }
    }
}

