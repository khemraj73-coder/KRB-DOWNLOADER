// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! SHA-256 helpers and SHA256SUMS parsing.
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::io::AsyncReadExt;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Normalise and validate a user-supplied SHA-256 (64 hex chars, optional `sha256:` prefix).
pub fn normalise_sha256(raw: &str) -> Result<String> {
    let s = raw.trim();
    let s = s
        .strip_prefix("sha256:")
        .or_else(|| s.strip_prefix("SHA256:"))
        .unwrap_or(s)
        .to_ascii_lowercase();
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(s)
    } else {
        Err(Error::Other(
            "SHA-256 must be 64 hexadecimal characters".into(),
        ))
    }
}

pub async fn sha256_file(path: &Path) -> Result<String> {
    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

pub async fn verify_file(path: &Path, expected: &str) -> Result<()> {
    let expected = normalise_sha256(expected)?;
    let actual = sha256_file(path).await?;
    if actual == expected {
        Ok(())
    } else {
        Err(Error::Checksum { expected, actual })
    }
}

/// Find the hash for `file_name` in a `SHA256SUMS` text (`<hash>  <name>` or `<hash> *<name>`).
pub fn lookup_sums(sums: &str, file_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut it = line.split_whitespace();
        let hash = it.next()?;
        let name = it.next()?.trim_start_matches('*');
        (name == file_name)
            .then(|| normalise_sha256(hash).ok())
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn hashing_and_verify() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x");
        std::fs::write(&p, b"abc").unwrap();
        let h = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_file(&p).await.unwrap(), h);
        verify_file(&p, &format!("sha256:{}", h.to_uppercase()))
            .await
            .unwrap();
        assert!(matches!(
            verify_file(&p, &"0".repeat(64)).await,
            Err(Error::Checksum { .. })
        ));
        assert!(normalise_sha256("xyz").is_err());
    }
    #[test]
    fn sums_lookup() {
        let sums = format!("{}  KRB.exe\n{} *KRB.dmg\n", "a".repeat(64), "b".repeat(64));
        assert_eq!(lookup_sums(&sums, "KRB.dmg"), Some("b".repeat(64)));
        assert_eq!(lookup_sums(&sums, "nope"), None);
    }
}
