#[cfg(target_os = "windows")]
use windows::core::{w, PCWSTR};
#[cfg(target_os = "windows")]
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_LOCATION,
};

pub const RELEASES_PAGE_URL: &str = "https://github.com/sh00von/netbar/releases/latest";

#[derive(Debug, Clone)]
pub enum UpdateCheckOutcome {
    UpdateAvailable { latest: String, url: String },
    UpToDate,
    Failed,
}

/// Checks the latest GitHub release by inspecting the 302 Location redirect of
/// `https://github.com/sh00von/netbar/releases/latest` (no `api.github.com` rate limits!).
pub fn check_latest_release() -> UpdateCheckOutcome {
    let Some(location) = fetch_latest_release_redirect() else {
        return UpdateCheckOutcome::Failed;
    };
    let Some(tag) = extract_tag_from_release_url(&location) else {
        return UpdateCheckOutcome::Failed;
    };

    let current = env!("CARGO_PKG_VERSION");
    if is_newer_version(current, &tag) {
        UpdateCheckOutcome::UpdateAvailable {
            latest: tag,
            url: location,
        }
    } else {
        UpdateCheckOutcome::UpToDate
    }
}

#[cfg(target_os = "windows")]
fn fetch_latest_release_redirect() -> Option<String> {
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

        let connect = WinHttpConnect(session, w!("github.com"), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let request = WinHttpOpenRequest(
            connect,
            w!("HEAD"),
            w!("/sh00von/netbar/releases/latest"),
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

        // Disable auto-redirect so we read the 302 Location header directly
        let disable_flag = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
        let _ = WinHttpSetOption(
            Some(request),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&disable_flag),
        );

        let sent = WinHttpSendRequest(request, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok();

        let mut location = None;
        if sent {
            let mut buf = [0u16; 512];
            let mut buf_bytes = (buf.len() * std::mem::size_of::<u16>()) as u32;
            if WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                Some(buf.as_mut_ptr() as *mut _),
                &mut buf_bytes,
                std::ptr::null_mut(),
            )
            .is_ok()
            {
                let wchar_len = (buf_bytes as usize) / std::mem::size_of::<u16>();
                let raw = String::from_utf16_lossy(&buf[..wchar_len]);
                let trimmed = raw.trim_end_matches('\0').trim().to_string();
                if !trimmed.is_empty() {
                    location = Some(trimmed);
                }
            }
        }

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);

        location
    }
}

#[cfg(target_os = "linux")]
fn fetch_latest_release_redirect() -> Option<String> {
    let ua = format!("NetBar/{}", env!("CARGO_PKG_VERSION"));
    let output = std::process::Command::new("curl")
        .args(["-fsSI", "--max-time", "6", "-A", &ua, RELEASES_PAGE_URL])
        .output()
        .ok()?;
    let headers = String::from_utf8_lossy(&output.stdout);
    for line in headers.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("location") {
                let loc = v.trim();
                if !loc.is_empty() {
                    return Some(loc.to_string());
                }
            }
        }
    }
    None
}

pub fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let marker = "/releases/tag/";
    let idx = url.find(marker)?;
    let rest = &url[idx + marker.len()..];
    let tag = rest.split(['?', '#', '/']).next()?.trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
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
    fn extracts_tag_from_redirect_location() {
        assert_eq!(
            extract_tag_from_release_url("https://github.com/sh00von/netbar/releases/tag/v1.0.2")
                .as_deref(),
            Some("v1.0.2")
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/sh00von/netbar/releases/tag/v2.1.0?foo=bar"
            )
            .as_deref(),
            Some("v2.1.0")
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/sh00von/netbar/releases"),
            None
        );
    }

    #[test]
    fn compares_semver_correctly() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(is_newer_version("1.0.2", "v1.1.0"));
        assert!(is_newer_version("1.0.2", "v2.0.0"));
        assert!(!is_newer_version("1.0.2", "v1.0.2"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
    }
}
