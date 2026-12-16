use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const TOTAL: u64 = 16 * 1024 * 1024;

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
    let path = std::env::temp_dir().join(format!("krb-segmented-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn cli_downloads_large_validator_protected_files_with_parallel_ranges() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("http://{address}/large.bin");
    let directory = test_directory();
    let destination = directory.join("large.bin");

    let server = thread::spawn(move || {
        let (mut head, _) = listener.accept().unwrap();
        let head_request = read_request(&mut head);
        assert!(head_request.starts_with("HEAD /large.bin HTTP/"));
        head.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {TOTAL}\r\nAccept-Ranges: bytes\r\nETag: \"segment-v1\"\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();

        let mut workers = Vec::new();
        let mut ranges = Vec::new();
        for _ in 0..4 {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            let range_line = request
                .lines()
                .find(|line| line.to_ascii_lowercase().starts_with("range:"))
                .unwrap_or_else(|| panic!("Expected a Range header in request: {request}"));
            let range = range_line
                .split_once('=')
                .unwrap()
                .1
                .trim();
            let (start, end) = range.split_once('-').unwrap();
            let start: u64 = start.parse().unwrap();
            let end: u64 = end.parse().unwrap();
            ranges.push((start, end));
            workers.push(thread::spawn(move || {
                let length = end - start + 1;
                let mut body = Vec::with_capacity(length as usize);
                for offset in start..=end {
                    body.push((offset % 251) as u8);
                }
                let headers = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{TOTAL}\r\nContent-Length: {length}\r\nETag: \"segment-v1\"\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(headers.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
            }));
        }
        for worker in workers {
            worker.join().unwrap();
        }
        ranges.sort_unstable();
        assert_eq!(ranges.len(), 4);
        assert_eq!(ranges.first().unwrap().0, 0);
        assert_eq!(ranges.last().unwrap().1, TOTAL - 1);
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].1 + 1, pair[1].0);
        }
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
    let bytes = fs::read(&destination).unwrap();
    assert_eq!(bytes.len() as u64, TOTAL);
    for (index, byte) in bytes.iter().enumerate() {
        assert_eq!(*byte, (index as u64 % 251) as u8);
    }
    fs::remove_dir_all(directory).unwrap();
}
