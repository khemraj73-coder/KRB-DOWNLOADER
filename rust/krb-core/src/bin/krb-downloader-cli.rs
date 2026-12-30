// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! Headless command line for the KRB DOWNLOADER engine (HTTP/HTTPS).
//!
//! krb-downloader-cli <URL> [-o DIR] [-n SEGMENTS] [--filename NAME] [--sha256 HEX]
//!                    [--header "Name: value"]... [--proxy URL] [--limit BYTES_PER_SEC]
use krb_core::engine::{build_client, ClientConfig, Control, Downloader, Event, Outcome, Request};
use krb_core::limiter::SpeedLimiter;
use krb_core::retry::Backoff;
use krb_core::util::{part_path, validate_url};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

const USAGE: &str = "usage: krb-downloader-cli <URL> [-o DIR] [-n SEGMENTS] [--filename NAME] [--sha256 HEX]\n\
                     \x20                         [--header \"Name: value\"]... [--proxy URL] [--limit BYTES_PER_SEC]\n\
                     With --filename, an interrupted run (Ctrl+C) resumes when the same command is run again.";

struct Args {
    url: String,
    dir: PathBuf,
    segments: u32,
    filename: Option<String>,
    sha256: Option<String>,
    headers: Vec<(String, String)>,
    proxy: String,
    limit: u64,
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        url: String::new(),
        dir: std::env::current_dir().map_err(|e| e.to_string())?,
        segments: 8,
        filename: None,
        sha256: None,
        headers: vec![],
        proxy: String::new(),
        limit: 0,
    };
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Err(USAGE.into()),
            "-V" | "--version" => {
                return Err(format!("krb-downloader-cli {}", krb_core::meta::VERSION))
            }
            "-o" | "--output" => a.dir = PathBuf::from(val("-o")?),
            "-n" | "--segments" => {
                a.segments = val("-n")?.parse().map_err(|_| "-n must be a number")?
            }
            "--filename" => a.filename = Some(val("--filename")?),
            "--sha256" => a.sha256 = Some(val("--sha256")?),
            "--proxy" => a.proxy = val("--proxy")?,
            "--limit" => {
                a.limit = val("--limit")?
                    .parse()
                    .map_err(|_| "--limit must be a number")?
            }
            "--header" => {
                let h = val("--header")?;
                let (k, v) = h
                    .split_once(':')
                    .ok_or("--header must look like \"Name: value\"")?;
                a.headers.push((k.trim().into(), v.trim().into()));
            }
            s if s.starts_with('-') => return Err(format!("unknown option {s}\n{USAGE}")),
            s => {
                if !a.url.is_empty() {
                    return Err("only one URL per run".into());
                }
                a.url = s.into();
            }
        }
    }
    if a.url.is_empty() {
        return Err(USAGE.into());
    }
    Ok(a)
}

#[tokio::main]
async fn main() {
    let args = match parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(if msg.starts_with("krb-downloader-cli ") {
                0
            } else {
                2
            });
        }
    };
    let url = match validate_url(&args.url) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let client = match build_client(&ClientConfig {
        proxy: args.proxy.clone(),
        ..Default::default()
    }) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    // Resume an earlier interrupted run of the same file name.
    let final_path = args
        .filename
        .as_ref()
        .map(|f| args.dir.join(f))
        .filter(|p| part_path(p).exists());
    let control = Control::new();
    {
        let c = control.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                eprintln!("\npausing… progress saved; run the same command again to resume");
                c.pause();
            }
        });
    }
    let sink = Arc::new(|e: Event| match e {
        Event::Meta {
            final_path,
            total,
            connections,
            ..
        } => {
            eprintln!(
                "→ {} ({} bytes, {connections} connections)",
                final_path.display(),
                total.map_or("?".into(), |t| t.to_string())
            );
        }
        Event::Progress { downloaded, total } => {
            let pct = total
                .filter(|t| *t > 0)
                .map(|t| format!(" {:5.1}%", downloaded as f64 * 100.0 / t as f64))
                .unwrap_or_default();
            eprint!("\r{downloaded} bytes{pct}   ");
            let _ = std::io::stderr().flush();
        }
        Event::Retry { attempt, error } => eprintln!("\nretry {attempt}: {error}"),
        Event::Verifying => eprintln!("\nverifying SHA-256…"),
    });
    let req = Request {
        url,
        dir: args.dir,
        filename: args.filename,
        final_path,
        segments: args.segments.clamp(1, 32),
        headers: args.headers,
        expected_sha256: args.sha256,
    };
    let dl = Downloader::new(
        client,
        Arc::new(SpeedLimiter::new(args.limit)),
        Backoff::default(),
    );
    match dl.download(req, control, sink).await {
        Ok(Outcome::Completed {
            path,
            bytes,
            sha256,
        }) => {
            println!("{}\t{bytes}\tsha256:{sha256}", path.display());
        }
        Ok(Outcome::Paused) => std::process::exit(130),
        Ok(Outcome::Cancelled) => std::process::exit(130),
        Err(e) => {
            eprintln!("\nerror: {e}");
            std::process::exit(1);
        }
    }
}
