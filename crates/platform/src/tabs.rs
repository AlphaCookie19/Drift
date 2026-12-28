//! The tab of a browser that plays something, brought to the front.
use crate::eyes;
use crate::util::hwnd;
use crate::wins;
use windows::core::Interface;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

fn tab(ui: &IUIAutomation, window: isize, title: &str) -> Option<IUIAutomationElement> {
    unsafe {
        let root = ui.ElementFromHandle(hwnd(window)).ok()?;
        let flags = PropertyConditionFlags(PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0);
        let name = ui.CreatePropertyConditionEx(UIA_NamePropertyId, &VARIANT::from(title), flags).ok()?;
        let kind = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_TabItemControlTypeId.0)).ok()?;
        root.FindFirst(TreeScope_Descendants, &ui.CreateAndCondition(&name, &kind).ok()?).ok()
    }
}
/// Show the window and the tab with that title. Where it is not found, the first of the windows comes to the front.
pub fn show(windows: &[isize], title: &str) {
    let Some(first) = windows.first() else { return };
    // The title of a window is that of the tab in front.
    if let Some(w) = windows.iter().find(|w| !title.is_empty() && wins::title(**w).contains(title)) {
        return wins::front(*w);
    }
    let Ok(ui) = eyes::automation() else { return wins::front(*first) };
    let found = |w: isize| (!title.is_empty()).then(|| tab(&ui, w, title)).flatten();
    let there = windows.iter().find_map(|w| Some((*w, found(*w)?)));
    wins::front(there.as_ref().map_or(*first, |t| t.0));
    // Some browsers tell their tabs only while they can be seen.
    let there = there.map(|t| t.1).or_else(|| {
        std::thread::sleep(std::time::Duration::from_millis(400));
        found(*first)
    });
    if let Some(t) = there {
        unsafe {
            let select = t.GetCurrentPattern(UIA_SelectionItemPatternId).and_then(|p| p.cast::<IUIAutomationSelectionItemPattern>()).and_then(|p| p.Select());
            if select.is_err() {
                let _ = eyes::invoke(&t);
            }
        }
    }
}
