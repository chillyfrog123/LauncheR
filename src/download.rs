//! Small, bounded HTTPS downloads using Windows' system proxy and certificate store.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::{Win32::Networking::WinHttp::*, core::w};
struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Option<Self> {
        if h.is_null() { None } else { Some(Self(h)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

pub fn get(host: &str, path: &str, limit: usize) -> Option<Vec<u8>> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let host = wide(host);
    let path = wide(path);
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("LauncheR-PluginStore/1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000) == 0 {
            return None;
        }
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut len = 4;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            std::ptr::from_mut(&mut status).cast(),
            &mut len,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut bytes = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut n = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0
                || bytes.len() + n as usize > limit
            {
                return None;
            }
            if n == 0 {
                return Some(bytes);
            }
            bytes.extend_from_slice(&buf[..n as usize]);
        }
    }
}
