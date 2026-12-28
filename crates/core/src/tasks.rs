//! Which app buttons the bar shows, and matching windows to apps.
use crate::config::Setup;

/// The app that is also the desktop.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub windows: Vec<isize>,
    pub pinned: bool,
}

/// `order` is the user's arrangement and survives between calls; new apps go to its end.
/// `windows` are `(window, app id)`, front to back.
pub fn arrange(order: &mut Vec<String>, pins: &[String], windows: &[(isize, String)], hidden: &[String]) -> Vec<Task> {
    let mut seen = std::collections::HashSet::new();
    order.retain(|id| (pins.contains(id) || windows.iter().any(|w| w.1 == *id)) && seen.insert(id.clone()));
    for p in pins {
        if !order.contains(p) {
            // After the pin before it, so that pins keep their order when nothing was moved.
            let i = pins.iter().position(|x| x == p).unwrap_or(0);
            let at = pins[..i].iter().rev().find_map(|q| order.iter().position(|o| o == q)).map_or(0, |x| x + 1);
            order.insert(at, p.clone());
        }
    }
    // Older windows are at the back.
    for (_, id) in windows.iter().rev() {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    order.iter().filter(|id| !hidden.contains(id)).map(|id| Task { id: id.clone(), windows: windows.iter().filter(|w| w.1 == *id).map(|w| w.0).collect(), pinned: pins.contains(id) }).collect()
}

/// Which group on the bar an app belongs to. First the shortcuts, which are not open. Then what is open: the apps of the
/// first setup, those of the next one, and those of none. An app that is in several setups counts for the first of them.
fn group(t: &Task, setups: &[Setup]) -> (bool, usize) {
    let of = || setups.iter().position(|s| s.items.iter().any(|i| i.open == t.id)).unwrap_or(usize::MAX);
    if t.windows.is_empty() {
        (false, 0)
    } else {
        (true, of())
    }
}
/// Side by side what belongs together, each group in the order it had.
pub fn together(mut tasks: Vec<Task>, setups: &[Setup]) -> Vec<Task> {
    tasks.sort_by_key(|t| group(t, setups));
    tasks
}
/// Which setup's apps begin there. `None`: shortcuts, or what belongs to no setup.
pub fn setup_at(tasks: &[Task], i: usize, setups: &[Setup]) -> Option<usize> {
    let (open, of) = group(tasks.get(i)?, setups);
    (open && of < setups.len()).then_some(of)
}
/// A group is being dragged, and the pointer is at `x`. Beside which one does it belong now? `all`: the groups that can be
/// seen, from left to right, with the middle of each.
pub fn passed(all: &[(usize, f32)], held: usize, x: f32) -> Option<usize> {
    let i = all.iter().position(|g| g.0 == held)?;
    let left = all[..i].iter().find(|g| x < g.1);
    let right = all[i + 1..].iter().rev().find(|g| x > g.1);
    left.or(right).map(|g| g.0)
}
/// When there is only room for `n`, shortcuts leave before anything that is open: the last of them go to the end.
pub fn squeezed(mut tasks: Vec<Task>, n: usize) -> Vec<Task> {
    let shortcuts = tasks.iter().take_while(|t| t.windows.is_empty()).count();
    let out = tasks.len().saturating_sub(n).min(shortcuts);
    tasks[shortcuts - out..].rotate_left(out);
    tasks
}
/// Before which of the first `n` there is a line, because another group begins.
pub fn lines(tasks: &[Task], n: usize, setups: &[Setup]) -> Vec<usize> {
    let of: Vec<_> = tasks.iter().take(n).map(|t| group(t, setups)).collect();
    (1..of.len()).filter(|i| of[*i] != of[*i - 1]).collect()
}

/// Apps that had no window and have one now.
pub fn opened<'a>(before: &'a [Task], now: &'a [Task]) -> impl Iterator<Item = &'a Task> {
    now.iter().filter(|t| !t.windows.is_empty() && !before.iter().any(|b| b.id == t.id && !b.windows.is_empty()))
}

/// The window of an app to bring forward when one of its messages is clicked: the one in use, or else the
/// one that was used last. `windows` are front to back.
pub fn to_show(windows: &[isize], active: isize) -> Option<isize> {
    windows.iter().find(|w| **w == active).or(windows.first()).copied()
}

/// What is left of `tasks` for a screen that shows only its own windows. `pins`: whether pinned apps stay without one.
pub fn only(tasks: &[Task], pins: bool, here: impl Fn(isize) -> bool) -> Vec<Task> {
    let own = tasks.iter().map(|t| Task { id: t.id.clone(), windows: t.windows.iter().copied().filter(|w| here(*w)).collect(), pinned: t.pinned });
    own.filter(|t| !t.windows.is_empty() || pins && t.pinned).collect()
}

/// Pins first and in their order, then the rest as it was. For when the pins become known after the open windows.
pub fn pins_first(order: &mut [String], pins: &[String]) {
    order.sort_by_key(|id| pins.iter().position(|p| p == id).unwrap_or(pins.len()));
}

/// Whether a Start shortcut already lists a game found in a Steam library.
pub fn same_steam_game(id: &str, name: &str, game_id: &str, game_name: &str) -> bool {
    // The shortcut and the manifest can differ in punctuation or trailing spaces.
    if id.starts_with("steam://rungameid/") {
        id == game_id
    } else {
        name == game_name
    }
}

/// Finds the installed app a window belongs to. `apps` are `(id, program behind the shortcut)`.
pub fn match_app(aumid: &str, exe: &str, apps: &[(&str, &str)]) -> Option<usize> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !aumid.is_empty() {
        if let Some(i) = apps.iter().position(|a| same(a.0, aumid)) {
            return Some(i);
        }
    }
    if exe.is_empty() {
        return None;
    }
    // Folder windows do not say whose they are.
    if exe.to_lowercase().ends_with("\\explorer.exe") {
        if let Some(i) = apps.iter().position(|a| same(a.0, EXPLORER)) {
            return Some(i);
        }
    }
    if let Some(i) = apps.iter().position(|a| same(a.1, exe)) {
        return Some(i);
    }
    // Launchers that update themselves: `…\Name\Update.exe` or `…\Name\Name.exe` starts `…\Name\app-1.2\Name.exe`.
    let split = |p: &str| p.rfind('\\').map(|i| (p[..=i].to_lowercase(), p[i + 1..].to_lowercase()));
    let (dir, name) = split(exe)?;
    let same_name = apps.iter().position(|a| split(a.1).is_some_and(|(d, n)| (n == "update.exe" || n == name) && dir.starts_with(&d)));
    // Games are below the folder of Steam, but they are not Steam.
    if same_name.is_some() || dir.contains("\\steamapps\\") {
        return same_name;
    }
    // Programs that leave their windows to a helper further down: `…\Steam.exe` to `…\bin\steamwebhelper.exe`,
    // `…\Name.Launcher.exe` to `…\v1.2\Name.Client.exe`.
    apps.iter().position(|a| {
        split(a.1).is_some_and(|(d, n)| {
            let own = n.trim_end_matches(".exe").trim_end_matches("launcher").trim_end_matches(['.', '-', '_', ' ']);
            own.len() > 2 && name.starts_with(own) && dir.len() > d.len() && dir.starts_with(&d)
        })
    })
}

/// Which task owns a media session? Each window supplies (task, app id, executable).
/// Some players publish only a file name. Two browser profiles can share that file.
pub fn media_owner<'a>(source: &str, windows: impl Iterator<Item = (&'a str, &'a str, &'a str)> + Clone) -> Option<&'a str> {
    if source.is_empty() {
        return None;
    }
    let same = |s: &str| source.eq_ignore_ascii_case(s);
    let mut exact = windows.clone().filter_map(|(task, app, _)| (same(app) || same(task)).then_some(task));
    if let Some(first) = exact.next() {
        return exact.all(|id| id == first).then_some(first);
    }
    let file = source.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe"));
    let mut by_exe = windows.filter_map(|(task, _, exe)| (same(exe) || file && exe.rsplit('\\').next().is_some_and(same)).then_some(task));
    let first = by_exe.next()?;
    by_exe.all(|id| id == first).then_some(first)
}

/// The number on a button of the Windows taskbar, from what it says about itself to a screen reader. How many windows an app
/// has is not that number, so what is counted has to follow.
pub fn unread(texts: &[&str]) -> Option<u32> {
    const WHAT: [&str; 6] = ["unread", "new", "notification", "message", "item", "badge"];
    texts
        .iter()
        .find_map(|t| {
            let t = t.to_lowercase();
            if let Ok(n) = t.trim().trim_end_matches('+').parse() {
                return Some(n);
            }
            let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
            let n = words.windows(2).find_map(|w| w[0].parse().ok().filter(|_| WHAT.iter().any(|x| w[1].starts_with(x))));
            n
        })
        .filter(|n| *n > 0)
}

/// Something pinned to the Windows taskbar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub id: String,
    /// What it starts, if that is all it does. With arguments it can be anything the program does, such as a web
    /// page in a window of its own or one profile of a browser.
    pub program: String,
    /// The file of the shortcut.
    pub file: String,
}

/// The pins, with those that cannot be started exchanged for the app they stand for. That is a helper pinned
/// from its window, or a name that only the shortcut on the taskbar uses. If the program is in no list of apps, it
/// goes by its path, and if there is more to it than the program, by the shortcut. A pin that nobody recognises
/// stays as it is.
pub fn mend(pins: &[String], shortcuts: &[Shortcut], apps: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in pins {
        let known = apps.iter().any(|a| a.0 == p);
        let shortcut = shortcuts.iter().find(|s| s.id == *p);
        let exe = if p.contains(":\\") { p } else { shortcut.map_or("", |s| &s.program) };
        let app = if known { None } else { match_app("", exe, apps) };
        let id = match app {
            Some(i) => apps[i].0,
            None if known || apps.is_empty() => p,
            None if exe.is_empty() => shortcut.map_or(p, |s| &s.file),
            None => exe,
        };
        let id = id.to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// The windows of an app that are open already, front to back, so that it need not be started once more. `windows` are
/// `(window, its own app id, program)`. A browser that is pinned with a profile calls itself something else on the bar, but
/// it is still that browser.
pub fn open_already(id: &str, windows: &[(isize, &str, &str)], apps: &[(&str, &str)]) -> Vec<isize> {
    let target = apps.iter().find(|a| a.0 == id).map_or(id, |a| a.1);
    let of = |w: &&(isize, &str, &str)| match match_app(w.1, w.2, apps) {
        Some(i) => apps[i].0 == id,
        // Not in the list of apps, so only its program can tell.
        None => !w.2.is_empty() && w.2.eq_ignore_ascii_case(target),
    };
    windows.iter().filter(of).map(|w| w.0).collect()
}
/// Is that page one of these already? What follows `#` and a slash at the end make no difference, and neither does the
/// address having moved on when only the start page of a site is wanted.
pub fn page_open(want: &str, open: &[String]) -> bool {
    let plain = |u: &str| {
        let u = u.split_once("://").map_or(u, |x| x.1).split('#').next().unwrap_or("").trim_end_matches('/').to_string();
        u.strip_prefix("www.").map(String::from).unwrap_or(u)
    };
    let want = plain(want);
    open.iter().map(|o| plain(o)).any(|o| o == want || !want.contains(['/', '?']) && o.split(['/', '?']).next() == Some(want.as_str()))
}
/// A window that names itself like a shortcut on the taskbar belongs to that one: it is how the profiles of a browser
/// stay apart. Apps in the list keep their own names.
pub fn own_shortcut<'a>(aumid: &str, shortcuts: &'a [Shortcut], apps: &[(&str, &str)]) -> Option<&'a str> {
    let s = shortcuts.iter().find(|s| !aumid.is_empty() && s.id.eq_ignore_ascii_case(aumid))?;
    (s.program.is_empty() && !s.file.is_empty() && !apps.iter().any(|a| a.0.eq_ignore_ascii_case(aumid))).then_some(&s.file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WorkItem;
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn ids(t: &[Task]) -> String {
        t.iter().map(|t| t.id.as_str()).collect()
    }
    #[test]
    fn nothing_is_opened_twice() {
        let apps = [("MSEdge", r"C:\Edge\msedge.exe"), ("Brave", r"C:\Brave\brave.exe"), ("com.squirrel.slack", r"C:\L\slack\slack.exe"), ("notion.id", ""), ("bot", r"C:\Bot\Bot.exe")];
        let windows = [
            (1, "MSEdge.UserData.Profile1", r"C:\Edge\msedge.exe"),
            (2, "", r"C:\L\slack\app-4.41\slack.exe"),
            (3, "notion.id", r"C:\N\Notion.exe"),
            (4, "", r"c:\edge\MSEDGE.EXE"),
            (5, "some.other", r"C:\Other\x.exe"),
        ];
        let open = |id: &str| open_already(id, &windows, &apps);
        assert_eq!((open("MSEdge"), open("com.squirrel.slack"), open("notion.id")), (vec![1, 4], vec![2], vec![3]));
        assert_eq!((open("Brave"), open("bot"), open("")), (vec![], vec![], vec![]));
        assert_eq!(open(r"C:\Other\x.exe"), [5], "one that goes by its path");
        assert!(open_already("bot", &[(6, "com.jay.bot", r"C:\Bot\Bot.exe")], &apps) == [6]);
        let pages = ["https://www.notion.so/team/Plan-1#x".to_string(), "https://mail.google.com/mail/u/0/".into()];
        let p = |u: &str| page_open(u, &pages);
        assert!(p("https://notion.so") && p("https://notion.so/team/Plan-1") && p("https://mail.google.com/") && p("https://mail.google.com/mail/u/0"));
        assert!(!p("https://notion.so/team/Other") && !p("https://google.com") && !p("https://drive.google.com"));
    }
    #[test]
    fn a_taskbar_button_says_how_much_is_unread() {
        assert_eq!(unread(&["Notes - 1 running window", "", "7"]), Some(7));
        assert_eq!(unread(&["Chat - 2 running windows, 12 unread messages"]), Some(12));
        assert_eq!(unread(&["Chat - 1 running window", "3 new notifications"]), Some(3));
        assert_eq!(unread(&["Editor 2024 - 3 running windows", "", ""]), None);
        assert_eq!((unread(&["0"]), unread(&["99+"]), unread(&[])), (None, Some(99), None));
    }
    #[test]
    fn what_belongs_together_stands_together() {
        let t = |id: &str, w: &[isize]| Task { id: id.into(), windows: w.to_vec(), pinned: true };
        let ids = |v: &[Task]| v.iter().map(|t| t.id.as_str()).collect::<String>();
        let v = together(vec![t("a", &[]), t("b", &[1]), t("c", &[]), t("d", &[2])], &[]);
        assert_eq!((ids(&v), lines(&v, 4, &[]), lines(&v, 2, &[]), lines(&v[2..], 9, &[])), ("acbd".into(), vec![2], vec![], vec![]));
        let s = |say: &str, all: &[&str]| Setup { items: all.iter().map(|a| WorkItem::new(a, a)).collect(), ..Setup::new(say) };
        let setups = [s("start work", &["n", "s", "e"]), s("start personal", &["r", "k", "s"]), s("start video", &["v"])];
        let v = together(vec![t("r", &[1]), t("x", &[2]), t("s", &[3]), t("p", &[]), t("n", &[4]), t("k", &[5]), t("e", &[])], &setups);
        // Two that are not open, two of work, two of personal, one of neither. Nothing of video, so no line for it.
        assert_eq!((ids(&v), lines(&v, 9, &setups)), ("pesnrkx".into(), vec![2, 4, 6]));
        let fit = |n| ids(&squeezed(v.clone(), n));
        assert_eq!((fit(9), fit(7), fit(6), fit(5), fit(3)), ("pesnrkx".into(), "pesnrkx".into(), "psnrkxe".into(), "snrkxpe".into(), "snrkxpe".into()));
        assert_eq!(lines(&squeezed(v.clone(), 6), 6, &setups), [1, 3, 5]);
        assert_eq!(lines(&[], 3, &setups), Vec::<usize>::new());
        assert_eq!([0, 2, 4, 6, 9].map(|i| setup_at(&v, i, &setups)), [None, Some(0), Some(1), None, None]);
    }
    #[test]
    fn a_group_changes_places_with_what_it_passes() {
        let all = [(1, 100.0), (0, 200.0), (2, 300.0)];
        assert_eq!([90.0, 150.0, 250.0, 310.0].map(|x| passed(&all, 0, x)), [Some(1), None, None, Some(2)]);
        assert_eq!((passed(&all, 1, 210.0), passed(&all, 1, 305.0), passed(&all, 2, 50.0), passed(&all, 7, 0.0)), (Some(0), Some(2), Some(1), None));
    }
    #[test]
    fn steam_shortcuts_can_have_different_titles() {
        let id = "steam://rungameid/10";
        assert!(same_steam_game(id, "Game", id, "Game "));
        assert!(same_steam_game(id, "Game Edition", id, "Game: Edition"));
    }
    #[test]
    fn steam_games_can_share_a_title() {
        assert!(!same_steam_game("steam://rungameid/10", "Game", "steam://rungameid/20", "Game"));
    }
    #[test]
    fn shortcuts_without_a_steam_id_still_match_by_name() {
        let id = "steam://rungameid/10";
        assert!(same_steam_game("Shortcut", "Game", id, "Game"));
        assert!(!same_steam_game("Shortcut", "Other", id, "Game"));
    }
    #[test]
    fn a_message_shows_the_window_in_use() {
        assert_eq!(to_show(&[], 7), None);
        assert_eq!(to_show(&[1, 2], 7), Some(1));
        // Already in front: that one stays, instead of the next one coming or it being put away.
        assert_eq!(to_show(&[1], 1), Some(1));
        assert_eq!(to_show(&[1, 2], 2), Some(2));
    }
    #[test]
    fn apps_that_were_opened() {
        let t = |id: &str, windows: &[isize]| Task { id: id.into(), windows: windows.to_vec(), pinned: false };
        let before = [t("a", &[]), t("b", &[1]), t("c", &[2])];
        let now = [t("a", &[3]), t("b", &[1, 4]), t("c", &[]), t("d", &[5]), t("e", &[])];
        assert_eq!(opened(&before, &now).map(|t| t.id.as_str()).collect::<String>(), "ad");
        assert_eq!(opened(&now, &now).count(), 0);
    }
    #[test]
    fn pins_first_then_open_ones() {
        let mut o = vec![];
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let t = arrange(&mut o, &s(&["a", "b"]), &w, &[]);
        assert_eq!(ids(&t), "abxy");
        assert_eq!((t[2].windows.as_slice(), t[2].pinned, t[0].windows.len()), (&[1, 4][..], false, 0));
        // Moved by the user: the arrangement holds, a closed app leaves, a new pin finds its place.
        o = s(&["x", "a", "b", "y"]);
        let t = arrange(&mut o, &s(&["a", "c", "b"]), &w[..2], &[]);
        assert_eq!(ids(&t), "xacb");
        assert_eq!(ids(&arrange(&mut o, &s(&["a"]), &w, &s(&["x"]))), "aby");
    }
    #[test]
    fn a_screen_with_only_its_own_windows() {
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let all = arrange(&mut vec![], &s(&["a", "b"]), &w, &[]);
        let there = only(&all, false, |h| h == 3 || h == 4);
        assert_eq!(ids(&there), "xy");
        assert_eq!(there[0].windows, [4], "not the one on the other screen");
        let main = only(&all, true, |h| h == 1);
        assert_eq!((ids(&main).as_str(), main[1].windows.len()), ("abx", 0), "pins stay, without a mark");
    }
    #[test]
    fn a_helper_belongs_to_its_app() {
        let apps = [("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Go", r"C:\P\go.exe")];
        assert_eq!(match_app("", r"C:\Steam\bin\cef\steamwebhelper.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\P\Vpn\v5.1\Vpn.Client.exe", &apps), Some(1));
        assert_eq!(match_app("", r"C:\Steam\steamapps\common\World\steamworld.exe", &apps), None, "a game is not Steam");
        assert_eq!(match_app("", r"C:\Steam\steamreport.exe", &apps), None, "next to the app, not below it");
        assert_eq!(match_app("", r"C:\P\Other\gopher.exe", &apps), None, "too short a name to go by");
    }
    #[test]
    fn pins_that_cannot_be_started_are_exchanged() {
        let apps = [("Edge", r"C:\Edge\msedge.exe"), ("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe")];
        let shortcuts = [("Vpn.Taskbar", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Only.Pinned", r"D:\only.exe"), ("Edge", r"C:\old.exe")];
        let shortcuts = shortcuts.map(|(id, exe)| Shortcut { id: id.into(), program: exe.into(), file: format!(r"C:\Pins\{id}.lnk") });
        let pins = s(&["Edge", r"C:\Steam\bin\cef\steamwebhelper.exe", "Vpn.Taskbar", "Gone", r"C:\other.exe", "Steam", "Only.Pinned"]);
        let good = mend(&pins, &shortcuts, &apps);
        assert_eq!(good, s(&["Edge", "Steam", "Vpn", "Gone", r"C:\other.exe", r"D:\only.exe"]));
        assert_eq!(mend(&good, &shortcuts, &apps), good);
        assert_eq!(mend(&pins, &shortcuts, &[]), pins, "before the apps are known");
    }
    #[test]
    fn profiles_of_a_browser_stay_apart() {
        let apps = [("Browser", r"C:\B\browser.exe")];
        let own = |n: u8| Shortcut { id: format!("Browser.UserData.Profile{n}"), program: String::new(), file: format!(r"C:\Pins\{n}\Browser.lnk") };
        let shortcuts = [own(1), own(2), Shortcut { id: "Browser".into(), program: String::new(), file: r"C:\Pins\Browser.lnk".into() }];
        let pins = s(&["Browser.UserData.Profile1", "Browser", "Browser.UserData.Profile2"]);
        assert_eq!(mend(&pins, &shortcuts, &apps), s(&[r"C:\Pins\1\Browser.lnk", "Browser", r"C:\Pins\2\Browser.lnk"]));
        assert_eq!(own_shortcut("Browser.UserData.Profile2", &shortcuts, &apps), Some(r"C:\Pins\2\Browser.lnk"));
        assert_eq!(own_shortcut("Browser", &shortcuts, &apps), None, "an app of its own");
        assert_eq!(own_shortcut("", &shortcuts, &apps), None);
        assert_eq!(own_shortcut("Browser.UserData.Profile3", &shortcuts, &apps), None);
    }
    #[test]
    fn pins_that_come_late_still_lead() {
        let w = [(1, "c".to_string()), (2, "x".into()), (3, "a".into())];
        let mut o = vec![];
        arrange(&mut o, &[], &w, &[]);
        let pins = s(&["a", "b", "c"]);
        pins_first(&mut o, &pins);
        assert_eq!(ids(&arrange(&mut o, &pins, &w, &[])), "abcx");
    }
    #[test]
    fn media_owner_needs_one_task_even_with_several_windows() {
        let work = ("work.lnk", "Browser.Work", r"C:\Apps\Browser.exe");
        let home = ("home.lnk", "Browser.Home", work.2);
        let windows = [work, home, work];
        assert_eq!(media_owner("browser.WORK", windows.into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("browser.exe", windows.into_iter()), None);
        assert_eq!(media_owner(work.2, windows.into_iter()), None);
        assert_eq!(media_owner("BROWSER.exe", [work, work].into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("", [("task", "", "")].into_iter()), None);
    }

    #[test]
    fn whose_window() {
        let apps = [
            ("Brave", r"C:\Brave\brave.exe"),
            ("Discord.Discord", r"C:\L\Discord\Update.exe"),
            ("Edge", r"C:\Edge\msedge.exe"),
            ("Kit", r"C:\Windows\explorer.exe"),
            ("Microsoft.Windows.Explorer", ""),
        ];
        assert_eq!(match_app("", r"C:\Windows\Explorer.EXE", &apps), Some(4));
        assert_eq!(match_app("brave", r"C:\other.exe", &apps), Some(0));
        assert_eq!(match_app("", r"c:\edge\MSEDGE.exe", &apps), Some(2));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Discord.exe", &apps), Some(1));
        let apps = [("Discord.Discord", r"C:\L\Discord\Discord.exe")];
        assert_eq!(match_app("", r"C:\L\discord\app-1.0\Discord.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Tool.exe", &apps), None);
        assert_eq!(match_app("Unknown", r"C:\L\tool.exe", &apps), None);
        assert_eq!(match_app("", "", &[("a", "")]), None);
    }
}
