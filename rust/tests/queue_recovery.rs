use krb_downloader::{
    queue::DownloadQueue,
    queue_persistence::{
        PersistedDownloadJob, restore_restorable_queue, save_restorable_queue,
    },
    storage::Storage,
};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut byte = [0_u8; 1];
    while !request.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        request.push(byte[0]);
    }
    String::from_utf8(request).unwrap()
}

fn test_directory() -> std::path::PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "krb-cli-queue-recovery-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn cli_restores_saved_queue_and_clears_snapshot_after_completion() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/file.bin");
    let directory = test_directory();
    let database = directory.join("history.sqlite3");
    let destination = directory.join("file.bin");

    let storage = Storage::open(&database).unwrap();
    let mut queue = DownloadQueue::new(2).unwrap();
    queue.enqueue("job-0001").unwrap();
    let jobs = vec![PersistedDownloadJob {
        id: "job-0001".to_owned(),
        source_url: url.clone(),
        destination: "file.bin".to_owned(),
    }];
    save_restorable_queue(&queue, &jobs, &storage).unwrap();
    drop(storage);

    let server = thread::spawn(move || {
        let (mut head, _) = listener.accept().unwrap();
        let head_request = read_request(&mut head);
        assert!(head_request.starts_with("HEAD /file.bin HTTP/"));
        head.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
        drop(head);

        let (mut get, _) = listener.accept().unwrap();
        let get_request = read_request(&mut get);
        assert!(get_request.starts_with("GET /file.bin HTTP/"));
        get.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nsuccess",
        )
        .unwrap();
    });

    let output = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg("--resume-queue")
        .arg("--history-db")
        .arg(&database)
        .current_dir(&directory)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), b"success");

    let storage = Storage::open(&database).unwrap();
    assert!(restore_restorable_queue(&storage).unwrap().is_none());
    let history = storage.list_history(10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].status, "completed");
    drop(storage);
    fs::remove_dir_all(directory).unwrap();
}
