//! The real video in a small window that stays on top. Only the browser has it, so the browser's own button for that is
//! pressed: first the one for media next to the address bar, then “picture-in-picture” in what that opens. Where that
//! does not work, a right click on the video itself leads to the same.
use crate::eyes;
use crate::util::hwnd;
use crate::wins;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Parts of the names these buttons have in Chrome, Edge and Brave.
const MEDIA: [&str; 3] = ["music, videos", "media control", "control media"];
const SMALL: [&str; 2] = ["enter picture-in-picture", "enter picture in picture"];
/// The title of the small window.
const TITLES: [&str; 2] = ["picture in picture", "picture-in-picture"];

/// How it went the last time, step by step, for the report.
static STEPS: Mutex<Vec<String>> = Mutex::new(vec![]);
fn step(s: impl Into<String>) {
    if let Ok(mut v) = STEPS.lock() {
        v.push(s.into());
    }
}
pub fn steps() -> String {
    STEPS.lock().map(|v| v.join("; ")).unwrap_or_default()
}

/// Every window of that program that can be seen, the bubbles of its buttons too.
fn windows_of(pid: u32) -> Vec<isize> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize)) };
    all.into_iter().filter(|h| unsafe { IsWindowVisible(*h).as_bool() } && wins::pid(*h) == pid).map(|h| h.0 as isize).collect()
}
fn there(pid: u32) -> bool {
    windows_of(pid).into_iter().any(|h| TITLES.contains(&wins::title(h).to_lowercase().as_str()))
}
/// Something with one of these in its name that can be pressed. What kind of thing it is does not say much: a button that
/// opens something is a menu for some browsers.
fn button(ui: &IUIAutomation, window: isize, names: &[&str]) -> Option<IUIAutomationElement> {
    unsafe {
        let root = ui.ElementFromHandle(hwnd(window)).ok()?;
        names.iter().find_map(|n| {
            let flags = PropertyConditionFlags(PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0);
            let name = ui.CreatePropertyConditionEx(UIA_NamePropertyId, &VARIANT::from(*n), flags).ok()?;
            let all = root.FindAll(TreeScope_Descendants, &name).ok()?;
            (0..all.Length().ok()?.min(8)).filter_map(|i| all.GetElement(i).ok()).find(eyes::pressable)
        })
    }
}
fn until<T>(time: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let since = Instant::now();
    loop {
        if let Some(t) = f() {
            return Some(t);
        }
        if since.elapsed() > Duration::from_millis(time) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}
/// The way through the button for media.
fn by_button(ui: &IUIAutomation, window: isize, pid: u32) -> bool {
    let Some(media) = until(900, || button(ui, window, &MEDIA)) else {
        step("no media button");
        return false;
    };
    if let Err(e) = eyes::invoke(&media) {
        step(format!("media button: {e}"));
        return false;
    }
    let others = || windows_of(pid).into_iter().filter(|h| *h != window);
    let small = until(1800, || others().find_map(|h| button(ui, h, &SMALL)));
    let Some(small) = small else {
        step(format!("nothing for a small video among {} windows", others().count()));
        let _ = eyes::invoke(&media);
        return false;
    };
    let pressed = eyes::invoke(&small);
    let done = until(2500, || there(pid).then_some(())).is_some();
    step(format!("small video pressed ({pressed:?}), there: {done}"));
    // What the first button opened closes by itself only when something else is clicked, and nobody clicks.
    if others().any(|h| button(ui, h, &["exit picture", SMALL[0]]).is_some()) {
        let _ = eyes::invoke(&media);
    }
    done
}

fn right_click(x: i32, y: i32) {
    let one = |flags| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } } };
    unsafe {
        let _ = SetCursorPos(x, y);
        std::thread::sleep(Duration::from_millis(60));
        SendInput(&[one(MOUSEEVENTF_RIGHTDOWN), one(MOUSEEVENTF_RIGHTUP)], size_of::<INPUT>() as i32);
    }
}
/// Where the video is: what calls itself a player, or else the upper left part of the page, where most sites have it.
fn place(ui: &IUIAutomation, window: isize) -> Option<(i32, i32)> {
    let seen = |r: &RECT| r.right - r.left > 200 && r.bottom - r.top > 110;
    unsafe {
        let root = ui.ElementFromHandle(hwnd(window)).ok()?;
        let flags = PropertyConditionFlags(PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0);
        let name = ui.CreatePropertyConditionEx(UIA_NamePropertyId, &VARIANT::from("video player"), flags).ok()?;
        let player = root.FindFirst(TreeScope_Descendants, &name).and_then(|e| e.CurrentBoundingRectangle()).ok().filter(seen);
        if let Some(r) = player {
            return Some(((r.left + r.right) / 2, r.top + (r.bottom - r.top) * 2 / 5));
        }
        let page = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_DocumentControlTypeId.0)).ok()?;
        let r = root.FindFirst(TreeScope_Descendants, &page).and_then(|e| e.CurrentBoundingRectangle()).ok().filter(seen)?;
        Some((r.left + (r.right - r.left) * 35 / 100, r.top + (r.bottom - r.top) * 35 / 100))
    }
}
/// The way through the menu of the video. The first right click may get a menu of the site, the second one gets the browser's.
fn by_menu(ui: &IUIAutomation, window: isize, pid: u32) -> bool {
    let Some((x, y)) = until(1500, || place(ui, window)) else {
        step("no video found on the page");
        return false;
    };
    let top = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
    if top.0 as isize != window {
        step("something lies above the video");
        return false;
    }
    let mut was = POINT::default();
    let _ = unsafe { GetCursorPos(&mut was) };
    let mut item = None;
    for n in 1..=2 {
        right_click(x, y);
        item = until(900, || windows_of(pid).into_iter().filter(|h| *h != window).find_map(|h| button(ui, h, &TITLES)));
        if item.is_some() {
            step(format!("menu after {n} right clicks"));
            break;
        }
    }
    let done = match &item {
        Some(i) => {
            let pressed = eyes::invoke(i);
            let done = until(2500, || there(pid).then_some(())).is_some();
            step(format!("menu pressed ({pressed:?}), there: {done}"));
            done
        }
        None => {
            step("no such line in the menu");
            false
        }
    };
    if !done {
        // Whatever is open now goes away again.
        let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_ESCAPE, dwFlags: flags, ..Default::default() } } };
        for _ in 0..2 {
            unsafe { SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(80));
        }
    }
    let _ = unsafe { SetCursorPos(was.x, was.y) };
    done
}

/// Show the video of this browser window on its own. Takes a few seconds at most; `false` if the browser does not have it.
pub fn pop_out(window: isize) -> bool {
    if let Ok(mut v) = STEPS.lock() {
        v.clear();
    }
    let pid = wins::pid(hwnd(window));
    step(crate::util::process_path(pid).map(|p| crate::util::file_stem(&p).to_string()).unwrap_or_default());
    if there(pid) {
        step("was there already");
        return true;
    }
    let Ok(ui) = eyes::automation() else { return false };
    let away = unsafe { IsIconic(hwnd(window)) }.as_bool();
    if away {
        // It works without showing the window in some browsers. The others need it back for a moment.
        step("minimized");
        if by_button(&ui, window, pid) {
            return true;
        }
        let _ = unsafe { ShowWindowAsync(hwnd(window), SW_RESTORE) };
        std::thread::sleep(Duration::from_millis(450));
        step("back");
    }
    let done = by_button(&ui, window, pid) || {
        let _ = unsafe { SetForegroundWindow(hwnd(window)) };
        std::thread::sleep(Duration::from_millis(120));
        by_menu(&ui, window, pid)
    };
    if away {
        wins::minimize(window);
        std::thread::sleep(Duration::from_millis(400));
    }
    done
}
