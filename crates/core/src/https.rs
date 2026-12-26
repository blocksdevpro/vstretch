//! One request at a time through Windows' own networking (WinHTTP). It brings
//! the system's certificates and proxy settings, so none are shipped.

use std::{ffi::c_void, ptr, time::Duration};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts,
    },
    core::{Error, HSTRING, PCWSTR, w},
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
    let (host, path) = host_and_path(url)?;
    let millis = |time: Duration| i32::try_from(time.as_millis()).unwrap_or(i32::MAX);
    let (connect, patience) = (millis(CONNECT), millis(patience));

    // Each handle belongs to the one before, and they close in reverse order.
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
    let server = Handle::new(unsafe { WinHttpConnect(session.0, &HSTRING::from(host), PORT, 0) })
        .with_context(|| format!("prepare a connection to {host}"))?;
    // SAFETY: server is live, and the strings outlive the call.
    let request = Handle::new(unsafe {
        WinHttpOpenRequest(
            server.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    })
    .with_context(|| format!("prepare a request to {host}"))?;

    let headers: Vec<u16> = format!("Accept: {accept}").encode_utf16().collect();
    // SAFETY: request is live, and WinHTTP copies the headers during the call.
    unsafe { WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0) }
        .with_context(|| format!("could not reach {host}"))?;
    // SAFETY: the request was sent.
    unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) }
        .with_context(|| format!("{host} did not answer"))?;
    let status = status(&request).context("read the answer")?;
    ensure!(status == 200, "{host} answered {status}");
    read(&request, limit).with_context(|| format!("download from {host}"))
}

fn host_and_path(url: &str) -> Result<(&str, &str)> {
    let rest = url
        .strip_prefix("https://")
        .context("not an HTTPS address")?;
    let slash = rest.find('/').context("address without a path")?;
    Ok(rest.split_at(slash))
}

fn status(request: &Handle) -> Result<u32> {
    let mut status = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: FLAG_NUMBER asks for exactly one u32, and size says there is room.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            ptr::null_mut(),
        )
    }?;
    Ok(status)
}

fn read(request: &Handle, limit: u64) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut piece = [0u8; 16 * 1024];
    loop {
        let mut length = 0;
        // SAFETY: piece is writable for as many bytes as the call is told.
        unsafe {
            WinHttpReadData(
                request.0,
                piece.as_mut_ptr().cast(),
                piece.len() as u32,
                &mut length,
            )
        }?;
        if length == 0 {
            return Ok(body);
        }
        body.extend_from_slice(&piece[..length as usize]);
        ensure!(body.len() as u64 <= limit, "more than {limit} bytes");
    }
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
}
