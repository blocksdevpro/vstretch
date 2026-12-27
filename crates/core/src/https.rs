//! One request at a time through Windows' own networking (WinHTTP). It brings
//! the system's certificates and proxy settings, so none are shipped.

use std::{ffi::c_void, ptr, time::Duration};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
        WinHttpSetTimeouts,
    },
    core::{Error, HSTRING, PCWSTR},
};

const AGENT: &str = concat!("vstretch/", env!("CARGO_PKG_VERSION"));
const PORT: u16 = 443;
/// Longest wait for a name or a connection.
const CONNECT: Duration = Duration::from_secs(5);

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self> {
        if handle.is_null() {
            return Err(Error::from_thread().into());
        }
        Ok(Self(handle))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a live WinHTTP handle that only this owns.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Downloads `url`, up to `limit` bytes. Gives up when the server is silent for
/// `patience`, however much has arrived by then.
///
/// Follows redirects, but never from HTTPS to HTTP, which is WinHTTP's default.
pub fn get(url: &str, accept: &str, limit: u64, patience: Duration) -> Result<Vec<u8>> {
    let headers = format!("Accept: {accept}");
    let (host, _) = host_and_path(url)?;
    let answer = Answer::to("GET", url, &headers, &[], patience)?;
    let status = answer.status().context("read the answer")?;
    ensure!(status == 200, "{host} answered {status}");
    answer
        .read(limit)
        .with_context(|| format!("download from {host}"))
}

/// Sends `body` and returns the status with the answer, up to `limit` bytes.
/// `headers` are separated by line breaks (CR LF). A redirect is an answer like
/// any other: following it would send the body on to someone else.
pub fn post(
    url: &str,
    headers: &str,
    body: &[u8],
    limit: u64,
    patience: Duration,
) -> Result<(u32, Vec<u8>)> {
    let answer = Answer::to("POST", url, headers, body, patience)?;
    Ok((answer.status()?, answer.read(limit)?))
}

/// Each handle belongs to the one after it, so they close from top to bottom.
struct Answer {
    request: Handle,
    _server: Handle,
    _session: Handle,
}

impl Answer {
    /// Sends the request and waits until the server begins to answer.
    fn to(method: &str, url: &str, headers: &str, body: &[u8], patience: Duration) -> Result<Self> {
        let (host, path) = host_and_path(url)?;
        let length = u32::try_from(body.len()).context("too much to send")?;
        let (connect, patience) = (millis(CONNECT), millis(patience));

        // SAFETY: every string is nul-terminated and outlives its call.
        let session = Handle::new(unsafe {
            WinHttpOpen(
                &HSTRING::from(AGENT),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        })
        .context("start Windows networking")?;
        // SAFETY: session is a live handle.
        unsafe { WinHttpSetTimeouts(session.0, connect, connect, patience, patience) }
            .context("set network timeouts")?;
        // SAFETY: session is live, and the name outlives the call.
        let server =
            Handle::new(unsafe { WinHttpConnect(session.0, &HSTRING::from(host), PORT, 0) })
                .with_context(|| format!("prepare a connection to {host}"))?;
        // SAFETY: server is live, and the strings outlive the call.
        let request = Handle::new(unsafe {
            WinHttpOpenRequest(
                server.0,
                &HSTRING::from(method),
                &HSTRING::from(path),
                PCWSTR::null(),
                PCWSTR::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        })
        .with_context(|| format!("prepare a request to {host}"))?;

        if method == "POST" {
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
            // SAFETY: request is live, and this option takes one u32.
            unsafe {
                WinHttpSetOption(
                    Some(request.0.cast_const()),
                    WINHTTP_OPTION_REDIRECT_POLICY,
                    Some(&never),
                )
            }
            .context("turn off redirects")?;
        }

        let headers: Vec<u16> = headers.encode_utf16().collect();
        let headers = (!headers.is_empty()).then_some(headers.as_slice());
        let content = (length > 0).then(|| body.as_ptr().cast());
        // SAFETY: request is live, WinHTTP copies the headers during the call,
        // and the body has `length` bytes and outlives the whole request.
        unsafe { WinHttpSendRequest(request.0, headers, content, length, length, 0) }
            .with_context(|| format!("could not reach {host}"))?;
        // SAFETY: the request was sent.
        unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) }
            .with_context(|| format!("{host} did not answer"))?;
        Ok(Self {
            request,
            _server: server,
            _session: session,
        })
    }

    fn status(&self) -> Result<u32> {
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: FLAG_NUMBER asks for exactly one u32, and size says there is room.
        unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut status).cast()),
                &mut size,
                ptr::null_mut(),
            )
        }?;
        Ok(status)
    }

    fn read(&self, limit: u64) -> Result<Vec<u8>> {
        let mut body = Vec::new();
        let mut piece = [0u8; 16 * 1024];
        loop {
            let mut length = 0;
            // SAFETY: piece is writable for as many bytes as the call is told.
            unsafe {
                WinHttpReadData(
                    self.request.0,
                    piece.as_mut_ptr().cast(),
                    piece.len() as u32,
                    &mut length,
                )
            }?;
            if length == 0 {
                return Ok(body);
            }
            add(&mut body, &piece[..length as usize], limit)?;
        }
    }
}

/// Never holds more than `limit` bytes.
fn add(body: &mut Vec<u8>, piece: &[u8], limit: u64) -> Result<()> {
    let length = (body.len() as u64).saturating_add(piece.len() as u64);
    ensure!(length <= limit, "more than {limit} bytes");
    body.extend_from_slice(piece);
    Ok(())
}

/// At least one, because WinHTTP takes 0 for no limit at all.
fn millis(time: Duration) -> i32 {
    i32::try_from(time.as_millis()).unwrap_or(i32::MAX).max(1)
}

fn host_and_path(url: &str) -> Result<(&str, &str)> {
    let rest = url
        .strip_prefix("https://")
        .context("not an HTTPS address")?;
    let slash = rest.find('/').context("address without a path")?;
    Ok(rest.split_at(slash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_addresses_are_split() {
        assert_eq!(
            host_and_path("https://api.github.com/repos/a/b?c=d").unwrap(),
            ("api.github.com", "/repos/a/b?c=d")
        );
        assert!(host_and_path("http://api.github.com/repos").is_err());
        assert!(host_and_path("https://api.github.com").is_err());
    }

    #[test]
    fn a_body_over_the_limit_is_refused_before_it_is_kept() {
        let mut body = Vec::new();
        add(&mut body, b"1234", 6).unwrap();
        assert!(add(&mut body, b"567", 6).is_err());
        assert_eq!(body, b"1234");
        add(&mut body, b"56", 6).unwrap();
        assert_eq!(body, b"123456");
    }

    #[test]
    fn no_wait_is_endless() {
        assert_eq!(millis(Duration::ZERO), 1);
        assert_eq!(millis(Duration::from_micros(10)), 1);
        assert_eq!(millis(CONNECT), 5000);
        assert_eq!(millis(Duration::MAX), i32::MAX);
    }
}
