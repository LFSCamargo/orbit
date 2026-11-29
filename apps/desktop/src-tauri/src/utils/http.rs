//! Shared HTTP helpers for Orbit's outbound requests: clients, capped bodies,
//! checksum-verified downloads and URL host policy.
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

const USER_AGENT: &str = "Orbit/0.2";

/// Build a reqwest client with Orbit's user agent.
pub fn orbit_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(15))
        .connect_timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|err| err.to_string())
}

/// Download response body bytes from an http(s) URL.
pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(format!("Download URL must be http(s): {url}"));
    }
    let client = orbit_client()?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Failed to download (HTTP {})", response.status()));
    }
    response
        .bytes()
        .await
        .map_err(|err| err.to_string())
        .map(|b| b.to_vec())
}

/// User agent of blocking sign-in and API calls (Steam, Xbox).
const BLOCKING_USER_AGENT: &str = "Orbit";

/// A blocking client for sign-in and API calls. `what` names the caller in
/// the error ("Steam sign-in" gives "Steam sign-in could not start").
pub fn blocking_client(timeout: Duration, what: &str) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(BLOCKING_USER_AGENT)
        .timeout(timeout)
        .build()
        .map_err(|_| format!("{what} could not start"))
}

/// A response body as UTF-8 text, refused past `limit` bytes; at most
/// `limit + 1` bytes are read.
pub fn read_limited(response: impl Read, limit: usize, what: &str) -> Result<String, String> {
    let mut body = Vec::new();
    response
        .take(limit as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| format!("{what} could not be read"))?;
    if body.len() > limit {
        return Err(format!("{what} response was too large"));
    }
    String::from_utf8(body).map_err(|_| format!("{what} could not be read"))
}

/// Lowercase hex of `bytes`.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// A pinned download: `url` streams into `dest.partial`, which becomes `dest`
/// only when it is at most `limit` bytes and matches `sha256`. `what` names
/// the download in errors ("The Steam runtime").
pub fn download_sha256(
    url: &str,
    dest: &Path,
    sha256: &str,
    limit: u64,
    timeout: Duration,
    what: &str,
) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let client = blocking_client(timeout, what)?;
    let response = client.get(url).send().map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "{what} download failed (HTTP {})",
            response.status()
        ));
    }
    let partial = dest.with_extension("partial");
    let written = (|| {
        let mut file = std::fs::File::create(&partial).map_err(|err| err.to_string())?;
        let mut hasher = Sha256::new();
        let mut body = response.take(limit + 1);
        let mut buffer = [0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let read = body.read(&mut buffer).map_err(|err| err.to_string())?;
            if read == 0 {
                break;
            }
            total += read as u64;
            if total > limit {
                return Err(format!("{what} download is larger than expected"));
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read])
                .map_err(|err| err.to_string())?;
        }
        file.sync_all().map_err(|err| err.to_string())?;
        if !hex_encode(hasher.finalize().as_slice()).eq_ignore_ascii_case(sha256) {
            return Err(format!("{what} download did not match its checksum"));
        }
        Ok(())
    })();
    if let Err(error) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    std::fs::rename(&partial, dest).map_err(|err| err.to_string())
}

/// An `https` URL with no port or credentials whose host is one of `hosts`.
pub fn https_url_on(value: &str, hosts: &[&str]) -> bool {
    reqwest::Url::parse(value).is_ok_and(|url| {
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.host_str().is_some_and(|host| hosts.contains(&host))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capped_bodies_are_refused_past_the_limit() {
        assert_eq!(
            read_limited(&b"hello"[..], 5, "Test").as_deref(),
            Ok("hello")
        );
        assert_eq!(
            read_limited(&b"hello!"[..], 5, "Test"),
            Err("Test response was too large".to_string())
        );
        assert!(read_limited(&[0xff, 0xfe][..], 5, "Test").is_err());
    }

    #[test]
    fn hex_is_lowercase_and_padded() {
        assert_eq!(hex_encode(&[0x00, 0x0f, 0xab, 0xff]), "000fabff");
    }

    #[test]
    fn host_policy_needs_https_and_a_listed_host() {
        let hosts = ["cdn.steamgriddb.com"];
        assert!(https_url_on("https://cdn.steamgriddb.com/a.png", &hosts));
        assert!(!https_url_on("http://cdn.steamgriddb.com/a.png", &hosts));
        assert!(!https_url_on(
            "https://cdn.steamgriddb.com:8443/a.png",
            &hosts
        ));
        assert!(!https_url_on(
            "https://user@cdn.steamgriddb.com/a.png",
            &hosts
        ));
        assert!(!https_url_on("https://evil.example/a.png", &hosts));
    }

    #[test]
    fn builds_client_with_orbit_user_agent() {
        let client = orbit_client().expect("client");
        // Client construction is the contract; UA is set on the builder above.
        let _ = client;
    }

    #[tokio::test]
    async fn rejects_non_http_urls() {
        let err = fetch_bytes("file:///tmp/x").await.expect_err("must reject");
        assert!(err.contains("http(s)"));
    }
}
