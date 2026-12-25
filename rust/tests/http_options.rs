use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const BODY: &[u8] = b"header-proxy-test";

// CI runners may define proxy variables globally. Keep these integration tests
// hermetic so direct localhost requests and explicit --proxy tests exercise
// only the proxy configuration supplied by the test itself.
fn downloader_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_krb-downloader"));
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        command.env_remove(key);
    }
    command
}

fn test_directory(label: &str) -> std::path::PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "krb-http-options-{label}-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut byte = [0_u8; 1];
    while !request.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        request.push(byte[0]);
    }
    String::from_utf8(request).unwrap()
}

fn respond_for_request(mut stream: TcpStream, request: &str) {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        BODY.len()
    )
    .unwrap();
    // HEAD responses advertise the GET body length but must not send a body.
    if !request.starts_with("HEAD ") {
        stream.write_all(BODY).unwrap();
    }
}

#[test]
fn cli_sends_custom_headers_to_the_requested_origin() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/asset.bin", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("authorization: bearer test-token")
            );
            assert!(request.to_ascii_lowercase().contains("x-client: krb"));
            respond_for_request(stream, &request);
        }
    });
    let directory = test_directory("headers");
    let destination = directory.join("asset.bin");

    let output = downloader_command()
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .arg("--header")
        .arg("Authorization: Bearer test-token")
        .arg("--header")
        .arg("X-Client: krb")
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), BODY);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_blocks_cross_origin_redirects_when_custom_headers_are_configured() {
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    target.set_nonblocking(true).unwrap();
    let target_url = format!("http://{}/asset.bin", target.local_addr().unwrap());

    let source = TcpListener::bind("127.0.0.1:0").unwrap();
    let source_url = format!("http://{}/redirect", source.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut stream, _) = source.accept().unwrap();
        let _ = read_request(&mut stream);
        write!(
            stream,
            "HTTP/1.1 302 Found\r\nLocation: {target_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
    });

    let directory = test_directory("redirect");
    let destination = directory.join("asset.bin");
    let output = downloader_command()
        .arg(&source_url)
        .arg("--output")
        .arg(&destination)
        .arg("--header")
        .arg("Authorization: Bearer do-not-forward")
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cross-origin redirect blocked"));
    assert!(!destination.exists());
    assert!(matches!(
        target.accept(),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
    ));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_routes_http_download_through_configured_proxy() {
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
    let server = thread::spawn(move || {
        for index in 0..2 {
            let (mut stream, _) = proxy.accept().unwrap();
            let request = read_request(&mut stream);
            let method = if index == 0 { "HEAD" } else { "GET" };
            assert!(
                request.starts_with(&format!("{method} http://example.invalid/asset.bin HTTP/"))
            );
            respond_for_request(stream, &request);
        }
    });

    let directory = test_directory("proxy");
    let destination = directory.join("asset.bin");
    let output = downloader_command()
        .arg("http://example.invalid/asset.bin")
        .arg("--output")
        .arg(&destination)
        .arg("--proxy")
        .arg(&proxy_url)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), BODY);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn queue_cli_applies_custom_headers_to_each_worker_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/queued.bin", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            assert!(request.to_ascii_lowercase().contains("x-queue: enabled"));
            respond_for_request(stream, &request);
        }
    });

    let directory = test_directory("queue-headers");
    let queue_file = directory.join("queue.txt");
    fs::write(&queue_file, url).unwrap();
    let output = downloader_command()
        .arg("--queue-file")
        .arg(&queue_file)
        .arg("--header")
        .arg("X-Queue: enabled")
        .current_dir(&directory)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn queue_cli_routes_worker_requests_through_configured_proxy() {
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
    let server = thread::spawn(move || {
        for index in 0..2 {
            let (mut stream, _) = proxy.accept().unwrap();
            let request = read_request(&mut stream);
            let method = if index == 0 { "HEAD" } else { "GET" };
            assert!(
                request.starts_with(&format!("{method} http://example.invalid/queued.bin HTTP/"))
            );
            respond_for_request(stream, &request);
        }
    });

    let directory = test_directory("queue-proxy");
    let queue_file = directory.join("queue.txt");
    fs::write(&queue_file, "http://example.invalid/queued.bin\n").unwrap();
    let output = downloader_command()
        .arg("--queue-file")
        .arg(&queue_file)
        .arg("--proxy")
        .arg(&proxy_url)
        .current_dir(&directory)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(directory).unwrap();
}
