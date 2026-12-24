use super::*;

fn mk_box(typ: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
    out.extend_from_slice(typ);
    out.extend_from_slice(body);
    out
}

fn mk_full_box(typ: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut full = Vec::with_capacity(4 + body.len());
    let vf = ((version as u32) << 24) | (flags & 0x00ff_ffff);
    full.extend_from_slice(&vf.to_be_bytes());
    full.extend_from_slice(body);
    mk_box(typ, &full)
}

#[test]
fn streaming_decrypt_matches_full_decrypt_byte_for_byte() {
    let key = [0x11u8; 16];
    let ftyp = mk_box(b"ftyp", b"isom\x00\x00\x02\x00isom");

    // Build minimal encv -> avc1 stsd with sinf/frma/schi/tenc(iv_size=8)
    let frma = mk_box(b"frma", b"avc1");
    let mut tenc_body = vec![0u8; 20];
    tenc_body[3] = 8; // iv_size = 8 at offset hdr+7 (hdr=8, +4 ver/flags = 12, +3 = 15 -> index 7 from hdr)
    let tenc = mk_full_box(b"tenc", 0, 0, &tenc_body);
    let schi = mk_box(b"schi", &tenc);
    let mut sinf_body = Vec::new();
    sinf_body.extend_from_slice(&frma);
    sinf_body.extend_from_slice(&schi);
    let sinf = mk_box(b"sinf", &sinf_body);
    let avcc = mk_box(b"avcC", &[1, 66, 0, 30]);

    let mut encv_body = vec![0u8; 78];
    encv_body.extend_from_slice(&avcc);
    encv_body.extend_from_slice(&sinf);
    let encv = mk_box(b"encv", &encv_body);

    let mut stsd_body = Vec::new();
    stsd_body.extend_from_slice(&1u32.to_be_bytes());
    stsd_body.extend_from_slice(&encv);
    let stsd = mk_full_box(b"stsd", 0, 0, &stsd_body);

    // 3 samples of sizes 100, 150, 200
    let sample_sizes = [100usize, 150, 200];
    let mut stsz_body = Vec::new();
    stsz_body.extend_from_slice(&0u32.to_be_bytes());
    stsz_body.extend_from_slice(&(sample_sizes.len() as u32).to_be_bytes());
    for &sz in &sample_sizes {
        stsz_body.extend_from_slice(&(sz as u32).to_be_bytes());
    }
    let stsz = mk_full_box(b"stsz", 0, 0, &stsz_body);

    let mut stsc_body = Vec::new();
    stsc_body.extend_from_slice(&1u32.to_be_bytes());
    stsc_body.extend_from_slice(&1u32.to_be_bytes());
    stsc_body.extend_from_slice(&3u32.to_be_bytes());
    stsc_body.extend_from_slice(&1u32.to_be_bytes());
    let stsc = mk_full_box(b"stsc", 0, 0, &stsc_body);

    let mut senc_body = Vec::new();
    senc_body.extend_from_slice(&3u32.to_be_bytes());
    for i in 0..3u8 {
        senc_body.extend_from_slice(&[i + 1; 8]);
    }
    let senc = mk_full_box(b"senc", 0, 0, &senc_body);

    // Placeholder stco (1 chunk), then patch chunk offset to mdat payload start
    let mut stco_body = Vec::new();
    stco_body.extend_from_slice(&1u32.to_be_bytes());
    stco_body.extend_from_slice(&0u32.to_be_bytes());
    let stco = mk_full_box(b"stco", 0, 0, &stco_body);

    let mut stbl_body = Vec::new();
    stbl_body.extend_from_slice(&stsd);
    stbl_body.extend_from_slice(&stsz);
    stbl_body.extend_from_slice(&stsc);
    stbl_body.extend_from_slice(&stco);
    stbl_body.extend_from_slice(&senc);
    let stbl = mk_box(b"stbl", &stbl_body);
    let moov = mk_box(b"moov", &stbl);

    let mdat_payload_off = ftyp.len() + moov.len() + 8;
    let mut mp4 = Vec::new();
    mp4.extend_from_slice(&ftyp);
    mp4.extend_from_slice(&moov);

    // Patch stco chunk offset in mp4
    let stco_pos = mp4.windows(4).position(|w| w == b"stco").unwrap() - 4;
    mp4[stco_pos + 16..stco_pos + 20].copy_from_slice(&(mdat_payload_off as u32).to_be_bytes());

    let mdat_payload: Vec<u8> = (0..450).map(|i| (i % 251) as u8).collect();
    let mdat = mk_box(b"mdat", &mdat_payload);
    mp4.extend_from_slice(&mdat);

    let full_expected = decrypt_mp4_buffer(mp4.clone(), &key).expect("full decrypt");

    // Feed streaming plan with only ftyp+moov prefix, then dribble mdat 37 bytes at a time
    let prefix_len = ftyp.len() + moov.len();
    let plan = StreamingDecryptPlan::from_prefix(&mp4[..prefix_len], mp4.len(), &key)
        .expect("streaming plan");
    assert_eq!(plan.out_total, full_expected.len());

    let mut buf = vec![0u8; plan.out_total];
    buf[..plan.header_prefix.len()].copy_from_slice(&plan.header_prefix);
    let mut raw_pos = plan.orig_moov_end;
    let mut next_sample = 0usize;
    let mut ready_end = plan.header_prefix.len();

    while raw_pos < mp4.len() {
        let chunk_end = (raw_pos + 37).min(mp4.len());
        let out_start = ((raw_pos as i64) - plan.delta) as usize;
        let out_end = ((chunk_end as i64) - plan.delta) as usize;
        buf[out_start..out_end].copy_from_slice(&mp4[raw_pos..chunk_end]);
        let new_ready = plan.decrypt_available(&mut buf, out_end, &mut next_sample);
        assert!(new_ready >= ready_end);
        ready_end = new_ready;
        raw_pos = chunk_end;
    }
    assert_eq!(ready_end, plan.out_total);
    assert_eq!(buf, full_expected);
}
