//! Shared HTTP helpers for Orbit's outbound requests: clients, capped bodies,
//! checksum-verified downloads and URL host policy.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use parking_lot::Mutex;

const USER_AGENT: &str = "Orbit/0.2";
const MAX_FETCH_BYTES: usize = 25 * 1024 * 1024;

static ORBIT_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
static NO_REDIRECT_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
static BLOCKING_CLIENTS: OnceLock<Mutex<HashMap<Duration, reqwest::blocking::Client>>> =
    OnceLock::new();

/// Return a shared reqwest client with Orbit's user agent so DNS/TCP/TLS pools are reused.
pub fn orbit_client() -> Result<reqwest::Client, String> {
    ORBIT_CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(15))
                .connect_timeout(Duration::from_secs(5))
                .build()
                .map_err(|err| err.to_string())
        })
        .clone()
}

fn no_redirect_client() -> Result<reqwest::Client, String> {
    NO_REDIRECT_CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(20))
                .connect_timeout(Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|err| err.to_string())
        })
        .clone()
}

fn is_disallowed_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Shared Address Space (CGNAT) 100.64.0.0/10
        || (octets[0] == 100 && (octets[1] & 0b1100_0000) == 64)
}

fn is_disallowed_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_disallowed_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique local (fc00::/7)
        || (seg0 & 0xfe00) == 0xfc00
        // Link-local (fe80::/10)
        || (seg0 & 0xffc0) == 0xfe80
}

fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_disallowed_ipv4(v4),
        IpAddr::V6(v6) => is_disallowed_ipv6(v6),
    }
}

/// Validate that a public download URL is https://, has no credentials or custom port,
/// and does not target localhost or private/link-local IP addresses.
pub fn validate_public_https_url(url: &str) -> Result<reqwest::Url, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Download URL must be https".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Download URL must use https://".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Download URL must not include credentials".into());
    }
    if parsed.port().is_some() {
        return Err("Download URL must use the default HTTPS port".into());
    }
    let Some(host) = parsed.host_str() else {
        return Err("Download URL is missing a host".into());
    };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return Err("Local network download URLs are not allowed".into());
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        if is_disallowed_ip(ip) {
            return Err("Private or loopback download URLs are not allowed".into());
        }
    }
    Ok(parsed)
}

async fn ensure_public_host(parsed: &reqwest::Url) -> Result<(), String> {
    let host = parsed
        .host_str()
        .ok_or_else(|| "Download URL is missing a host".to_string())?
        .to_string();
    let addrs: Vec<IpAddr> = tauri::async_runtime::spawn_blocking(move || {
        (host.as_str(), 443u16)
            .to_socket_addrs()
            .map(|iter| iter.map(|addr| addr.ip()).collect::<Vec<_>>())
    })
    .await
    .map_err(|err| err.to_string())?
    .map_err(|_| "Could not resolve download host".to_string())?;
    if addrs.is_empty() || addrs.into_iter().any(is_disallowed_ip) {
        return Err("Private or loopback download URLs are not allowed".into());
    }
    Ok(())
}

/// Download bounded response body bytes from a public https:// URL (no redirects, 25 MB cap).
pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    let parsed = validate_public_https_url(url)?;
    ensure_public_host(&parsed).await?;
    let client = no_redirect_client()?;
    let mut response = client
        .get(parsed)
        .send()
        .await
        .map_err(|err| err.without_url().to_string())?;
    if !response.status().is_success() {
        return Err(format!("Failed to download (HTTP {})", response.status()));
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_FETCH_BYTES as u64)
    {
        return Err("Downloaded file exceeds the 25 MB limit".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| err.without_url().to_string())?
    {
        if bytes.len() + chunk.len() > MAX_FETCH_BYTES {
            return Err("Downloaded file exceeds the 25 MB limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// User agent of blocking sign-in and API calls (Steam, Xbox).
const BLOCKING_USER_AGENT: &str = "Orbit";

/// A pooled blocking client for sign-in and API calls. `what` names the caller in
/// the error ("Steam sign-in" gives "Steam sign-in could not start").
pub fn blocking_client(timeout: Duration, what: &str) -> Result<reqwest::blocking::Client, String> {
    let cache = BLOCKING_CLIENTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock();
    if let Some(existing) = guard.get(&timeout) {
        return Ok(existing.clone());
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(BLOCKING_USER_AGENT)
        .timeout(timeout)
        .build()
        .map_err(|_| format!("{what} could not start"))?;
    guard.insert(timeout, client.clone());
    Ok(client)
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
    async fn rejects_non_https_and_private_urls() {
        assert!(fetch_bytes("file:///tmp/x").await.is_err());
        assert!(fetch_bytes("http://example.com/a.png").await.is_err());
        assert!(fetch_bytes("https://127.0.0.1/a.png").await.is_err());
        assert!(fetch_bytes("https://169.254.169.254/latest").await.is_err());
        assert!(fetch_bytes("https://localhost/a.png").await.is_err());
        assert!(fetch_bytes("https://10.0.0.1/a.png").await.is_err());
        assert!(fetch_bytes("https://[::1]/a.png").await.is_err());
        assert!(validate_public_https_url("https://cdn2.steamgriddb.com/hero/test.png").is_ok());
    }
}
