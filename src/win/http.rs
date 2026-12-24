//! Synchronous WinHTTP on the update thread only. Never delegate redirects.
use super::{text, wide};
use hecloop::update::{Error, Result, destination, status};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

fn retry_seconds(value: &str, now: u64) -> Option<u64> {
    use windows_sys::Win32::System::Time::SystemTimeToFileTime;
    if let Ok(n) = value.trim().parse::<u64>() {
        return Some(n);
    }
    if !value.ends_with(" GMT") {
        return None;
    }
    unsafe {
        let mut st = std::mem::zeroed();
        let mut ft = std::mem::zeroed();
        if WinHttpTimeToSystemTime(wide(value).as_ptr(), &mut st) == 0
            || SystemTimeToFileTime(&st, &mut ft) == 0
        {
            return None;
        }
        let ticks = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
        Some(
            (ticks / 10_000_000)
                .saturating_sub(11_644_473_600)
                .saturating_sub(now),
        )
    }
}
#[test]
fn server_retry_delay() {
    assert_eq!(retry_seconds(" 90 ", 7), Some(90));
    assert_eq!(
        retry_seconds("Thu, 01 Jan 2026 00:00:00 GMT", 1767225590),
        Some(10)
    );
    assert_eq!(retry_seconds("NaN", 0), None);
}
struct Internet(*mut c_void);
impl Internet {
    fn new(h: *mut c_void) -> Result<Self> {
        if h.is_null() {
            Err(Error::Offline)
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
pub enum Response {
    Unchanged,
    Body(Vec<u8>, Option<String>),
}
pub fn get(address: &str, limit: usize, step: impl FnMut(usize) -> Result<()>) -> Result<Vec<u8>> {
    match request(address, limit, None, step)? {
        Response::Body(data, _) => Ok(data),
        Response::Unchanged => Err(Error::Invalid),
    }
}

pub fn request(
    address: &str,
    limit: usize,
    etag: Option<&str>,
    mut step: impl FnMut(usize) -> Result<()>,
) -> Result<Response> {
    let start = Instant::now();
    let mut check = |n| {
        if start.elapsed() > Duration::from_secs(60) {
            return Err(Error::Offline);
        }
        step(n)
    };
    check(0)?;
    unsafe {
        let session = Internet::new(WinHttpOpen(
            wide(concat!("HecLoop/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 4000, 4000, 4000, 5000) == 0 {
            return Err(Error::Offline);
        }
        let mut location = address.to_owned();
        for hop in 0..=3 {
            check(0)?;
            let (host, path) = destination(&location, hop > 0)?;
            let conn = Internet::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let req = Internet::new(WinHttpOpenRequest(
                conn.0,
                wide("GET").as_ptr(),
                wide(&format!("/{path}")).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let flags = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION;
            if WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const flags).cast(),
                4,
            ) == 0
            {
                return Err(Error::Offline);
            }
            check(0)?;
            let header = etag
                .filter(|s| {
                    hop == 0
                        && address == hecloop::update::LATEST
                        && hecloop::update_policy::valid_tag(s)
                })
                .map(|s| wide(&format!("If-None-Match: {s}\r\n")));
            let (ptr, len) = header
                .as_ref()
                .map_or((null(), 0), |h| (h.as_ptr(), (h.len() - 1) as u32));
            // A cancelled send must not start another blocking wait for headers.
            let budget = || -> Result<()> {
                let ms = remaining(start.elapsed())?;
                if WinHttpSetTimeouts(req.0, ms.min(4000), ms.min(4000), ms.min(4000), ms) == 0 {
                    return Err(Error::Offline);
                }
                Ok(())
            };
            // The response-header wait has its own timeout, separate from
            // receiving body chunks. Set it before sending the request.
            let response_ms = remaining(start.elapsed())?;
            if WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT,
                (&raw const response_ms).cast(),
                size_of_val(&response_ms) as u32,
            ) == 0
            {
                return Err(Error::Offline);
            }
            budget()?;
            if WinHttpSendRequest(req.0, ptr, len, null(), 0, 0, 0) == 0 {
                return Err(Error::Offline);
            }
            check(0)?;
            budget()?;
            if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
                return Err(Error::Offline);
            }
            check(0)?;
            let mut code = 0u32;
            if WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut code).cast(),
                &mut 4,
                null_mut(),
            ) == 0
            {
                return Err(Error::Offline);
            }
            if matches!(code, 403 | 429 | 503) {
                let mut value = [0u16; 96];
                let mut size = size_of_val(&value) as u32;
                if WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_RETRY_AFTER,
                    null(),
                    value.as_mut_ptr().cast(),
                    &mut size,
                    null_mut(),
                ) != 0
                    && let Some(delay) = retry_seconds(&text(&value), super::updates::now())
                {
                    return Err(Error::RetryAfter(delay.max(1)));
                }
                if code != 503 {
                    let mut seconds = 60;
                    size = size_of_val(&value) as u32;
                    if WinHttpQueryHeaders(
                        req.0,
                        WINHTTP_QUERY_CUSTOM,
                        wide("X-RateLimit-Reset").as_ptr(),
                        value.as_mut_ptr().cast(),
                        &mut size,
                        null_mut(),
                    ) != 0
                        && let Ok(reset) = text(&value).trim().parse::<u64>()
                    {
                        seconds = seconds.max(reset.saturating_sub(super::updates::now()));
                    }
                    return Err(Error::RetryAfter(seconds));
                }
            }
            if code == 304 && header.is_some() {
                check(0)?;
                return Ok(Response::Unchanged);
            }
            if status(code)? {
                let mut next = [0u16; 8193];
                let mut len = size_of_val(&next) as u32;
                if WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_LOCATION,
                    null(),
                    next.as_mut_ptr().cast(),
                    &mut len,
                    null_mut(),
                ) == 0
                {
                    return Err(Error::Invalid);
                }
                location = text(&next);
                continue;
            }
            let mut tag = [0u16; 513];
            let mut size = size_of_val(&tag) as u32;
            let validator = (address == hecloop::update::LATEST
                && hop == 0
                && WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_ETAG,
                    null(),
                    tag.as_mut_ptr().cast(),
                    &mut size,
                    null_mut(),
                ) != 0)
                .then(|| text(&tag));
            let mut body = Vec::new();
            let mut buf = [0u8; 32768];
            loop {
                check(body.len())?;
                budget()?;
                let mut n = 0u32;
                if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                    return Err(Error::Offline);
                }
                if n == 0 {
                    check(body.len())?;
                    return Ok(Response::Body(body, validator));
                }
                if body.len() + n as usize > limit {
                    return Err(Error::Invalid);
                }
                body.extend_from_slice(&buf[..n as usize]);
            }
        }
        Err(Error::Invalid)
    }
}

fn remaining(elapsed: Duration) -> Result<i32> {
    let left = Duration::from_secs(60).saturating_sub(elapsed);
    if left.is_zero() {
        return Err(Error::Offline);
    }
    Ok(left.as_millis().clamp(1, 5000) as i32)
}
#[test]
fn cancellation_before_connect_and_deadline() {
    assert_eq!(remaining(Duration::ZERO), Ok(5000));
    assert_eq!(remaining(Duration::from_millis(59990)), Ok(10));
    assert_eq!(remaining(Duration::from_secs(60)), Err(Error::Offline));
    assert!(matches!(
        request(hecloop::update::LATEST, 1, None, |_| Err(Error::Cancelled)),
        Err(Error::Cancelled)
    ));
}
