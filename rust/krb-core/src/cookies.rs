// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Per-site request headers and Netscape `cookies.txt` import.
//!
//! Cookies are kept in memory / in the user's own data folder only; they are
//! never written to history and never sent to a host they do not match.
use crate::util::validate_header;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cookie {
    pub domain: String,
    pub include_subdomains: bool,
    pub path: String,
    pub secure: bool,
    pub expires: i64,
    pub name: String,
    pub value: String,
}

/// Parse a Netscape/Mozilla `cookies.txt` export (as written by browser extensions, curl, yt-dlp).
pub fn parse_netscape(text: &str) -> Result<Vec<Cookie>> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let mut line = raw.trim_end_matches('\r');
        let mut http_only = false;
        if let Some(rest) = line.strip_prefix("#HttpOnly_") {
            line = rest;
            http_only = true;
        }
        let _ = http_only;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 {
            return Err(Error::Other(format!(
                "cookies.txt line {}: expected 7 tab-separated fields",
                i + 1
            )));
        }
        let expires = f[4]
            .trim()
            .parse::<i64>()
            .map_err(|_| Error::Other(format!("cookies.txt line {}: bad expiry", i + 1)))?;
        let value = f[6..].join("\t");
        if f[5].is_empty()
            || f[5].contains([';', '=', '\r', '\n'])
            || value.contains([';', '\r', '\n'])
        {
            return Err(Error::Other(format!(
                "cookies.txt line {}: invalid cookie",
                i + 1
            )));
        }
        out.push(Cookie {
            domain: f[0].trim().trim_start_matches('.').to_ascii_lowercase(),
            include_subdomains: f[1].eq_ignore_ascii_case("TRUE") || f[0].starts_with('.'),
            path: if f[2].is_empty() {
                "/".into()
            } else {
                f[2].into()
            },
            secure: f[3].eq_ignore_ascii_case("TRUE"),
            expires,
            name: f[5].into(),
            value,
        });
    }
    Ok(out)
}

fn host_matches(host: &str, domain: &str, include_subdomains: bool) -> bool {
    host == domain || (include_subdomains && host.ends_with(&format!(".{domain}")))
}

/// Build the `Cookie` header value for `url`, or None when nothing matches.
pub fn cookie_header(cookies: &[Cookie], url: &Url, now_unix: i64) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    let path = url.path();
    let https = url.scheme() == "https";
    let parts: Vec<String> = cookies
        .iter()
        .filter(|c| host_matches(&host, &c.domain, c.include_subdomains))
        .filter(|c| path.starts_with(&c.path))
        .filter(|c| !c.secure || https)
        .filter(|c| c.expires == 0 || c.expires > now_unix)
        .map(|c| format!("{}={}", c.name, c.value))
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// Per-site header rules: `{"example.com": {"Referer": "https://example.com/"}}`.
/// A rule for `example.com` also applies to its subdomains.
pub type SiteHeaders = BTreeMap<String, BTreeMap<String, String>>;

pub fn validate_site_headers(rules: &SiteHeaders) -> Result<()> {
    for (site, headers) in rules {
        if site.is_empty() || site.contains(['/', ' ', ':']) {
            return Err(Error::Other(format!(
                "invalid site {site:?}; use a host name like example.com"
            )));
        }
        for (k, v) in headers {
            validate_header(k, v)?;
            if k.eq_ignore_ascii_case("cookie") {
                // allowed, but only via exact host rules; still validated above
            }
        }
    }
    Ok(())
}

pub fn headers_for(rules: &SiteHeaders, url: &Url) -> Vec<(String, String)> {
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return vec![];
    };
    let mut out = Vec::new();
    for (site, headers) in rules {
        if host_matches(
            &host,
            &site.trim_start_matches('.').to_ascii_lowercase(),
            true,
        ) {
            out.extend(headers.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const TXT: &str = "# Netscape HTTP Cookie File\n.example.com\tTRUE\t/\tTRUE\t0\tsid\tabc\n#HttpOnly_files.example.com\tFALSE\t/dl\tFALSE\t1\told\tx\nother.org\tFALSE\t/\tFALSE\t0\tk\tv\n";

    #[test]
    fn parse_and_match() {
        let c = parse_netscape(TXT).unwrap();
        assert_eq!(c.len(), 3);
        let u = Url::parse("https://cdn.example.com/dl/a.zip").unwrap();
        assert_eq!(cookie_header(&c, &u, 100).as_deref(), Some("sid=abc"));
        let plain = Url::parse("http://example.com/").unwrap();
        assert_eq!(
            cookie_header(&c, &plain, 100),
            None,
            "secure cookie over http"
        );
        let other = Url::parse("https://evil-example.com/").unwrap();
        assert_eq!(cookie_header(&c, &other, 100), None);
        assert!(parse_netscape("bad line").is_err());
    }

    #[test]
    fn site_headers() {
        let mut rules = SiteHeaders::new();
        rules.insert(
            "example.com".into(),
            [("Referer".to_string(), "https://example.com/".to_string())].into(),
        );
        validate_site_headers(&rules).unwrap();
        assert_eq!(
            headers_for(&rules, &Url::parse("https://a.example.com/x").unwrap()).len(),
            1
        );
        assert!(headers_for(&rules, &Url::parse("https://example.org/x").unwrap()).is_empty());
        rules.insert(
            "x.com".into(),
            [("Host".to_string(), "y".to_string())].into(),
        );
        assert!(validate_site_headers(&rules).is_err());
    }
}
