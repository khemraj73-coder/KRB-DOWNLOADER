// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Minimal local HTTP/1.1 test server with Range support and fault injection.
#![allow(dead_code)]
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// (path, Range header) of every request received.
pub type Hits = Arc<Mutex<Vec<(String, Option<String>)>>>;

pub struct Server {
    pub addr: SocketAddr,
    pub data: Arc<Vec<u8>>,
    pub hits: Hits,
    pub etag: Arc<Mutex<String>>,
    flaky_left: Arc<AtomicUsize>,
    cut_left: Arc<AtomicUsize>,
}

pub fn test_data(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x1234_5678;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x & 0xff) as u8
        })
        .collect()
}

impl Server {
    pub async fn start(len: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let s = Server {
            addr,
            data: Arc::new(test_data(len)),
            hits: Arc::new(Mutex::new(Vec::new())),
            etag: Arc::new(Mutex::new("\"v1\"".into())),
            flaky_left: Arc::new(AtomicUsize::new(2)),
            cut_left: Arc::new(AtomicUsize::new(2)),
        };
        let (data, hits, etag, flaky, cut) = (
            s.data.clone(),
            s.hits.clone(),
            s.etag.clone(),
            s.flaky_left.clone(),
            s.cut_left.clone(),
        );
        tokio::spawn(async move {
            loop {
                let Ok((sock, _)) = listener.accept().await else {
                    break;
                };
                let (data, hits, etag, flaky, cut) = (
                    data.clone(),
                    hits.clone(),
                    etag.clone(),
                    flaky.clone(),
                    cut.clone(),
                );
                tokio::spawn(async move {
                    let _ = handle(sock, data, hits, etag, flaky, cut).await;
                });
            }
        });
        s
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    pub fn ranged_hits(&self, path: &str) -> Vec<String> {
        self.hits
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .filter_map(|(_, r)| r.clone())
            .collect()
    }
}

async fn handle(
    mut sock: TcpStream,
    data: Arc<Vec<u8>>,
    hits: Hits,
    etag: Arc<Mutex<String>>,
    flaky: Arc<AtomicUsize>,
    cut: Arc<AtomicUsize>,
) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = sock.read(&mut tmp).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    let mut lines = text.split("\r\n");
    let path = lines
        .next()
        .unwrap_or("")
        .split(' ')
        .nth(1)
        .unwrap_or("/")
        .to_string();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let range = headers.get("range").cloned();
    hits.lock().unwrap().push((path.clone(), range.clone()));
    let is_probe = range.as_deref() == Some("bytes=0-0");

    let simple = |status: &str, extra: &str, body: &[u8]| {
        let mut r = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n",
            body.len()
        )
        .into_bytes();
        r.extend_from_slice(body);
        r
    };
    match path.as_str() {
        "/404" => return sock.write_all(&simple("404 Not Found", "", b"nope")).await,
        "/redirect" => {
            return sock
                .write_all(&simple("302 Found", "Location: /file.bin\r\n", b""))
                .await
        }
        "/cookie" => {
            let ok = headers
                .get("cookie")
                .map(|c| c.contains("sid=abc"))
                .unwrap_or(false)
                && headers
                    .get("referer")
                    .map(|r| r == "https://ref.example/")
                    .unwrap_or(false);
            if !ok {
                return sock
                    .write_all(&simple("403 Forbidden", "", b"no cookie"))
                    .await;
            }
        }
        "/flaky.bin" if !is_probe && flaky.load(Ordering::SeqCst) > 0 => {
            flaky.fetch_sub(1, Ordering::SeqCst);
            return sock
                .write_all(&simple(
                    "503 Service Unavailable",
                    "Retry-After: 0\r\n",
                    b"busy",
                ))
                .await;
        }
        "/pl.m3u8" => {
            let body = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\nseg0.ts\n#EXTINF:4,\nseg1.ts\n#EXTINF:4,\nseg2.ts\n#EXT-X-ENDLIST\n";
            return sock
                .write_all(&simple(
                    "200 OK",
                    "Content-Type: application/vnd.apple.mpegurl\r\n",
                    body.as_bytes(),
                ))
                .await;
        }
        "/enc.m3u8" => {
            let body = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n#EXTINF:4,\nseg0.ts\n#EXT-X-ENDLIST\n";
            return sock.write_all(&simple("200 OK", "", body.as_bytes())).await;
        }
        p if p.starts_with("/seg") && p.ends_with(".ts") => {
            let n: usize = p[4..p.len() - 3].parse().unwrap_or(0);
            let third = data.len() / 3;
            let end = if n == 2 { data.len() } else { (n + 1) * third };
            return sock
                .write_all(&simple("200 OK", "", &data[n * third..end]))
                .await;
        }
        _ => {}
    }
    let supports_ranges = path != "/noranges.bin";
    let total = data.len() as u64;
    let etag_v = etag.lock().unwrap().clone();
    let mut extra = format!("ETag: {etag_v}\r\nAccept-Ranges: bytes\r\n");
    if path == "/gzip.bin" {
        extra.push_str("Content-Encoding: gzip\r\n");
    }
    if path == "/cd" {
        extra.push_str("Content-Disposition: attachment; filename=\"report final.pdf\"\r\n");
    }
    let (status, start, end) = match (range.as_deref(), supports_ranges) {
        (Some(r), true) => {
            let spec = r.trim_start_matches("bytes=");
            let (a, b) = spec.split_once('-').unwrap();
            let a: u64 = a.parse().unwrap();
            let b: u64 = if b.is_empty() {
                total - 1
            } else {
                b.parse::<u64>().unwrap().min(total - 1)
            };
            if a >= total {
                return sock
                    .write_all(&simple(
                        "416 Range Not Satisfiable",
                        &format!("Content-Range: bytes */{total}\r\n"),
                        b"",
                    ))
                    .await;
            }
            extra.push_str(&format!("Content-Range: bytes {a}-{b}/{total}\r\n"));
            ("206 Partial Content", a, b)
        }
        _ => ("200 OK", 0, total - 1),
    };
    let body = &data[start as usize..=end as usize];
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n",
        body.len()
    );
    sock.write_all(head.as_bytes()).await?;
    let slow = path == "/slow.bin";
    let do_cut =
        path == "/cut.bin" && !is_probe && cut.load(Ordering::SeqCst) > 0 && body.len() > 1024;
    if do_cut {
        cut.fetch_sub(1, Ordering::SeqCst);
        sock.write_all(&body[..body.len() / 2]).await?;
        return Ok(()); // drop the connection half way
    }
    for chunk in body.chunks(16 * 1024) {
        sock.write_all(chunk).await?;
        if slow {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }
    sock.flush().await
}
