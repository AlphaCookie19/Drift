//! Sees what is in a window the way a screen reader does: links, buttons and fields with their names. Presses them the same
//! way, so the pointer stays where the user has it.
use crate::util::{self, hwnd, process_path};
use crate::wins;
use drift_core::deeds::{Kind, Thing};
use std::time::{Duration, Instant};
use windows::core::{Interface, Result as Win};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

/// More than that is noise, and costs time and limits.
const MOST: usize = 120;
const NAME: usize = 100;
/// How long a page may take to load.
const PATIENCE: Duration = Duration::from_secs(12);
const BROWSERS: [&str; 8] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen"];

struct Seen {
    thing: Thing,
    secret: bool,
    at: IUIAutomationElement,
}
#[derive(Default)]
pub struct Eyes {
    ui: Option<IUIAutomation>,
    /// The window that was read last, and what is in it. Numbers begin at 1.
    pub window: isize,
    seen: Vec<Seen>,
}

const KINDS: [(UIA_CONTROLTYPE_ID, Kind); 14] = [
    (UIA_SliderControlTypeId, Kind::Slider),
    (UIA_HyperlinkControlTypeId, Kind::Way),
    (UIA_TabItemControlTypeId, Kind::Way),
    (UIA_ListItemControlTypeId, Kind::Way),
    (UIA_TreeItemControlTypeId, Kind::Way),
    (UIA_DataItemControlTypeId, Kind::Way),
    (UIA_ButtonControlTypeId, Kind::Button),
    (UIA_SplitButtonControlTypeId, Kind::Button),
    (UIA_MenuItemControlTypeId, Kind::Button),
    (UIA_CheckBoxControlTypeId, Kind::Button),
    (UIA_RadioButtonControlTypeId, Kind::Button),
    (UIA_EditControlTypeId, Kind::Field),
    (UIA_ComboBoxControlTypeId, Kind::Field),
    (UIA_DocumentControlTypeId, Kind::Field),
];

fn is(ui: &IUIAutomation, p: UIA_PROPERTY_ID, v: VARIANT) -> Win<IUIAutomationCondition> {
    unsafe { ui.CreatePropertyCondition(p, &v) }
}
/// Everything visible with a name that can be used. In a browser only the page, not the browser around it.
fn look(ui: &IUIAutomation, window: isize, page: bool) -> Win<Vec<Seen>> {
    unsafe {
        let mut root = ui.ElementFromHandle(hwnd(window))?;
        let visible = is(ui, UIA_IsOffscreenPropertyId, false.into())?;
        if page {
            let document = is(ui, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId.0.into())?;
            root = root.FindFirst(TreeScope_Descendants, &ui.CreateAndCondition(&document, &visible)?)?;
        }
        let mut kinds: Option<IUIAutomationCondition> = None;
        for (id, _) in KINDS {
            let one = is(ui, UIA_ControlTypePropertyId, id.0.into())?;
            kinds = Some(match kinds {
                Some(k) => ui.CreateOrCondition(&k, &one)?,
                None => one,
            });
        }
        let usable = ui.CreateAndCondition(&visible, &is(ui, UIA_IsEnabledPropertyId, true.into())?)?;
        let cond = ui.CreateAndCondition(&kinds.unwrap_or(usable.clone()), &usable)?;
        let cache = ui.CreateCacheRequest()?;
        for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_IsPasswordPropertyId] {
            cache.AddProperty(p)?;
        }
        let all = root.FindAllBuildCache(TreeScope_Descendants, &cond, &cache)?;
        let mut out: Vec<Seen> = vec![];
        for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            let id = e.CachedControlType()?;
            let Some(kind) = KINDS.iter().find(|k| k.0 == id).map(|k| k.1) else { continue };
            let name: String = e.CachedName().unwrap_or_default().to_string().split_whitespace().collect::<Vec<_>>().join(" ");
            // The page itself, and frames in it.
            if name.is_empty() || page && id == UIA_DocumentControlTypeId {
                continue;
            }
            let thing = Thing { kind, name, window: String::new() };
            // Pictures often lead to the same place as the title next to them.
            if kind == Kind::Way && out.iter().any(|o| o.thing == thing) {
                continue;
            }
            out.push(Seen { thing, secret: e.CachedIsPassword().is_ok_and(|b| b.as_bool()), at: e });
            if out.len() == MOST {
                break;
            }
        }
        Ok(out)
    }
}

fn browser(window: isize) -> bool {
    let exe = process_path(wins::pid(hwnd(window))).map(|p| util::file_stem(&p).to_lowercase()).unwrap_or_default();
    BROWSERS.contains(&exe.as_str())
}

/// Whether `invoke` has anything to go by.
pub(crate) fn pressable(e: &IUIAutomationElement) -> bool {
    let has = |id| unsafe { e.GetCurrentPattern(id) }.is_ok();
    let shown = !unsafe { e.CurrentIsEnabled() }.is_ok_and(|b| !b.as_bool());
    shown && [UIA_InvokePatternId, UIA_TogglePatternId, UIA_ExpandCollapsePatternId, UIA_LegacyIAccessiblePatternId].into_iter().any(has)
}
/// What a click on it would do.
pub(crate) fn invoke(e: &IUIAutomationElement) -> Result<(), String> {
    unsafe {
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            return p.Invoke().map_err(|e| e.message());
        }
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            return p.Toggle().map_err(|e| e.message());
        }
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
            return p.Select().map_err(|e| e.message());
        }
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
            return p.Expand().map_err(|e| e.message());
        }
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId) {
            return p.DoDefaultAction().map_err(|e| e.message());
        }
    }
    Err("It cannot be pressed from here".into())
}
pub(crate) fn automation() -> Result<IUIAutomation, String> {
    let ui: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.map_err(|e| e.message())?;
    // A program that hangs must not take us along.
    if let Ok(two) = ui.cast::<IUIAutomation2>() {
        unsafe {
            let _ = two.SetConnectionTimeout(3000);
            let _ = two.SetTransactionTimeout(6000);
        }
    }
    Ok(ui)
}

impl Eyes {
    /// What stands in the address bar of a browser. Nothing for other windows, and for what does not look like an address.
    pub fn address(&mut self, window: isize) -> Option<String> {
        if !browser(window) {
            return None;
        }
        let ui = self.ui().ok()?;
        unsafe {
            let all = ui.ElementFromHandle(hwnd(window)).ok()?.FindAll(TreeScope_Descendants, &is(&ui, UIA_ControlTypePropertyId, UIA_EditControlTypeId.0.into()).ok()?).ok()?;
            (0..all.Length().ok()?.min(12)).filter_map(|i| all.GetElement(i).ok()).find_map(|e| {
                // Fields of the page itself come later and are called otherwise.
                let name = e.CurrentName().ok()?.to_string().to_lowercase();
                if !name.contains("address") {
                    return None;
                }
                let v = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok()?.CurrentValue().ok()?.to_string();
                (v.contains('.') && !v.contains(' ')).then_some(v)
            })
        }
    }
    fn ui(&mut self) -> Result<IUIAutomation, String> {
        if self.ui.is_none() {
            self.ui = Some(automation()?);
        }
        Ok(self.ui.clone().unwrap())
    }
    /// Wait until nothing changes any more, then list what is there.
    pub fn read(&mut self, window: isize) -> Result<String, String> {
        let ui = self.ui()?;
        (self.window, self.seen) = (window, vec![]);
        let page = browser(window);
        let begun = Instant::now();
        let mut last = None;
        let mut error = String::new();
        loop {
            if !wins::exists(window) {
                return Ok("The window is closed now".into());
            }
            match look(&ui, window, page) {
                Ok(v) => {
                    let state = (wins::title(window), v.iter().map(|s| s.thing.name.clone()).collect::<Vec<_>>());
                    self.seen = v;
                    // An empty page is still loading. Browsers also need a moment before they tell anything at all.
                    let some = self.seen.len() >= if page { 3 } else { 1 };
                    if last.as_ref() == Some(&state) && (some || begun.elapsed() > Duration::from_secs(if page { 8 } else { 3 })) {
                        break;
                    }
                    last = Some(state);
                }
                Err(e) => error = e.message(),
            }
            if begun.elapsed() > PATIENCE {
                break;
            }
            std::thread::sleep(Duration::from_millis(600));
        }
        if last.is_none() {
            return Err(if error.is_empty() { "it does not say".into() } else { error });
        }
        let title = wins::title(window);
        self.seen.iter_mut().for_each(|s| s.thing.window = title.clone());
        let mut out = format!("Window: {title}\n");
        for (i, s) in self.seen.iter().enumerate() {
            let name: String = s.thing.name.chars().take(NAME).collect();
            out += &format!("{}. {}: {name}\n", i + 1, s.thing.kind.name());
        }
        if self.seen.is_empty() {
            out += "Nothing in it can be pressed from here.";
        }
        Ok(out)
    }
    pub fn thing(&self, n: usize) -> Result<Thing, String> {
        let s = n.checked_sub(1).and_then(|i| self.seen.get(i)).ok_or("There is no such number. Use read_window first.")?;
        if s.secret || s.thing.forbidden() {
            return Err(format!("{} is about money or secrets. The user has to do that personally.", s.thing.name));
        }
        Ok(s.thing.clone())
    }
    /// The same thing as when it was read, or nothing: a page can change while somebody thinks about the question.
    fn still(&self, n: usize, t: &Thing) -> Result<&IUIAutomationElement, String> {
        let s = n.checked_sub(1).and_then(|i| self.seen.get(i)).filter(|s| s.thing == *t);
        let name = |e: &IUIAutomationElement| unsafe { e.CurrentName() }.map(|n| n.to_string().split_whitespace().collect::<Vec<_>>().join(" "));
        s.filter(|s| name(&s.at).is_ok_and(|n| n == t.name)).map(|s| &s.at).ok_or_else(|| "The page has changed since. Use read_window again.".into())
    }
    /// The middle of it on the screen, for the pointer. Nothing for what has no place there.
    pub fn place(&self, n: usize) -> Option<(i32, i32)> {
        let r = unsafe { self.seen.get(n.checked_sub(1)?)?.at.CurrentBoundingRectangle() }.ok()?;
        (r.right > r.left && r.bottom > r.top).then_some(((r.left + r.right) / 2, (r.top + r.bottom) / 2))
    }
    pub fn press(&self, n: usize, t: &Thing) -> Result<(), String> {
        invoke(self.still(n, t)?)
    }
    /// Move a slider, and tell where it is then.
    pub fn slide(&self, n: usize, t: &Thing, percent: f32) -> Result<String, String> {
        let e = self.still(n, t)?;
        unsafe {
            let p = e.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId).map_err(|_| "It cannot be moved from here")?;
            let (lo, hi) = (p.CurrentMinimum().unwrap_or(0.0), p.CurrentMaximum().unwrap_or(100.0));
            if hi <= lo {
                return Err("It cannot be moved from here".into());
            }
            let to = lo + (hi - lo) * percent as f64 / 100.0;
            p.SetValue(to).map_err(|e| e.message())?;
            std::thread::sleep(Duration::from_millis(200));
            let now = p.CurrentValue().map_err(|e| e.message())?;
            // Some pages only pretend to have a slider.
            if (now - to).abs() > (hi - lo) * 0.06 {
                return Err(format!("It did not move. It is at {:.0}%.", (now - lo) / (hi - lo) * 100.0));
            }
            Ok(format!("It is at {:.0}% now", (now - lo) / (hi - lo) * 100.0))
        }
    }
    /// Put the caret into a field, and see to it that it is there.
    pub fn focus(&self, n: usize, t: &Thing) -> Result<(), String> {
        let e = self.still(n, t)?;
        unsafe { e.SetFocus() }.map_err(|e| e.message())?;
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(50));
            if unsafe { e.CurrentHasKeyboardFocus() }.is_ok_and(|b| b.as_bool()) {
                return Ok(());
            }
        }
        Err("The field did not take the keyboard, so nothing was typed".into())
    }
}
