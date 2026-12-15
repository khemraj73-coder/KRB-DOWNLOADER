use krb_downloader::resume::{ResumeMetadata, apply_resume_headers, validate_resume_response};
use reqwest::StatusCode;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};

async fn mock_server(response: &'static [u8]) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buffer = [0_u8; 1024];
        loop {
            let count = socket.read(&mut buffer).await.unwrap();
            if count == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..count]);
            if request.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        socket.write_all(response).await.unwrap();
        String::from_utf8_lossy(&request).into_owned()
    });
    (format!("http://{address}/asset.bin"), task)
}

#[tokio::test]
async fn sends_range_and_if_range_and_accepts_a_matching_206_response() {
    let (url, server) = mock_server(
        b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nETag: \"v1\"\r\nConnection: close\r\n\r\nworld!",
    )
    .await;
    let metadata = ResumeMetadata::new(
        &url,
        4,
        Some(10),
        Some("\"v1\"".to_owned()),
        None,
    )
    .unwrap();

    let response = apply_resume_headers(reqwest::Client::new().get(&url), &metadata)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        validate_resume_response(response.status(), response.headers(), &metadata).unwrap(),
        10
    );
    assert_eq!(response.bytes().await.unwrap().as_ref(), b"world!");

    let request = server.await.unwrap().to_ascii_lowercase();
    assert!(request.contains("range: bytes=4-"));
    assert!(request.contains("if-range: \"v1\""));
}

#[tokio::test]
async fn refuses_a_server_that_ignores_the_range_request() {
    let (url, server) = mock_server(
        b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n0123456789",
    )
    .await;
    let metadata = ResumeMetadata::new(
        &url,
        4,
        Some(10),
        Some("\"v1\"".to_owned()),
        None,
    )
    .unwrap();

    let response = apply_resume_headers(reqwest::Client::new().get(&url), &metadata)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert!(validate_resume_response(response.status(), response.headers(), &metadata).is_err());

    let request = server.await.unwrap().to_ascii_lowercase();
    assert!(request.contains("range: bytes=4-"));
}
