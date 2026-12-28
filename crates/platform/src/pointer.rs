//! Shows the pointer of the assistant above everything else. Clicks go through it, and the user's own stays where it is.
use drift_core::color::{rgb, Color};
use drift_core::pointer::{draw, on_the_way, TIP};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

const TRAVEL: Duration = Duration::from_millis(450);
const PRESS: Duration = Duration::from_millis(380);
/// How long it stays when nothing more happens.
const STAYS: Duration = Duration::from_millis(2600);
const FADE: Duration = Duration::from_millis(300);
const FRAME: Duration = Duration::from_millis(12);

static COLOR: AtomicU32 = AtomicU32::new(0x7aa2f7);
/// Like the rest of the interface.
pub fn color(c: Color) {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    COLOR.store(q(c.r) << 16 | q(c.g) << 8 | q(c.b), Relaxed);
}

enum Cmd {
    Go(f32, f32),
    Press,
}
/// It is gone as soon as this is dropped.
pub struct Pointer(Sender<Cmd>);
impl Default for Pointer {
    fn default() -> Self {
        let (tx, rx) = channel();
        crate::util::thread("pointer", move || run(rx));
        Pointer(tx)
    }
}
impl Pointer {
    /// Go there, in pixels of the screen. Comes back when it has arrived.
    pub fn go(&self, x: i32, y: i32) {
        if self.0.send(Cmd::Go(x as f32, y as f32)).is_ok() {
            std::thread::sleep(TRAVEL + Duration::from_millis(60));
        }
    }
    pub fn press(&self) {
        let _ = self.0.send(Cmd::Press);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
fn window() -> Result<HWND> {
    unsafe {
        let me = GetModuleHandleW(None)?;
        let class = w!("DriftPointer");
        // Fails when it is already there, which is just as good.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: class, ..Default::default() });
        CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(me.into()), None)
    }
}
fn scale(x: f32, y: f32) -> f32 {
    let (mut dx, mut dy) = (96, 96);
    unsafe {
        let m = MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    dx as f32 / 96.0
}
/// Put the picture there, with its tip at that point.
fn show(h: HWND, at: (f32, f32), lag: (f32, f32), pressed: f32, alpha: f32) -> Result<()> {
    let k = scale(at.0, at.1);
    let (n, pixels) = draw(k, rgb(COLOR.load(Relaxed)), lag, pressed, alpha);
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let head =
            BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n as i32, biHeight: -(n as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let made = CreateDIBSection(Some(screen), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0);
        let done = made.and_then(|b| {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
            let old = SelectObject(dc, b.into());
            let place = POINT { x: (at.0 - TIP.0 * k).round() as i32, y: (at.1 - TIP.1 * k).round() as i32 };
            let size = SIZE { cx: n as i32, cy: n as i32 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let r = UpdateLayeredWindow(h, Some(screen), Some(&place), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
            r
        });
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        done
    }
}

fn run(rx: Receiver<Cmd>) {
    // Nobody needs a window until there is something to show.
    let Ok(mut next) = rx.recv().map(Some) else { return };
    let Ok(h) = window() else { return };
    let (x, y) = crate::util::cursor();
    let (mut from, mut to, mut at) = ((x as f32, y as f32), (x as f32, y as f32), (x as f32, y as f32));
    let mut icon = at;
    let (mut left, mut busy) = (Instant::now(), Instant::now());
    let mut pressed: Option<Instant> = None;
    let mut shown = false;
    loop {
        let now = Instant::now();
        match next.take() {
            Some(Cmd::Go(x, y)) => {
                if !shown {
                    // It sets out from where the user is looking.
                    let (x, y) = crate::util::cursor();
                    (at, icon) = ((x as f32, y as f32), (x as f32, y as f32));
                }
                (from, to, left) = (at, (x, y), now);
                (busy, pressed) = (now + TRAVEL, None);
            }
            Some(Cmd::Press) => (pressed, busy) = (Some(now), now + PRESS),
            None => {}
        }
        at = on_the_way(from, to, (now - left).as_secs_f32() / TRAVEL.as_secs_f32());
        // The icon comes after it.
        icon = (icon.0 + (at.0 - icon.0) * 0.16, icon.1 + (at.1 - icon.1) * 0.16);
        let push = pressed.map_or(0.0, |p| (now - p).as_secs_f32() / PRESS.as_secs_f32());
        if push >= 1.0 {
            pressed = None;
        }
        let idle = now.saturating_duration_since(busy);
        let alpha = 1.0 - (idle.saturating_sub(STAYS).as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        let k = scale(at.0, at.1);
        let moves = idle < Duration::from_millis(700);
        if alpha > 0.0 {
            if show(h, at, ((icon.0 - at.0) / k, (icon.1 - at.1) / k), if push < 1.0 { push } else { 0.0 }, alpha).is_err() {
                break;
            }
            if !std::mem::replace(&mut shown, true) {
                let _ = unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
            }
            // Something may have opened above it.
            let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        } else if std::mem::replace(&mut shown, false) {
            let _ = unsafe { ShowWindow(h, SW_HIDE) };
        }
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        // While nothing moves there is nothing to draw.
        let wait = match () {
            _ if moves || shown && idle > STAYS => FRAME,
            _ if shown => (STAYS - idle).min(Duration::from_millis(200)),
            _ => Duration::from_secs(1),
        };
        next = match rx.recv_timeout(wait) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
    }
    let _ = unsafe { DestroyWindow(h) };
}
