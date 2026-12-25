//! Blocking FTP and explicit FTPS transfer engine.
//!
//! Plain FTP is opt-in because it sends credentials and file data without encryption.
//! FTPS uses the operating system's native TLS verifier and never disables certificate checks.

use anyhow::{Context, Result, bail};
use percent_encoding::percent_decode_str;
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use suppaftp::types::FileType;
use suppaftp::{
    FtpError, FtpStream, ImplFtpStream, NativeTlsConnector, NativeTlsFtpStream, TlsStream,
};
use url::Url;

const MAX_URL_LENGTH: usize = 8192;
const MAX_REMOTE_PATH_LENGTH: usize = 4096;
const MAX_USERNAME_LENGTH: usize = 256;
const MAX_PASSWORD_LENGTH: usize = 1024;

/// Parsed and validated FTP connection details. Secrets are deliberately not Debug.
struct FtpTarget {
    host: String,
    port: u16,
    username: String,
    password: String,
    remote_path: String,
    secure: bool,
}

/// Parse an FTP URL while rejecting command-injection characters and ambiguous URL parts.
fn parse_target(raw: &str, allow_plaintext: bool) -> Result<FtpTarget> {
    if raw.is_empty() || raw.len() > MAX_URL_LENGTH || raw.chars().any(|c| c.is_control()) {
        bail!("FTP URL is empty, too long, or contains control characters");
    }

    let parsed = Url::parse(raw).context("Invalid FTP URL")?;
    let secure = match parsed.scheme() {
        "ftps" => true,
        "ftp" if allow_plaintext => false,
        "ftp" => bail!("Plain FTP is unencrypted; explicitly enable it to continue"),
        _ => bail!("URL must use ftp:// or ftps://"),
    };

    if parsed.host_str().is_none()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.path().is_empty()
        || parsed.path().ends_with('/')
    {
        bail!("FTP URL must identify one file and cannot contain a query or fragment");
    }

    let host = parsed.host_str().context("FTP host is missing")?.to_owned();
    let port = parsed.port().unwrap_or(21);
    if port == 0 {
        bail!("FTP port must be between 1 and 65535");
    }

    let username = decode_component(parsed.username(), "username")?;
    let password = decode_component(parsed.password().unwrap_or(""), "password")?;
    let remote_path = percent_decode_str(parsed.path())
        .decode_utf8()
        .context("FTP remote path is not valid UTF-8")?
        .into_owned();

    if remote_path.len() > MAX_REMOTE_PATH_LENGTH
        || remote_path.is_empty()
        || remote_path.ends_with('/')
        || remote_path.chars().any(|c| c.is_control())
    {
        bail!("FTP remote path is invalid or exceeds the safe length limit");
    }

    Ok(FtpTarget {
        host,
        port,
        username: if username.is_empty() {
            "anonymous".to_owned()
        } else {
            username
        },
        password: if password.is_empty() {
            "anonymous@".to_owned()
        } else {
            password
        },
        remote_path,
        secure,
    })
}

fn decode_component(value: &str, label: &str) -> Result<String> {
    let decoded = percent_decode_str(value)
        .decode_utf8()
        .with_context(|| format!("FTP {label} is not valid UTF-8"))?
        .into_owned();
    let limit = if label == "username" {
        MAX_USERNAME_LENGTH
    } else {
        MAX_PASSWORD_LENGTH
    };
    if decoded.len() > limit || decoded.chars().any(|c| c.is_control()) {
        bail!("FTP {label} exceeds the safe length limit or contains control characters");
    }
    Ok(decoded)
}

fn temporary_path(destination: &Path) -> Result<PathBuf> {
    let name = destination
        .file_name()
        .context("Output path has no filename")?
        .to_string_lossy();
    Ok(destination.with_file_name(format!(".{name}.{}.ftp-part", std::process::id())))
}

fn receive_file<T: TlsStream>(
    client: &mut ImplFtpStream<T>,
    remote_path: &str,
    output: &mut File,
) -> Result<()> {
    client
        .transfer_type(FileType::Binary)
        .context("Could not select binary FTP transfer mode")?;
    client
        .retr(remote_path, |reader| {
            io::copy(reader, output)
                .map(|_| ())
                .map_err(FtpError::ConnectionError)
        })
        .context("FTP file transfer failed")?;
    Ok(())
}

/// Download one FTP/FTPS file to a new destination without ever overwriting an existing file.
///
/// This is a blocking function; async callers should run it on a blocking worker thread.
pub fn download(
    raw_url: &str,
    destination: impl AsRef<Path>,
    allow_plaintext: bool,
    timeout: Duration,
) -> Result<PathBuf> {
    let target = parse_target(raw_url, allow_plaintext)?;
    let destination = destination.as_ref().to_path_buf();
    if destination.exists() {
        bail!("Destination already exists; refusing to overwrite it");
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).context("Could not create destination directory")?;
    let part = temporary_path(&destination)?;
    // Create-new is performed before the cleanup scope so a stale part file is never deleted
    // when this invocation did not create it.
    let output_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .context("Could not safely create FTP temporary output file")?;

    let result = (|| -> Result<()> {
        let mut output = output_file;
        let address = (target.host.as_str(), target.port);
        let expected_size;
        if target.secure {
            let connector = suppaftp::native_tls::TlsConnector::new()
                .context("Could not create a system-verified TLS connector")?;
            let ftp =
                NativeTlsFtpStream::connect(address).context("Could not connect to FTPS server")?;
            let mut ftp = ftp
                .into_secure(NativeTlsConnector::from(connector), &target.host)
                .context("FTPS TLS negotiation or certificate verification failed")?;
            ftp.get_ref()
                .set_read_timeout(Some(timeout))
                .context("Could not set FTPS read timeout")?;
            ftp.get_ref()
                .set_write_timeout(Some(timeout))
                .context("Could not set FTPS write timeout")?;
            ftp.login(&target.username, &target.password)
                .context("FTPS authentication failed")?;
            expected_size = ftp.size(&target.remote_path).ok();
            receive_file(&mut ftp, &target.remote_path, &mut output)?;
            let _ = ftp.quit();
        } else {
            let mut ftp = FtpStream::connect(address).context("Could not connect to FTP server")?;
            ftp.get_ref()
                .set_read_timeout(Some(timeout))
                .context("Could not set FTP read timeout")?;
            ftp.get_ref()
                .set_write_timeout(Some(timeout))
                .context("Could not set FTP write timeout")?;
            ftp.login(&target.username, &target.password)
                .context("FTP authentication failed")?;
            expected_size = ftp.size(&target.remote_path).ok();
            receive_file(&mut ftp, &target.remote_path, &mut output)?;
            let _ = ftp.quit();
        }

        output
            .sync_all()
            .context("Could not sync downloaded FTP file")?;
        let actual_size = output
            .metadata()
            .context("Could not inspect FTP output")?
            .len();
        if let Some(expected) = expected_size {
            if actual_size != expected as u64 {
                bail!(
                    "FTP transfer size mismatch: expected {expected} bytes, received {actual_size}"
                );
            }
        }
        drop(output);
        fs::hard_link(&part, &destination).context(
            "Could not publish FTP download without overwriting an existing destination",
        )?;
        fs::remove_file(&part)
            .context("Downloaded file published, but temporary file cleanup failed")?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result?;
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_plain_ftp_without_explicit_opt_in() {
        assert!(parse_target("ftp://example.test/file.zip", false).is_err());
        assert!(parse_target("ftp://example.test/file.zip", true).is_ok());
    }

    #[test]
    fn accepts_explicit_ftps_and_decodes_remote_path() {
        let target =
            parse_target("ftps://user:pass@example.test/dir/my%20file.zip", false).unwrap();
        assert!(target.secure);
        assert_eq!(target.username, "user");
        assert_eq!(target.password, "pass");
        assert_eq!(target.remote_path, "/dir/my file.zip");
        assert_eq!(target.port, 21);
    }

    #[test]
    fn rejects_query_fragment_and_directory_urls() {
        assert!(parse_target("ftps://example.test/file?token=x", false).is_err());
        assert!(parse_target("ftps://example.test/file#fragment", false).is_err());
        assert!(parse_target("ftps://example.test/directory/", false).is_err());
    }

    #[test]
    fn rejects_control_characters_in_credentials_and_path() {
        assert!(parse_target("ftps://user%0d%0aNOOP@example.test/file", false).is_err());
        assert!(parse_target("ftps://example.test/%0d%0aNOOP", false).is_err());
    }

    #[test]
    fn rejects_unsupported_schemes_and_oversized_urls() {
        assert!(parse_target("https://example.test/file", false).is_err());
        assert!(
            parse_target(
                &format!("ftps://example.test/{}", "x".repeat(MAX_URL_LENGTH)),
                false
            )
            .is_err()
        );
    }
}
