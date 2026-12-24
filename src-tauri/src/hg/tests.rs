use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[tokio::test]
#[ignore]
async fn live_full_episode_and_stream_e2e() {
    let mut token_bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut token_bytes);
    let token = hex::encode(token_bytes);
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    let engine = Arc::new(HgEngine {
        client,
        devices: DeviceManager::new(),
        danmaku: DanmakuManager::new(None),
        token,
        port: OnceLock::new(),
        init_error: OnceLock::new(),
        episode_cache: Mutex::new(HashMap::new()),
        play_cache: Mutex::new(HashMap::new()),
        in_flight_play_info: Mutex::new(HashMap::new()),
        buffer_cache: Mutex::new(BufferCache::new()),
        active_streams: Mutex::new(HashMap::new()),
        in_flight_opens: Mutex::new(HashMap::new()),
    });
    let port = stream_server::start_stream_server(engine.clone())
        .await
        .expect("stream server should start");
    let _ = engine.port.set(port);

    let t0 = Instant::now();
    let list = engine
        .fetch_episodes("7716027118269778969")
        .await
        .expect("fetch_episodes should succeed");
    println!(
        "[BENCH] fetch_episodes (incl device reg): {} ms (episodes={})",
        t0.elapsed().as_millis(),
        list.episodes.len()
    );

    let ep16 = &list.episodes[15];
    let t1 = Instant::now();
    let play_info = fetch_play_url(&engine.client, &engine.devices, &ep16.vid)
        .await
        .expect("fetch_play_url should succeed");
    let top_tier = play_info.select_tier("auto").expect("has tier");
    println!(
        "[BENCH] fetch_play_url: {} ms | tiers={:?}",
        t1.elapsed().as_millis(),
        play_info
            .tiers
            .iter()
            .map(|t| format!("{}({} {}x{})", t.id, t.primary.codec, t.primary.width, t.primary.height))
            .collect::<Vec<_>>()
    );

    let t2 = Instant::now();
    let raw = download_media_parallel(&engine.client, &top_tier.primary.url, &top_tier.primary.user_agent)
        .await
        .unwrap();
    let raw_len = raw.len();
    println!(
        "[BENCH] parallel cdn download ({} bytes): {} ms",
        raw_len,
        t2.elapsed().as_millis()
    );

    if let Some(key) = top_tier.primary.content_key {
        let t3 = Instant::now();
        let dec = decrypt_mp4_buffer(raw, &key).expect("decrypt should succeed");
        println!(
            "[BENCH] decrypt_mp4_buffer ({} -> {} bytes): {} ms",
            raw_len,
            dec.len(),
            t3.elapsed().as_millis()
        );

        // Benchmark progressive streaming TTFB vs full completion & verify byte-for-byte match
        let ts = Instant::now();
        let stream = engine
            .open_episode_stream(&list.series_id, &ep16.vid, &top_tier.id)
            .await
            .expect("open_episode_stream should succeed");
        let t_open = ts.elapsed().as_millis();
        let is_prog = matches!(stream, EpisodeStream::Progressive(_));
        let first_chunk = stream
            .read_chunk(0, stream.total_len().saturating_sub(1), 64 * 1024)
            .await
            .expect("first chunk should be readable");
        let t_first = ts.elapsed().as_millis();
        let full_streamed = stream
            .wait_complete()
            .await
            .expect("progressive stream should complete");
        let t_done = ts.elapsed().as_millis();
        println!(
            "[BENCH_STREAM] progressive={is_prog} | open={} ms | first_64KB={} ms ({} bytes) | full_done={} ms",
            t_open,
            t_first,
            first_chunk.len(),
            t_done
        );
        assert_eq!(full_streamed.as_slice(), dec.as_slice(), "streamed bytes must match full decrypt byte-for-byte");
    }

    let ep17 = &list.episodes[16];
    let ep18 = &list.episodes[17];
    for tier in &play_info.tiers {
        let tq = Instant::now();
        let buf = engine
            .load_episode_buffer(&list.series_id, &ep16.vid, &tier.id)
            .await
            .unwrap_or_else(|e| panic!("tier {} failed: {}", tier.id, e));
        println!(
            "[BENCH_TIER] {} ({} {}x{}) -> {} bytes in {} ms | ftyp={:?}",
            tier.id,
            tier.primary.codec,
            tier.primary.width,
            tier.primary.height,
            buf.len(),
            tq.elapsed().as_millis(),
            std::str::from_utf8(&buf[4..8])
        );
    }
    let resolved = engine
        .resolve_stream(&list.series_id, &ep16.vid, Some("720p"), Some(&ep17.vid), Some(&ep18.vid))
        .await
        .expect("resolve_stream should succeed");
    println!(
        "[RUST_E2E] ep={} codec={} quality={} available={:?}",
        ep16.vid_index,
        resolved.codec,
        resolved.quality,
        resolved.available_qualities.iter().map(|q| &q.id).collect::<Vec<_>>()
    );

    let parsed = url::Url::parse(&resolved.stream_url).unwrap();
    let path_and_q = format!(
        "{}?{}",
        parsed.path(),
        parsed.query().unwrap_or("")
    );
    let mut sock = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let req = format!(
        "GET {path_and_q} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=0-1023\r\nConnection: close\r\n\r\n"
    );
    sock.write_all(req.as_bytes()).await.unwrap();
    let mut resp = Vec::new();
    sock.read_to_end(&mut resp).await.unwrap();
    let split = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let header_str = String::from_utf8_lossy(&resp[..split]);
    let body = &resp[split + 4..];
    println!("[RUST_E2E] stream status: {}", header_str.lines().next().unwrap_or(""));
    println!("[RUST_E2E] body_len={} box={:?}", body.len(), std::str::from_utf8(&body[4..8]));
    assert!(header_str.starts_with("HTTP/1.1 206 Partial Content"));
    assert_eq!(body.len(), 1024);
    assert_eq!(&body[4..8], b"ftyp");
}
