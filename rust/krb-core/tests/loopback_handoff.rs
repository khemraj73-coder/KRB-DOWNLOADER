// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Browser-extension handoff server: auth, origin/host checks, CORS, validation.
use krb_core::loopback::{new_token, start, Enqueue};
use std::sync::{Arc, Mutex};

type Received = Arc<Mutex<Vec<(String, Option<String>)>>>;

const ORIGIN: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";

async fn raw(addr: std::net::SocketAddr, req: String) -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    let code = out.split(' ').nth(1).unwrap_or("0").parse().unwrap();
    (code, out)
}

fn post(addr: std::net::SocketAddr, origin: &str, auth: &str, body: &str) -> String {
    format!(
        "POST /download HTTP/1.1\r\nHost: {addr}\r\nOrigin: {origin}\r\nAuthorization: Bearer {auth}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn handoff_contract() {
    let got: Received = Arc::default();
    let g = got.clone();
    let enqueue: Enqueue = Arc::new(move |url, name| {
        g.lock().unwrap().push((url, name));
        Ok("job1".into())
    });
    let token = new_token().unwrap();
    let h = start(token.clone(), ORIGIN.into(), 0, enqueue)
        .await
        .unwrap();
    let a = h.addr;

    let (code, body) = raw(
        a,
        post(
            a,
            ORIGIN,
            &token,
            r#"{"url":"https://example.com/a.iso","filename":"a.iso"}"#,
        ),
    )
    .await;
    assert_eq!(code, 202, "{body}");
    assert!(
        body.contains("\"id\":\"job1\"")
            && body.contains(&format!("Access-Control-Allow-Origin: {ORIGIN}"))
    );
    assert_eq!(
        got.lock().unwrap()[0],
        ("https://example.com/a.iso".into(), Some("a.iso".into()))
    );

    assert_eq!(
        raw(
            a,
            post(a, ORIGIN, "wrong-token", r#"{"url":"https://e.com/x"}"#)
        )
        .await
        .0,
        401
    );
    assert_eq!(
        raw(
            a,
            post(
                a,
                "chrome-extension://pppppppppppppppppppppppppppppppp",
                &token,
                r#"{"url":"https://e.com/x"}"#
            )
        )
        .await
        .0,
        403
    );
    assert_eq!(
        raw(a, post(a, ORIGIN, &token, r#"{"url":"ftp://e.com/x"}"#))
            .await
            .0,
        400
    );
    assert_eq!(
        raw(
            a,
            post(a, ORIGIN, &token, r#"{"url":"https://u:p@e.com/x"}"#)
        )
        .await
        .0,
        400
    );
    assert_eq!(raw(a, post(a, ORIGIN, &token, "not json")).await.0, 400);
    let big = format!(r#"{{"url":"https://e.com/{}"}}"#, "x".repeat(20_000));
    assert_eq!(raw(a, post(a, ORIGIN, &token, &big)).await.0, 413);
    // DNS-rebinding style Host header is refused.
    let rebind = post(a, ORIGIN, &token, r#"{"url":"https://e.com/x"}"#)
        .replace(&format!("Host: {a}"), "Host: evil.example");
    assert_eq!(raw(a, rebind).await.0, 403);
    let pre = format!("OPTIONS /download HTTP/1.1\r\nHost: {a}\r\nOrigin: {ORIGIN}\r\n\r\n");
    let (code, body) = raw(a, pre).await;
    assert_eq!(code, 204);
    assert!(body.contains("Access-Control-Allow-Headers: Authorization, Content-Type"));
    assert_eq!(
        got.lock().unwrap().len(),
        1,
        "rejected requests never enqueue"
    );

    h.stop();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(
        tokio::net::TcpStream::connect(a).await.is_err(),
        "stopped server no longer listens"
    );
}
