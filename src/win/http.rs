//! Synchronous WinHTTP on the update thread only. Never delegate redirects.
use super::{text, wide};
use hecloop::update::{Error, Result, destination, status};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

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
pub fn get(
    address: &str,
    limit: usize,
    mut step: impl FnMut(usize) -> Result<()>,
) -> Result<Vec<u8>> {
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
        if WinHttpSetTimeouts(session.0, 5000, 5000, 8000, 10000) == 0 {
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
            if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(req.0, null_mut()) == 0
            {
                return Err(Error::Offline);
            }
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
            let mut body = Vec::new();
            let mut buf = [0u8; 32768];
            loop {
                check(body.len())?;
                let mut n = 0u32;
                if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                    return Err(Error::Offline);
                }
                if n == 0 {
                    check(body.len())?;
                    return Ok(body);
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
