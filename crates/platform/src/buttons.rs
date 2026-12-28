//! What the buttons of the Windows taskbar say about themselves, read once before it is hidden: apps send the number of
//! unread messages only when it changes, and what they sent before is there.
use crate::eyes;
use crate::taskbar::explorer_bars;
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::UI::Accessibility::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// The id of the app, as far as Windows tells.
    pub app: String,
    /// Its name, help and state, for screen readers.
    pub texts: [String; 3],
}
static LAST: Mutex<Vec<Button>> = Mutex::new(vec![]);
/// As they were the last time, for the report.
pub fn last() -> Vec<Button> {
    LAST.lock().map(|l| l.clone()).unwrap_or_default()
}

fn look() -> Vec<Button> {
    let mut out = vec![];
    let Ok(ui) = eyes::automation() else { return out };
    for bar in explorer_bars() {
        let Ok(root) = (unsafe { ui.ElementFromHandle(bar) }) else { continue };
        let all = unsafe { ui.CreateTrueCondition().and_then(|all| root.FindAll(TreeScope_Descendants, &all)) };
        let Ok(all) = all else { continue };
        for i in 0..unsafe { all.Length() }.unwrap_or(0).min(300) {
            unsafe {
                let Ok(e) = all.GetElement(i) else { continue };
                let id = e.CurrentAutomationId().unwrap_or_default().to_string();
                let Some(app) = id.strip_prefix("Appid: ") else { continue };
                let text = |t: windows::core::Result<windows::core::BSTR>| t.unwrap_or_default().to_string();
                out.push(Button { app: app.trim().into(), texts: [text(e.CurrentName()), text(e.CurrentHelpText()), text(e.CurrentItemStatus())] });
            }
        }
    }
    out
}
/// Does not wait longer than that: whoever starts wants to see something.
pub fn read(time: Duration) -> Vec<Button> {
    let (tx, rx) = channel();
    crate::util::thread("buttons", move || {
        let all = look();
        if let Ok(mut l) = LAST.lock() {
            l.clone_from(&all);
        }
        let _ = tx.send(all);
    });
    rx.recv_timeout(time).unwrap_or_default()
}
