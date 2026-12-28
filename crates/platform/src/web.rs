//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Networking::WinHttp::*;

pub(crate) struct Handle(pub(crate) *mut c_void);
impl Handle {
    pub(crate) fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

const LIMIT: usize = 8 << 20;

pub fn get(url: &str) -> Result<String> {
    fetch(url, LIMIT, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// Not more than about `limit` bytes. `so_far` hears how many there are.
pub fn fetch(url: &str, limit: usize, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        // A length of 0 tells WinHTTP to look for a terminating NUL, which wide does not have.
        if wide.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        // Nothing the shell fetches has a reason to travel unencrypted.
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        // SAFETY: the host pointer lies inside wide, which outlives this block.
        let after = u.lpszHostName.0.offset_from(wide.as_ptr()) as usize + u.dwHostNameLength as usize;
        let path = HSTRING::from_wide(&request_path(&wide[after..]));
        let agent = HSTRING::from(concat!("Drift/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, 10000)?;
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        if code != 200 {
            return Err(Error::new(status(code), format!("HTTP {code}")));
        }
        let mut out = vec![];
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 || out.len() > limit {
                break;
            }
            out.extend_from_slice(&b[..n as usize]);
            so_far(out.len());
        }
        Ok(out)
    }
}

/// Send JSON (or nothing, which only asks) and wait for the answer, however long it thinks. The code comes with it, 0 when nothing answered, because
/// what a service refuses it also explains. Without encryption only to this computer. `line` hears every line at once
/// and may end it with `false`.
pub fn post(url: &str, key: Option<&str>, body: &str, mut line: impl FnMut(&str) -> bool) -> (u32, String) {
    send(url, key, body, &mut line).unwrap_or_else(|e| (0, e.message()))
}
fn send(url: &str, key: Option<&str>, body: &str, line: &mut dyn FnMut(&str) -> bool) -> Result<(u32, String)> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        if wide.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        let safe = u.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let here = host == "127.0.0.1";
        if !safe && !here {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: the host pointer lies inside wide, which outlives this block.
        let after = u.lpszHostName.0.offset_from(wide.as_ptr()) as usize + u.dwHostNameLength as usize;
        let path = HSTRING::from_wide(&request_path(&wide[after..]));
        let agent = HSTRING::from(concat!("Drift/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, if here { WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY }, None, None, 0))?;
        // A model on this computer may have to be loaded first.
        WinHttpSetTimeouts(s.0, 5000, 5000, 30_000, 300_000)?;
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let flags = if safe { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = Handle::new(WinHttpOpenRequest(c.0, if body.is_empty() { w!("GET") } else { w!("POST") }, &path, None, None, std::ptr::null(), flags))?;
        // The key is for this address and no other.
        WinHttpSetOption(Some(r.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()))?;
        // It waits that long for the first byte too, not only for the next one.
        WinHttpSetOption(Some(r.0), WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, Some(&300_000u32.to_ne_bytes()))?;
        let mut head = "Content-Type: application/json".to_string();
        if let Some(k) = key {
            head += &format!("\r\nAuthorization: Bearer {k}");
        }
        let head: Vec<u16> = head.encode_utf16().collect();
        WinHttpSendRequest(r.0, Some(&head), (!body.is_empty()).then_some(body.as_ptr() as _), body.len() as u32, body.len() as u32, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        let (mut out, mut told) = (vec![], 0);
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 || out.len() > LIMIT {
                break;
            }
            out.extend_from_slice(&b[..n as usize]);
            while let Some(end) = out[told..].iter().position(|c| *c == b'\n') {
                let go = line(&String::from_utf8_lossy(&out[told..told + end]));
                told += end + 1;
                if !go {
                    return Ok((code, String::new()));
                }
            }
        }
        Ok((code, String::from_utf8_lossy(&out).into_owned()))
    }
}

/// What follows the host in a URL, as the path of a request: `:port` is dropped, a missing path
/// becomes `/` (also before a query), and the `#fragment` is never sent.
fn request_path(rest: &[u16]) -> Vec<u16> {
    let rest = rest.strip_prefix(&[b':' as u16]).map_or(rest, |r| {
        let n = r.iter().take_while(|c| (b'0' as u16..=b'9' as u16).contains(c)).count();
        &r[n..]
    });
    let rest = &rest[..rest.iter().position(|c| *c == b'#' as u16).unwrap_or(rest.len())];
    let mut out = vec![];
    if rest.first() != Some(&(b'/' as u16)) {
        out.push(b'/' as u16);
    }
    out.extend_from_slice(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(s: &str) -> String {
        String::from_utf16(&request_path(&s.encode_utf16().collect::<Vec<_>>())).unwrap()
    }
    #[test]
    fn a_missing_path_is_the_root() {
        assert_eq!(path(""), "/");
        assert_eq!(path("?ics=1"), "/?ics=1");
        assert_eq!(path(":8443"), "/");
        assert_eq!(path(":8443?x=1#f"), "/?x=1");
    }
    #[test]
    fn paths_stay_and_fragments_go() {
        assert_eq!(path("/a/b?x=1#frag"), "/a/b?x=1");
        assert_eq!(path(":443/cal.ics#top"), "/cal.ics");
    }
    #[test]
    fn only_https_is_fetched() {
        assert!(fetch("http://example.com/a", 10, |_| {}).is_err());
        assert!(fetch("", 10, |_| {}).is_err());
        assert_eq!(post("http://example.com/a", Some("k"), "{}", |_| true).0, 0);
    }
    #[test]
    fn a_request_goes_out_and_its_answer_comes_back() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/api/chat", l.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut got, mut b) = (String::new(), [0; 4096]);
            while !got.contains("{\"a\":1}") {
                let n = s.read(&mut b).unwrap();
                got += &String::from_utf8_lossy(&b[..n]);
            }
            s.write_all(b"HTTP/1.1 402 No\r\nContent-Length: 8\r\nConnection: close\r\n\r\none\ntwo\n").unwrap();
            got
        });
        let mut lines = vec![];
        let (code, text) = post(&url, Some("secret"), "{\"a\":1}", |l| {
            lines.push(l.to_string());
            true
        });
        let got = server.join().unwrap();
        assert_eq!((code, text.as_str(), lines), (402, "one\ntwo\n", vec!["one".to_string(), "two".to_string()]));
        assert!(got.starts_with("POST /api/chat ") && got.contains("Bearer secret"));
    }
}
