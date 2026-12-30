// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Queue manager: concurrency, persistence, history, pause/resume, cookies, scheduler.
mod common;

use common::Server;
use krb_core::cookies::parse_netscape;
use krb_core::manager::{JobSpec, JobState, Manager};
use krb_core::settings::Settings;
use std::time::Duration;

async fn wait_for<F: Fn() -> bool>(f: F, secs: u64) -> bool {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    while tokio::time::Instant::now() < deadline {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    f()
}

fn spec(url: String) -> JobSpec {
    JobSpec {
        url,
        ..Default::default()
    }
}

#[tokio::test]
async fn queue_respects_concurrency_and_records_history() {
    let srv = Server::start(800_000).await;
    let data = tempfile::tempdir().unwrap();
    let dl = tempfile::tempdir().unwrap();
    let settings = Settings {
        max_concurrent: 1,
        segments: 2,
        ..Settings::default()
    };
    let m = Manager::new(settings, Some(data.path()), dl.path().to_path_buf()).unwrap();
    let mut rx = m.subscribe();
    let ids: Vec<String> = (0..3)
        .map(|_| m.add(spec(srv.url("/slow.bin"))).unwrap().id)
        .collect();
    // Never more than one active at once.
    let watcher = tokio::spawn({
        let m = m.clone();
        async move {
            let mut max = 0;
            for _ in 0..400 {
                let active = m.list().iter().filter(|j| j.state.is_active()).count();
                max = max.max(active);
                if m.list().iter().all(|j| j.state == JobState::Completed) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            max
        }
    });
    assert!(
        wait_for(
            || m.list().iter().all(|j| j.state == JobState::Completed),
            30
        )
        .await,
        "{:?}",
        m.list()
    );
    assert_eq!(watcher.await.unwrap(), 1);
    assert!(rx.try_recv().is_ok(), "events are broadcast");
    let names: Vec<String> = m.list().iter().map(|j| j.filename.clone()).collect();
    assert_eq!(names, vec!["slow.bin", "slow (1).bin", "slow (2).bin"]);
    for j in m.list() {
        assert_eq!(std::fs::read(j.path.unwrap()).unwrap(), *srv.data);
        assert_eq!(j.sha256.unwrap().len(), 64);
    }
    let hist = m.history().unwrap().list(10, "").unwrap();
    assert_eq!(hist.len(), 3);
    assert!(hist
        .iter()
        .all(|h| h.state == "completed" && h.sha256.is_some()));
    assert!(ids.iter().all(|id| hist.iter().any(|h| &h.id == id)));
}

#[tokio::test]
async fn pause_resume_and_persist_across_restart() {
    let srv = Server::start(3_000_000).await;
    let data = tempfile::tempdir().unwrap();
    let dl = tempfile::tempdir().unwrap();
    let id;
    {
        let m = Manager::new(
            Settings::default(),
            Some(data.path()),
            dl.path().to_path_buf(),
        )
        .unwrap();
        id = m.add(spec(srv.url("/slow.bin"))).unwrap().id;
        assert!(wait_for(|| m.get(&id).unwrap().downloaded > 0, 10).await);
        m.pause(&id).unwrap();
        assert!(wait_for(|| m.get(&id).unwrap().state == JobState::Paused, 10).await);
        assert!(m.get(&id).unwrap().path.is_some());
    }
    // New manager = app restart: the paused job is still there and resumes.
    let m = Manager::new(
        Settings::default(),
        Some(data.path()),
        dl.path().to_path_buf(),
    )
    .unwrap();
    let job = m.get(&id).expect("job restored from queue.json");
    assert_eq!(job.state, JobState::Paused);
    m.resume(&id).unwrap();
    assert!(
        wait_for(|| m.get(&id).unwrap().state == JobState::Completed, 30).await,
        "{:?}",
        m.get(&id)
    );
    let j = m.get(&id).unwrap();
    assert_eq!(std::fs::read(j.path.unwrap()).unwrap(), *srv.data);
}

#[tokio::test]
async fn cancel_retry_and_remove() {
    let srv = Server::start(10).await;
    let dl = tempfile::tempdir().unwrap();
    let m = Manager::new(Settings::default(), None, dl.path().to_path_buf()).unwrap();
    let j = m.add(spec(srv.url("/404"))).unwrap();
    assert!(wait_for(|| m.get(&j.id).unwrap().state == JobState::Failed, 10).await);
    assert!(m.get(&j.id).unwrap().error.unwrap().contains("404"));
    m.resume(&j.id).unwrap(); // retry
    assert!(wait_for(|| m.get(&j.id).unwrap().state == JobState::Failed, 10).await);
    m.remove(&j.id).unwrap();
    assert!(m.get(&j.id).is_none());
    assert!(m.add(spec("ftp://x/y".into())).is_err());
    assert!(m
        .add(JobSpec {
            sha256: Some("zz".into()),
            ..spec(srv.url("/a"))
        })
        .is_err());
}

#[tokio::test]
async fn imported_cookies_and_site_headers_are_used() {
    let srv = Server::start(4000).await;
    let dl = tempfile::tempdir().unwrap();
    let mut s = Settings::default();
    s.site_headers.insert(
        "127.0.0.1".into(),
        [("Referer".to_string(), "https://ref.example/".to_string())].into(),
    );
    let m = Manager::new(s, None, dl.path().to_path_buf()).unwrap();
    m.set_cookies(parse_netscape("127.0.0.1\tFALSE\t/\tFALSE\t0\tsid\tabc\n").unwrap());
    let j = m.add(spec(srv.url("/cookie"))).unwrap();
    assert!(
        wait_for(|| m.get(&j.id).unwrap().state == JobState::Completed, 10).await,
        "{:?}",
        m.get(&j.id)
    );
}

#[tokio::test]
async fn schedule_window_holds_the_queue() {
    let srv = Server::start(1000).await;
    let dl = tempfile::tempdir().unwrap();
    let s = Settings {
        schedule_start_at: "2099-01-01 00:00".into(),
        ..Settings::default()
    };
    let m = Manager::new(s.clone(), None, dl.path().to_path_buf()).unwrap();
    let j = m.add(spec(srv.url("/file.bin"))).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(m.get(&j.id).unwrap().state, JobState::Queued);
    m.apply_settings(Settings {
        schedule_start_at: String::new(),
        ..s
    })
    .unwrap();
    assert!(wait_for(|| m.get(&j.id).unwrap().state == JobState::Completed, 10).await);
}

#[tokio::test]
async fn category_subfolders_and_custom_names() {
    let srv = Server::start(2000).await;
    let dl = tempfile::tempdir().unwrap();
    let s = Settings {
        category_subfolders: true,
        ..Settings::default()
    };
    let m = Manager::new(s, None, dl.path().to_path_buf()).unwrap();
    let j = m
        .add(JobSpec {
            filename: Some("notes.pdf".into()),
            ..spec(srv.url("/file.bin"))
        })
        .unwrap();
    assert_eq!(j.category, "Documents");
    assert!(wait_for(|| m.get(&j.id).unwrap().state == JobState::Completed, 10).await);
    assert!(dl.path().join("Documents").join("notes.pdf").exists());
}

#[tokio::test]
async fn plain_hls_is_joined_and_encrypted_hls_refused() {
    let srv = Server::start(300_001).await;
    let dl = tempfile::tempdir().unwrap();
    let m = Manager::new(Settings::default(), None, dl.path().to_path_buf()).unwrap();
    let j = m.add(spec(srv.url("/pl.m3u8"))).unwrap();
    assert!(
        wait_for(|| m.get(&j.id).unwrap().state == JobState::Completed, 10).await,
        "{:?}",
        m.get(&j.id)
    );
    let done = m.get(&j.id).unwrap();
    assert_eq!(done.filename, "pl.ts");
    assert_eq!(std::fs::read(done.path.unwrap()).unwrap(), *srv.data);
    let e = m.add(spec(srv.url("/enc.m3u8"))).unwrap();
    assert!(wait_for(|| m.get(&e.id).unwrap().state == JobState::Failed, 10).await);
    assert!(m.get(&e.id).unwrap().error.unwrap().contains("Encrypted"));
}
