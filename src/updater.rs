use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
};

pub const RELEASES_PAGE_URL: &str = "https://github.com/sh00von/netbar/releases/latest";

#[derive(Debug, Clone)]
pub enum UpdateCheckOutcome {
    UpdateAvailable { latest: String, url: String },
    UpToDate,
    Failed,
}

/// Checks GitHub's latest release API via native WinHTTP (zero extra TLS/HTTP crates).
pub fn check_latest_release() -> UpdateCheckOutcome {
    let Some(body) = fetch_github_latest_json() else {
        return UpdateCheckOutcome::Failed;
    };
    let Some(tag) = extract_json_string(&body, "tag_name") else {
        return UpdateCheckOutcome::Failed;
    };
    let url = extract_json_string(&body, "html_url").unwrap_or_else(|| RELEASES_PAGE_URL.into());

    let current = env!("CARGO_PKG_VERSION");
    if is_newer_version(current, &tag) {
        UpdateCheckOutcome::UpdateAvailable { latest: tag, url }
    } else {
        UpdateCheckOutcome::UpToDate
    }
}

fn fetch_github_latest_json() -> Option<String> {
    unsafe {
        let ua: Vec<u16> = format!("NetBar/{}", env!("CARGO_PKG_VERSION"))
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, 5000, 5000, 5000, 8000);

        let connect = WinHttpConnect(session, w!("api.github.com"), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            w!("/repos/sh00von/netbar/releases/latest"),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let sent = WinHttpSendRequest(request, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok();

        let mut data = Vec::new();
        if sent {
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(request, &mut avail).is_err() || avail == 0 {
                    break;
                }
                let to_read = avail.min(16384) as usize;
                let mut chunk = vec![0u8; to_read];
                let mut read: u32 = 0;
                if WinHttpReadData(
                    request,
                    chunk.as_mut_ptr() as *mut _,
                    to_read as u32,
                    &mut read,
                )
                .is_err()
                    || read == 0
                {
                    break;
                }
                data.extend_from_slice(&chunk[..read as usize]);
                if data.len() > 256 * 1024 {
                    break;
                }
            }
        }

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);

        if data.is_empty() {
            None
        } else {
            String::from_utf8(data).ok()
        }
    }
}

/// Minimal zero-dependency extractor for top-level `"key":"value"` JSON strings.
pub fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let inner = &after_colon[1..];
    let mut out = String::new();
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn parse_semver(s: &str) -> Option<(u32, u32, u32)> {
    let clean = s.trim().trim_start_matches('v').trim_start_matches('V');
    let clean = clean.split('-').next().unwrap_or(clean);
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_tag_and_url_from_github_json() {
        let sample = r#"{"url":"https://api.github.com","html_url":"https://github.com/sh00von/netbar/releases/tag/v1.1.0","tag_name":"v1.1.0"}"#;
        assert_eq!(
            extract_json_string(sample, "tag_name").as_deref(),
            Some("v1.1.0")
        );
        assert_eq!(
            extract_json_string(sample, "html_url").as_deref(),
            Some("https://github.com/sh00von/netbar/releases/tag/v1.1.0")
        );
    }

    #[test]
    fn compares_semver_correctly() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.0.0", "v2.0.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
    }
}
