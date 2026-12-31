// SPDX-License-Identifier: LicenseRef-KRB-Proprietary
// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.

use krb_core::error::{KrbError, KrbResult};
use krb_core::security::{same_origin, validate_proxy_url};
use krb_core::USER_AGENT;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, COOKIE};
use reqwest::redirect::Policy;
use reqwest::{Client, Proxy};
use std::time::Duration;
use url::Url;

const MAX_REDIRECTS: usize = 10;

#[derive(Debug, Clone, Default)]
pub struct ClientOptions {
    pub proxy_url: Option<String>,
    pub connect_timeout: Option<Duration>,
    pub read_timeout: Option<Duration>,
    pub custom_headers: Vec<(String, String)>,
}

/// Build a hardened rustls HTTP/HTTPS client with strict redirect validation.
pub fn build_http_client(opts: &ClientOptions) -> KrbResult<Client> {
    let redirect_policy = Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("Too many redirects");
        }
        let prev = attempt.previous().last();
        let next = attempt.url();
        if !matches!(next.scheme(), "http" | "https") {
            return attempt.error("Redirect to unsupported URL scheme refused");
        }
        if !next.username().is_empty() || next.password().is_some() {
            return attempt.error("Redirect containing embedded credentials refused");
        }
        if let Some(p) = prev {
            if p.scheme() == "https" && next.scheme() == "http" {
                return attempt.error("HTTPS to HTTP downgrade redirect refused");
            }
        }
        attempt.follow()
    });

    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .redirect(redirect_policy)
        .connect_timeout(opts.connect_timeout.unwrap_or(Duration::from_secs(20)))
        .read_timeout(opts.read_timeout.unwrap_or(Duration::from_secs(60)))
        .pool_max_idle_per_host(16)
        .tcp_keepalive(Duration::from_secs(30));

    if let Some(proxy_raw) = opts.proxy_url.as_deref().filter(|s| !s.is_empty()) {
        let validated = validate_proxy_url(proxy_raw)?;
        let proxy = Proxy::all(validated.as_str())
            .map_err(|e| KrbError::InvalidUrl(format!("Invalid proxy: {e}")))?;
        builder = builder.proxy(proxy);
    }

    builder
        .build()
        .map_err(|e| KrbError::Network(format!("Failed to initialize HTTP client: {e}")))
}

/// Build request headers safely, stripping sensitive credentials on cross-origin redirects.
pub fn build_headers(
    initial_url: &Url,
    current_url: &Url,
    custom: &[(String, String)],
) -> KrbResult<HeaderMap> {
    let mut map = HeaderMap::new();
    let cross_origin = !same_origin(initial_url, current_url);
    for (k, v) in custom {
        let name = HeaderName::from_bytes(k.trim().as_bytes())
            .map_err(|e| KrbError::InvalidUrl(format!("Invalid header name '{k}': {e}")))?;
        if cross_origin && (name == AUTHORIZATION || name == COOKIE) {
            continue;
        }
        let val = HeaderValue::from_str(v.trim())
            .map_err(|e| KrbError::InvalidUrl(format!("Invalid header value for '{k}': {e}")))?;
        map.insert(name, val);
    }
    Ok(map)
}
