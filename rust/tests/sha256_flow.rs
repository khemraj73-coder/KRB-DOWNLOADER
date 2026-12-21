use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const BODY: &[u8] = b"hello";
const SHA256_HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

fn test_directory(label: &str) -> std::path::PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("krb-sha256-{label}-{}-{nonce}", std::process::id()));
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

fn serve_body(listener: TcpListener) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_request(&mut stream);
        assert!(request.starts_with("GET /asset.bin HTTP/"));
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"sha-v1\"\r\nConnection: close\r\n\r\n",
            BODY.len()
        )
        .unwrap();
        stream.write_all(BODY).unwrap();
    })
}

#[test]
fn cli_verifies_matching_sha256_before_finalizing_download() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/asset.bin", listener.local_addr().unwrap());
    let server = serve_body(listener);
    let directory = test_directory("match");
    let destination = directory.join("asset.bin");

    let output = downloader_command()
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .arg("--expected-sha256")
        .arg(SHA256_HELLO)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&destination).unwrap(), BODY);
    assert!(!directory.join(".asset.bin.krb-part").exists());
    assert!(!directory.join(".asset.bin.krb-resume.json").exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cli_discards_download_when_sha256_does_not_match() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/asset.bin", listener.local_addr().unwrap());
    let server = serve_body(listener);
    let directory = test_directory("mismatch");
    let destination = directory.join("asset.bin");

    let output = downloader_command()
        .arg(&url)
        .arg("--output")
        .arg(&destination)
        .arg("--expected-sha256")
        .arg("0".repeat(64))
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("SHA-256 mismatch"),
        "Unexpected CLI error: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!destination.exists());
    assert!(!directory.join(".asset.bin.krb-part").exists());
    assert!(!directory.join(".asset.bin.krb-resume.json").exists());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn queue_cli_verifies_each_item_against_sha256_manifest() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/asset.bin", listener.local_addr().unwrap());
    let server = serve_body(listener);
    let directory = test_directory("queue-match");
    let queue_file = directory.join("queue.txt");
    let manifest = directory.join("checksums.txt");
    fs::write(&queue_file, format!("{url}\n")).unwrap();
    fs::write(&manifest, format!("{SHA256_HELLO}\n")).unwrap();

    let output = downloader_command()
        .arg("--queue-file")
        .arg(&queue_file)
        .arg("--queue-sha256-file")
        .arg(&manifest)
        .current_dir(&directory)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(directory.join("asset.bin")).unwrap(), BODY);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn queue_cli_rejects_an_item_when_sha256_manifest_does_not_match() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/asset.bin", listener.local_addr().unwrap());
    let server = serve_body(listener);
    let directory = test_directory("queue-mismatch");
    let queue_file = directory.join("queue.txt");
    let manifest = directory.join("checksums.txt");
    fs::write(&queue_file, format!("{url}\n")).unwrap();
    fs::write(&manifest, format!("{}\n", "0".repeat(64))).unwrap();

    let output = downloader_command()
        .arg("--queue-file")
        .arg(&queue_file)
        .arg("--queue-sha256-file")
        .arg(&manifest)
        .current_dir(&directory)
        .output()
        .unwrap();
    server.join().unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("SHA-256 mismatch"));
    assert!(!directory.join("asset.bin").exists());
    fs::remove_dir_all(directory).unwrap();
}
