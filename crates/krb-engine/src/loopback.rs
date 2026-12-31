// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

//! Opt-in localhost-only (`127.0.0.1`) browser extension handoff server.
//! Enforces CSPRNG >=32-character Bearer token (constant-time compare),
//! exact extension `Origin` allowlist, `application/json` content-type check,
//! and `Vary: Origin` header (full parity with Python `integrations/loopback.py`).

use axum::{
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    routing::post,
    Json, Router,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio::sync::mpsc;

#[derive(Clone)]
struct LoopbackState {
    bearer_token: String,
    allowed_origin: Option<String>,
    handoff_tx: mpsc::Sender<String>,
}

#[derive(Debug, Deserialize)]
pub struct HandoffRequest {
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct HandoffResponse {
    pub accepted: bool,
    pub message: String,
}

/// Generate a 32-byte hex CSPRNG token (64 characters).
pub fn generate_pairing_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

async fn handle_handoff(
    State(state): State<Arc<LoopbackState>>,
    headers: HeaderMap,
    Json(payload): Json<HandoffRequest>,
) -> impl IntoResponse {
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::VARY, HeaderValue::from_static("Origin"));

    // Enforce JSON content-type
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !content_type.to_ascii_lowercase().starts_with("application/json") {
        return (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            resp_headers,
            Json(HandoffResponse {
                accepted: false,
                message: "Content-Type must be application/json".into(),
            }),
        );
    }

    // Enforce exact extension Origin allowlist when configured
    if let Some(expected_origin) = &state.allowed_origin {
        let origin = headers
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .trim_end_matches('/');
        if origin != expected_origin {
            return (
                StatusCode::FORBIDDEN,
                resp_headers,
                Json(HandoffResponse {
                    accepted: false,
                    message: "Origin is not allowed".into(),
                }),
            );
        }
        if let Ok(hv) = HeaderValue::from_str(expected_origin) {
            resp_headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
        }
    }

    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let expected = format!("Bearer {}", state.bearer_token);
    if auth.as_bytes().ct_eq(expected.as_bytes()).unwrap_u8() != 1 {
        return (
            StatusCode::UNAUTHORIZED,
            resp_headers,
            Json(HandoffResponse {
                accepted: false,
                message: "Invalid or missing pairing token".into(),
            }),
        );
    }

    if krb_core::security::validate_download_url(&payload.url, false).is_err() {
        return (
            StatusCode::BAD_REQUEST,
            resp_headers,
            Json(HandoffResponse {
                accepted: false,
                message: "Unsupported or invalid URL".into(),
            }),
        );
    }

    match state.handoff_tx.try_send(payload.url) {
        Ok(()) => (
            StatusCode::ACCEPTED,
            resp_headers,
            Json(HandoffResponse {
                accepted: true,
                message: "Queued for download".into(),
            }),
        ),
        Err(_) => (
            StatusCode::TOO_MANY_REQUESTS,
            resp_headers,
            Json(HandoffResponse {
                accepted: false,
                message: "Handoff queue is full".into(),
            }),
        ),
    }
}

/// Spawn the opt-in loopback server bound strictly to `127.0.0.1:<port>`.
pub async fn spawn_loopback_server(
    port: u16,
    bearer_token: String,
    allowed_origin: Option<String>,
    handoff_tx: mpsc::Sender<String>,
) -> std::io::Result<()> {
    let state = Arc::new(LoopbackState {
        bearer_token,
        allowed_origin,
        handoff_tx,
    });
    let app = Router::new()
        .route("/download", post(handle_handoff))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(())
}
