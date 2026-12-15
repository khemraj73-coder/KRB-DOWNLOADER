use krb_downloader::resume::ResumeMetadata;
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

fn test_directory(label: &str) -> std::path::PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("krb-resume-{label}-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

fn prepare_partial(
    directory: &std::path::Path,
    url: &str,
) -> (std::path::PathBuf, std::path::PathBuf) {
    let destination = directory.join("asset.bin");
    let partial = directory.join(".asset.bin.krb-part");
    let sidecar = directory.join(".asset.bin.krb-resume.json");
    fs::write(&partial, b"abcde").unwrap();
    let metadata = ResumeMetadata::new(url, 5, Some(10), Some("\"v1\"".to_owned()), None).unwrap();
    fs::write(&sidecar, metadata.to_json().unwrap()).unwrap();
    (destination, partial)
}

fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut request = Vec::new();
    let mut byte = [0_u8; 1];
    while !request.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        request.push(byte[0]);
    }
    String::from_utf8(request).unwrap()
}

#[test]
fn cli_resumes_and_finalizes_a_valid_partial_response() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/asset.bin");
    let directory = test_directory("success");
    let (destination, partial) = prepare_partial(&directory, &url);
    let sidecar = directory.join(".asset.bin.krb-resume.json");

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_request(&mut stream).to_ascii_lowercase();
        assert!(request.contains("range: bytes=5-\r\n"));
        assert!(request.contains("if-range: \"v1\"\r\n"));
        stream
            .write_all(
                b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nfghij",
            )
            .unwrap();
    });

    let output = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), b"abcdefghij");
    assert!(!partial.exists());
    assert!(!sidecar.exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_refuses_to_append_when_server_ignores_range_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/asset.bin");
    let directory = test_directory("ignored-range");
    let (destination, partial) = prepare_partial(&directory, &url);

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_request(&mut stream).to_ascii_lowercase();
        assert!(request.contains("range: bytes=5-\r\n"));
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nabcdefghij",
            )
            .unwrap();
    });

    let output = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(!output.status.success());
    assert!(!destination.exists());
    assert_eq!(fs::read(&partial).unwrap(), b"abcde");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_truncates_uncommitted_crash_tail_before_resuming() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/asset.bin");
    let directory = test_directory("crash-tail");
    let (destination, partial) = prepare_partial(&directory, &url);
    let sidecar = directory.join(".asset.bin.krb-resume.json");
    // Simulate bytes written after the last durable metadata checkpoint.
    fs::write(&partial, b"abcdeUNCOMMITTED").unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_request(&mut stream).to_ascii_lowercase();
        assert!(request.contains("range: bytes=5-\r\n"));
        assert!(request.contains("if-range: \"v1\"\r\n"));
        stream
            .write_all(
                b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nfghij",
            )
            .unwrap();
    });

    let output = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), b"abcdefghij");
    assert!(!partial.exists());
    assert!(!sidecar.exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_refuses_to_append_when_remote_validator_changes() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/asset.bin");
    let directory = test_directory("changed-validator");
    let (destination, partial) = prepare_partial(&directory, &url);

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_request(&mut stream).to_ascii_lowercase();
        assert!(request.contains("range: bytes=5-\r\n"));
        assert!(request.contains("if-range: \"v1\"\r\n"));
        stream
            .write_all(
                b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\nETag: \"v2\"\r\nConnection: close\r\n\r\nfghij",
            )
            .unwrap();
    });

    let output = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(!output.status.success());
    assert!(!destination.exists());
    assert_eq!(fs::read(&partial).unwrap(), b"abcde");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_recovers_after_interrupted_transfer_and_resumes_on_next_run() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/asset.bin");
    let directory = test_directory("interrupted-recovery");
    let destination = directory.join("asset.bin");
    let partial = directory.join(".asset.bin.krb-part");
    let sidecar = directory.join(".asset.bin.krb-resume.json");

    let server = thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        let request = read_request(&mut first).to_ascii_lowercase();
        assert!(!request.contains("range:"));
        first
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nabcde",
            )
            .unwrap();
        first.shutdown(std::net::Shutdown::Both).unwrap();
        drop(first);

        let (mut second, _) = listener.accept().unwrap();
        let request = read_request(&mut second).to_ascii_lowercase();
        assert!(request.contains("range: bytes=5-\r\n"));
        assert!(request.contains("if-range: \"v1\"\r\n"));
        second
            .write_all(
                b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nfghij",
            )
            .unwrap();
    });

    let first = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    assert!(
        !first.status.success(),
        "first run should detect truncation"
    );
    assert_eq!(fs::read(&partial).unwrap(), b"abcde");
    let saved = fs::read_to_string(&sidecar).unwrap();
    assert_eq!(ResumeMetadata::from_json(&saved).unwrap().offset, 5);

    let second = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        second.status.success(),
        "second run failed: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), b"abcdefghij");
    assert!(!partial.exists());
    assert!(!sidecar.exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_retries_a_transient_http_503_before_downloading() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/retry.bin");
    let directory = test_directory("transient-retry");
    let destination = directory.join("retry.bin");

    let server = thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        let first_request = read_request(&mut first);
        assert!(first_request.starts_with("GET /retry.bin HTTP/"));
        first.write_all(
            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        ).unwrap();
        drop(first);

        let (mut second, _) = listener.accept().unwrap();
        let second_request = read_request(&mut second);
        assert!(second_request.starts_with("GET /retry.bin HTTP/"));
        second
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nsuccess")
            .unwrap();
    });

    let output = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), b"success");
    fs::remove_dir_all(directory).unwrap();
}


#[test]
fn cli_retries_interrupted_stream_and_resumes_in_the_same_run() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/asset.bin");
    let directory = test_directory("same-run-retry");
    let destination = directory.join("asset.bin");
    let partial = directory.join(".asset.bin.krb-part");
    let sidecar = directory.join(".asset.bin.krb-resume.json");

    let server = thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        let first_request = read_request(&mut first).to_ascii_lowercase();
        assert!(!first_request.contains("range:"));
        first
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nabcde",
            )
            .unwrap();
        first.shutdown(std::net::Shutdown::Both).unwrap();
        drop(first);

        let (mut second, _) = listener.accept().unwrap();
        let second_request = read_request(&mut second).to_ascii_lowercase();
        assert!(second_request.contains("range: bytes=5-\r\n"));
        assert!(second_request.contains("if-range: \"v1\"\r\n"));
        second
            .write_all(
                b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nfghij",
            )
            .unwrap();
    });

    let output = Command::new(env!("CARGO_BIN_EXE_krb-downloader"))
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), b"abcdefghij");
    assert!(!partial.exists());
    assert!(!sidecar.exists());
    fs::remove_dir_all(directory).unwrap();
}
