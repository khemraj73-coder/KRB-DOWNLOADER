// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! End-to-end engine tests against a local Range-capable HTTP server.
mod common;

use common::Server;
use krb_core::checksum::hex;
use krb_core::engine::{
    build_client, ClientConfig, Control, Downloader, Event, EventSink, Outcome, Request,
};
use krb_core::limiter::SpeedLimiter;
use krb_core::retry::Backoff;
use krb_core::util::{part_path, state_path, validate_url};
use krb_core::Error;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MB: usize = 1024 * 1024;

fn downloader(rate: u64) -> Downloader {
    let client = build_client(&ClientConfig {
        timeout: Duration::from_secs(5),
        ..Default::default()
    })
    .unwrap();
    let backoff = Backoff {
        base: Duration::from_millis(20),
        max: Duration::from_millis(200),
        retries: 4,
    };
    Downloader::new(client, Arc::new(SpeedLimiter::new(rate)), backoff)
}

fn req(url: &str, dir: &Path, segments: u32) -> Request {
    Request {
        url: validate_url(url).unwrap(),
        dir: dir.to_path_buf(),
        filename: None,
        final_path: None,
        segments,
        headers: vec![],
        expected_sha256: None,
    }
}

type Log = Arc<Mutex<Vec<Event>>>;

fn sink() -> (EventSink, Log) {
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    (Arc::new(move |e| l.lock().unwrap().push(e)), log)
}

fn meta(log: &Log) -> (PathBuf, u32) {
    log.lock()
        .unwrap()
        .iter()
        .find_map(|e| match e {
            Event::Meta {
                final_path,
                connections,
                ..
            } => Some((final_path.clone(), *connections)),
            _ => None,
        })
        .expect("meta event")
}

fn completed(o: Outcome) -> (PathBuf, u64, String) {
    match o {
        Outcome::Completed {
            path,
            bytes,
            sha256,
        } => (path, bytes, sha256),
        other => panic!("expected completion, got {other:?}"),
    }
}

#[tokio::test]
async fn segmented_download_is_byte_exact() {
    let srv = Server::start(3 * MB + 123).await;
    let dir = tempfile::tempdir().unwrap();
    let (s, log) = sink();
    let out = downloader(0)
        .download(req(&srv.url("/file.bin"), dir.path(), 4), Control::new(), s)
        .await
        .unwrap();
    let (path, bytes, sha) = completed(out);
    assert_eq!(path, dir.path().join("file.bin"));
    assert_eq!(bytes as usize, srv.data.len());
    assert_eq!(std::fs::read(&path).unwrap(), *srv.data);
    assert_eq!(sha, hex(&Sha256::digest(&*srv.data)));
    assert_eq!(meta(&log).1, 4, "four connections");
    assert!(!part_path(&path).exists() && !state_path(&path).exists());
    assert!(
        srv.ranged_hits("/file.bin").len() >= 5,
        "probe + 4 ranged segments"
    );
}

#[tokio::test]
async fn server_without_ranges_uses_single_stream() {
    let srv = Server::start(MB + 7).await;
    let dir = tempfile::tempdir().unwrap();
    let (s, log) = sink();
    let out = downloader(0)
        .download(
            req(&srv.url("/noranges.bin"), dir.path(), 8),
            Control::new(),
            s,
        )
        .await
        .unwrap();
    let (path, _, _) = completed(out);
    assert_eq!(std::fs::read(path).unwrap(), *srv.data);
    assert_eq!(meta(&log).1, 1);
}

#[tokio::test]
async fn pause_then_resume_after_restart() {
    let srv = Server::start(4 * MB).await;
    let dir = tempfile::tempdir().unwrap();
    let control = Control::new();
    let c2 = control.clone();
    let (s, log) = sink();
    let dl = downloader(0);
    let task = tokio::spawn({
        let r = req(&srv.url("/slow.bin"), dir.path(), 4);
        async move { dl.download(r, c2, s).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    control.pause();
    let out = task.await.unwrap().unwrap();
    assert_eq!(out, Outcome::Paused);
    let (final_path, _) = meta(&log);
    assert!(part_path(&final_path).exists(), "partial file kept");
    assert!(state_path(&final_path).exists(), "resume state kept");
    let state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(state_path(&final_path)).unwrap()).unwrap();
    let saved: u64 = state["segments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["done"].as_u64().unwrap())
        .sum();
    assert!(saved > 0 && saved < srv.data.len() as u64, "saved {saved}");
    assert!(
        !std::fs::read_to_string(state_path(&final_path))
            .unwrap()
            .contains("127.0.0.1"),
        "URL is not written"
    );

    // "Restart": a brand-new downloader continues from the saved state.
    let before = srv.hits.lock().unwrap().len();
    let mut r = req(&srv.url("/slow.bin"), dir.path(), 4);
    r.final_path = Some(final_path.clone());
    let (s2, _) = sink();
    let (path, _, _) = completed(downloader(0).download(r, Control::new(), s2).await.unwrap());
    assert_eq!(path, final_path);
    assert_eq!(std::fs::read(&path).unwrap(), *srv.data);
    let resumed: Vec<_> = srv.hits.lock().unwrap()[before..]
        .iter()
        .filter_map(|(_, r)| r.clone())
        .collect();
    assert!(
        resumed
            .iter()
            .any(|r| r != "bytes=0-0" && !r.starts_with("bytes=0-")),
        "continued mid-file: {resumed:?}"
    );
}

#[tokio::test]
async fn changed_remote_file_restarts_cleanly() {
    let srv = Server::start(2 * MB).await;
    let dir = tempfile::tempdir().unwrap();
    let control = Control::new();
    let c2 = control.clone();
    let (s, log) = sink();
    let r = req(&srv.url("/slow.bin"), dir.path(), 2);
    let dl = downloader(0);
    let t = tokio::spawn(async move { dl.download(r, c2, s).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    control.pause();
    assert_eq!(t.await.unwrap().unwrap(), Outcome::Paused);
    *srv.etag.lock().unwrap() = "\"v2\"".into();
    let mut r = req(&srv.url("/slow.bin"), dir.path(), 2);
    r.final_path = Some(meta(&log).0);
    let (s2, _) = sink();
    let (path, _, _) = completed(downloader(0).download(r, Control::new(), s2).await.unwrap());
    assert_eq!(std::fs::read(path).unwrap(), *srv.data);
}

#[tokio::test]
async fn retries_on_503_and_dropped_connections() {
    let srv = Server::start(2 * MB).await;
    let dir = tempfile::tempdir().unwrap();
    let (s, log) = sink();
    let (p, _, _) = completed(
        downloader(0)
            .download(
                req(&srv.url("/flaky.bin"), dir.path(), 2),
                Control::new(),
                s,
            )
            .await
            .unwrap(),
    );
    assert_eq!(std::fs::read(p).unwrap(), *srv.data);
    assert!(log
        .lock()
        .unwrap()
        .iter()
        .any(|e| matches!(e, Event::Retry { .. })));

    let (s, _) = sink();
    let (p, _, _) = completed(
        downloader(0)
            .download(req(&srv.url("/cut.bin"), dir.path(), 2), Control::new(), s)
            .await
            .unwrap(),
    );
    assert_eq!(std::fs::read(p).unwrap(), *srv.data);
}

#[tokio::test]
async fn checksum_is_verified() {
    let srv = Server::start(700_000).await;
    let dir = tempfile::tempdir().unwrap();
    let good = hex(&Sha256::digest(&*srv.data));
    let mut r = req(&srv.url("/file.bin"), dir.path(), 2);
    r.expected_sha256 = Some(good.to_uppercase());
    let (s, _) = sink();
    completed(downloader(0).download(r, Control::new(), s).await.unwrap());

    let bad_dir = tempfile::tempdir().unwrap();
    let mut r = req(&srv.url("/file.bin"), bad_dir.path(), 2);
    r.expected_sha256 = Some("0".repeat(64));
    let (s, _) = sink();
    let err = downloader(0)
        .download(r, Control::new(), s)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Checksum { .. }));
    assert_eq!(
        std::fs::read_dir(bad_dir.path()).unwrap().count(),
        0,
        "nothing unverified is left behind"
    );
}

#[tokio::test]
async fn speed_limit_is_enforced() {
    let srv = Server::start(600 * 1024).await;
    let dir = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let (s, _) = sink();
    completed(
        downloader(300 * 1024)
            .download(req(&srv.url("/file.bin"), dir.path(), 4), Control::new(), s)
            .await
            .unwrap(),
    );
    let took = start.elapsed();
    // 300 KiB burst + 300 KiB at 300 KiB/s ≈ 1 s.
    assert!(took >= Duration::from_millis(850), "took {took:?}");
}

#[tokio::test]
async fn cancel_removes_partial_files() {
    let srv = Server::start(4 * MB).await;
    let dir = tempfile::tempdir().unwrap();
    let control = Control::new();
    let c2 = control.clone();
    let (s, _) = sink();
    let r = req(&srv.url("/slow.bin"), dir.path(), 4);
    let dl = downloader(0);
    let t = tokio::spawn(async move { dl.download(r, c2, s).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    control.cancel();
    assert_eq!(t.await.unwrap().unwrap(), Outcome::Cancelled);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn names_from_server_and_conflicts() {
    let srv = Server::start(1000).await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("report final.pdf"), b"existing").unwrap();
    let (s, _) = sink();
    let (p, _, _) = completed(
        downloader(0)
            .download(req(&srv.url("/cd"), dir.path(), 1), Control::new(), s)
            .await
            .unwrap(),
    );
    assert_eq!(p, dir.path().join("report final (1).pdf"));
    assert_eq!(
        std::fs::read(dir.path().join("report final.pdf")).unwrap(),
        b"existing"
    );

    let (s, _) = sink();
    let (p, _, _) = completed(
        downloader(0)
            .download(req(&srv.url("/redirect"), dir.path(), 1), Control::new(), s)
            .await
            .unwrap(),
    );
    assert_eq!(p.file_name().unwrap(), "file.bin");
}

#[tokio::test]
async fn client_errors_fail_fast() {
    let srv = Server::start(10).await;
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = sink();
    let start = Instant::now();
    let err = downloader(0)
        .download(req(&srv.url("/404"), dir.path(), 1), Control::new(), s)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Status(404)));
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(srv.hits.lock().unwrap().len(), 1, "404 is not retried");
}

#[tokio::test]
async fn custom_headers_are_sent() {
    let srv = Server::start(5000).await;
    let dir = tempfile::tempdir().unwrap();
    let mut r = req(&srv.url("/cookie"), dir.path(), 1);
    r.headers = vec![
        ("Cookie".into(), "sid=abc".into()),
        ("Referer".into(), "https://ref.example/".into()),
    ];
    let (s, _) = sink();
    completed(downloader(0).download(r, Control::new(), s).await.unwrap());
    let r = req(&srv.url("/cookie"), dir.path(), 1);
    let (s, _) = sink();
    assert!(matches!(
        downloader(0).download(r, Control::new(), s).await,
        Err(Error::Status(403))
    ));
}

#[cfg(unix)]
#[tokio::test]
async fn refuses_symlinked_partial_file() {
    let srv = Server::start(1000).await;
    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim.txt");
    std::fs::write(&victim, b"keep me").unwrap();
    let final_path = dir.path().join("file.bin");
    std::os::unix::fs::symlink(&victim, part_path(&final_path)).unwrap();
    let mut r = req(&srv.url("/file.bin"), dir.path(), 1);
    r.final_path = Some(final_path);
    let (s, _) = sink();
    assert!(downloader(0).download(r, Control::new(), s).await.is_err());
    assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
}

#[tokio::test]
async fn refuses_unrequested_compression() {
    let srv = Server::start(1000).await;
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = sink();
    let err = downloader(0)
        .download(req(&srv.url("/gzip.bin"), dir.path(), 1), Control::new(), s)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("compressed"), "{err}");
}
