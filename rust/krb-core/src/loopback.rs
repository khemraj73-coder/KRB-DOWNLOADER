// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Browser-extension link handoff on 127.0.0.1 — wire-compatible with v0.x and
//! the bundled `browser-extension/`.
//!
//! `POST http://127.0.0.1:<port>/download` with `Authorization: Bearer <token>`,
//! `Origin: <exact paired extension origin>`, JSON `{"url": "...", "filename": "..."}`.
//! Off by default; a fresh random token is created for each pairing.
use crate::{Error, Result};
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use url::Url;

pub const DEFAULT_PORT: u16 = 8765;
const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 16 * 1024;

/// Called for each accepted link; returns the new job id.
pub type Enqueue =
    Arc<dyn Fn(String, Option<String>) -> std::result::Result<String, String> + Send + Sync>;

/// Exact Chrome (`chrome-extension://<32 a-p>`) or Firefox (`moz-extension://<id>`) origin.
pub fn validate_origin(origin: &str) -> Result<String> {
    let o = origin.trim();
    let bad =
        || Error::Other("enter the exact chrome-extension:// or moz-extension:// origin".into());
    let (scheme, host) = o.split_once("://").ok_or_else(bad)?;
    let ok = match scheme {
        "chrome-extension" => host.len() == 32 && host.bytes().all(|b| (b'a'..=b'p').contains(&b)),
        "moz-extension" => {
            !host.is_empty()
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._{}-".contains(&b))
        }
        _ => false,
    };
    if ok {
        Ok(o.to_string())
    } else {
        Err(bad())
    }
}

/// 48 random bytes, URL-safe base64-ish hex (96 chars).
pub fn new_token() -> Result<String> {
    let mut b = [0u8; 48];
    getrandom::getrandom(&mut b).map_err(|e| Error::Other(format!("random: {e}")))?;
    Ok(crate::checksum::hex(&b))
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub struct Handle {
    pub addr: SocketAddr,
    stop: watch::Sender<bool>,
}

impl Handle {
    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub async fn start(token: String, origin: String, port: u16, enqueue: Enqueue) -> Result<Handle> {
    if token.len() < 32 {
        return Err(Error::Other("token too short".into()));
    }
    let origin = validate_origin(&origin)?;
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = watch::channel(false);
    let ctx = Arc::new(Ctx {
        token,
        origin,
        host: format!("127.0.0.1:{}", addr.port()),
        enqueue,
    });
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = rx.changed() => break,
                acc = listener.accept() => {
                    let Ok((sock, peer)) = acc else { continue };
                    if !peer.ip().is_loopback() { continue; }
                    let ctx = ctx.clone();
                    tokio::spawn(async move {
                        let mut sock = sock;
                        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), handle(&mut sock, ctx)).await;
                        // Half-close, then drain unread input so the client sees our reply
                        // instead of a connection reset.
                        let _ = sock.shutdown().await;
                        let mut sink = [0u8; 4096];
                        let _ = tokio::time::timeout(std::time::Duration::from_millis(500), async {
                            while matches!(sock.read(&mut sink).await, Ok(n) if n > 0) {}
                        })
                        .await;
                    });
                }
            }
        }
    });
    Ok(Handle { addr, stop: tx })
}

struct Ctx {
    token: String,
    origin: String,
    host: String,
    enqueue: Enqueue,
}

#[derive(Deserialize)]
struct Payload {
    url: serde_json::Value,
    #[serde(default)]
    filename: Option<serde_json::Value>,
}

async fn handle(sock: &mut TcpStream, ctx: Arc<Ctx>) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > MAX_HEAD {
            return reply(sock, 431, None, r#"{"error":"headers too large"}"#).await;
        }
        let n = sock.read(&mut tmp).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let header = |name: &str| -> Option<String> {
        head.split("\r\n")
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_string())
    };
    let origin_ok = header("origin").as_deref() == Some(ctx.origin.as_str());
    let host_ok = header("host").is_some_and(|h| h.eq_ignore_ascii_case(&ctx.host));
    let cors = origin_ok.then_some(ctx.origin.as_str());
    let _ = lines;
    if !origin_ok || !host_ok {
        return reply(sock, 403, None, r#"{"error":"origin or host rejected"}"#).await;
    }
    if method == "OPTIONS" {
        let resp = format!(
            "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: {}\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\n\
             Access-Control-Allow-Headers: Authorization, Content-Type\r\nAccess-Control-Max-Age: 300\r\nVary: Origin\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n",
            ctx.origin
        );
        return sock.write_all(resp.as_bytes()).await;
    }
    if method != "POST" || path != "/download" {
        return reply(sock, 404, cors, r#"{"error":"not found"}"#).await;
    }
    let auth = header("authorization").unwrap_or_default();
    if !ct_eq(auth.as_bytes(), format!("Bearer {}", ctx.token).as_bytes()) {
        return reply(sock, 401, cors, r#"{"error":"unauthorized"}"#).await;
    }
    let ctype = header("content-type").unwrap_or_default();
    if !ctype
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("application/json")
    {
        return reply(sock, 415, cors, r#"{"error":"application/json required"}"#).await;
    }
    let len: usize = match header("content-length").and_then(|v| v.parse().ok()) {
        Some(n) if (1..=MAX_BODY).contains(&n) => n,
        _ => return reply(sock, 413, cors, r#"{"error":"request size rejected"}"#).await,
    };
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = sock.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(len);
    let Ok(p) = serde_json::from_slice::<Payload>(&body) else {
        return reply(sock, 400, cors, r#"{"error":"invalid JSON"}"#).await;
    };
    let url = p.url.as_str().map(str::to_string).unwrap_or_default();
    let valid = crate::util::validate_url(&url)
        .ok()
        .filter(|u: &Url| u.username().is_empty() && u.password().is_none());
    if valid.is_none() {
        return reply(
            sock,
            400,
            cors,
            r#"{"error":"only credential-free HTTP/HTTPS URLs are accepted"}"#,
        )
        .await;
    }
    let filename = match p.filename {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) if s.chars().count() <= 240 => Some(s),
        _ => return reply(sock, 400, cors, r#"{"error":"invalid filename"}"#).await,
    };
    match (ctx.enqueue)(url, filename) {
        Ok(id) => {
            let body = serde_json::json!({"accepted": true, "id": id}).to_string();
            reply(sock, 202, cors, &body).await
        }
        Err(_) => {
            reply(
                sock,
                503,
                cors,
                r#"{"error":"desktop app could not queue the download"}"#,
            )
            .await
        }
    }
}

async fn reply(
    sock: &mut TcpStream,
    status: u16,
    cors: Option<&str>,
    body: &str,
) -> std::io::Result<()> {
    let reason = match status {
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    };
    let cors = cors
        .map(|o| format!("Access-Control-Allow-Origin: {o}\r\nVary: Origin\r\n"))
        .unwrap_or_default();
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n{cors}Connection: close\r\n\r\n{body}",
        body.len()
    );
    sock.write_all(resp.as_bytes()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn origins() {
        assert!(validate_origin("chrome-extension://abcdefghijklmnopabcdefghijklmnop").is_ok());
        assert!(validate_origin("chrome-extension://abc").is_err());
        assert!(validate_origin("moz-extension://1234-abcd-{x}").is_ok());
        assert!(validate_origin("https://evil.example").is_err());
        assert!(validate_origin("moz-extension://a/b").is_err());
        assert_eq!(new_token().unwrap().len(), 96);
        assert!(ct_eq(b"abc", b"abc") && !ct_eq(b"abc", b"abd") && !ct_eq(b"a", b"ab"));
    }
}
