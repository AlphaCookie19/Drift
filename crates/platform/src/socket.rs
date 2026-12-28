//! A conversation over a WebSocket, always encrypted.
use crate::web::Handle;
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;

pub struct Socket {
    h: *mut std::ffi::c_void,
    /// Whether it is open. Sending and closing take turns.
    open: Mutex<bool>,
}
// SAFETY: WinHTTP lets one thread send while another one receives. Two never send at once, because of the lock.
unsafe impl Send for Socket {}
unsafe impl Sync for Socket {}

impl Socket {
    pub fn open(host: &str, path: &str) -> Result<Socket> {
        unsafe {
            let agent = HSTRING::from(concat!("Drift/", env!("CARGO_PKG_VERSION")));
            let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
            WinHttpSetTimeouts(s.0, 5000, 8000, 10000, 15000)?;
            let c = Handle::new(WinHttpConnect(s.0, &HSTRING::from(host), 443, 0))?;
            let r = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(path), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
            WinHttpSetOption(Some(r.0 as _), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)?;
            WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
            // Nobody may say anything for a long time.
            let _ = WinHttpSetTimeouts(r.0, 0, 0, 10000, 0);
            let h = WinHttpWebSocketCompleteUpgrade(r.0, None);
            if h.is_null() {
                return Err(Error::from_thread());
            }
            // It keeps what it needs of the other three.
            Ok(Socket { h, open: Mutex::new(true) })
        }
    }
    pub fn send(&self, text: &str) -> bool {
        let open = self.open.lock().unwrap();
        *open && unsafe { WinHttpWebSocketSend(self.h, WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, Some(text.as_bytes())) } == 0
    }
    /// The next whole message. `Err` when there are no more, with what the other side said about that.
    pub fn receive(&self) -> std::result::Result<Vec<u8>, String> {
        let mut out = vec![];
        let mut b = vec![0u8; 64 << 10];
        loop {
            let (mut n, mut kind) = (0, WINHTTP_WEB_SOCKET_BUFFER_TYPE::default());
            let e = unsafe { WinHttpWebSocketReceive(self.h, b.as_mut_ptr() as _, b.len() as u32, &mut n, &mut kind) };
            if e != 0 {
                return Err(format!("connection lost ({e})"));
            }
            out.extend_from_slice(&b[..n as usize]);
            match kind {
                WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE => return Err(self.reason()),
                WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE | WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE => return Ok(out),
                _ if out.len() > 16 << 20 => return Err("too much at once".into()),
                _ => {}
            }
        }
    }
    fn reason(&self) -> String {
        let (mut code, mut b, mut n) = (0u16, [0u8; 123], 0u32);
        unsafe { WinHttpWebSocketQueryCloseStatus(self.h, &mut code, Some(b.as_mut_ptr() as _), b.len() as u32, &mut n) };
        format!("{code} {}", String::from_utf8_lossy(&b[..(n as usize).min(b.len())]))
    }
    /// Whoever waits in `receive` comes back.
    pub fn close(&self) {
        let mut open = self.open.lock().unwrap();
        if std::mem::take(&mut *open) {
            let _ = unsafe { WinHttpCloseHandle(self.h) };
        }
    }
}
impl Drop for Socket {
    fn drop(&mut self) {
        self.close();
    }
}
