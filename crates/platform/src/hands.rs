//! Does what the assistant is allowed to do. `ready` checks a deed against what is really there, so that the question the
//! user gets is about that; `act` does it. Nothing here asks.
use crate::eyes::Eyes;
use crate::pointer::Pointer;
use crate::util::{self, hwnd};
use crate::{apps, files, keys, wins};
use drift_core::deeds::{host, last, pick, runs, Deed, Places};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::*;

/// Enough to see what is there, and not a book.
const LINES: usize = 200;

/// A deed with real paths and a real window in it.
pub struct Ready {
    pub deed: Deed,
    window: isize,
    /// Which app it is to Windows.
    app: String,
}
pub struct Hands {
    places: Places,
    apps: Vec<apps::App>,
    eyes: Eyes,
    pointer: Pointer,
}
type Done = Result<String, String>;

/// Names of the user's folders, as people say them.
pub fn folders() -> Vec<(&'static str, String)> {
    [
        ("Desktop", &FOLDERID_Desktop),
        ("Documents", &FOLDERID_Documents),
        ("Downloads", &FOLDERID_Downloads),
        ("Pictures", &FOLDERID_Pictures),
        ("Music", &FOLDERID_Music),
        ("Videos", &FOLDERID_Videos),
        ("Home", &FOLDERID_Profile),
    ]
    .into_iter()
    .filter_map(|(n, id)| Some((n, apps::known_dir(id)?.to_string_lossy().into_owned())))
    .collect()
}

/// The real path of something that exists, without links and `..`.
fn real(p: &str) -> Result<PathBuf, String> {
    let p = p.replace('/', "\\");
    let b = p.as_bytes();
    // Asking about anything else could already reach out over the network.
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || &b[1..3] != b":\\" {
        return Err(format!("{p} is not a full path"));
    }
    let real = std::fs::canonicalize(&p).map_err(|_| format!("{p} does not exist"))?;
    let s = real.to_str().ok_or("That name cannot be read")?;
    Ok(PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(s)))
}
fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl Default for Hands {
    fn default() -> Self {
        let real = |p: String| real(&p).map(|p| text(&p)).unwrap_or(p);
        let mut fixed: Vec<String> = folders().into_iter().map(|f| real(f.1)).collect();
        let home = fixed.pop().unwrap_or_default();
        Hands { places: Places { home, system: std::env::var("SystemDrive").unwrap_or("C:".into()), fixed }, apps: vec![], eyes: Eyes::default(), pointer: Pointer::default() }
    }
}

impl Hands {
    fn seen(&self, p: &str) -> Result<String, String> {
        let r = text(&real(p)?);
        self.places.open_to(&r).map(|_| r)
    }
    /// Something that will be gone from where it is. A link counts itself, not what it leads to.
    fn given(&self, p: &str) -> Result<String, String> {
        let p = p.replace('/', "\\");
        self.places.give(&text(&real(&p)?))?;
        let at = Path::new(p.trim_end_matches('\\'));
        let (Some(dir), Some(name)) = (at.parent().and_then(Path::to_str), at.file_name()) else { return Err(format!("{p} has to stay where it is")) };
        let own = text(&real(dir)?.join(name));
        self.places.give(&own).map(|_| own)
    }
    fn all_given(&self, v: &[String]) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = vec![];
        for p in v {
            let p = self.given(p)?;
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
                out.push(p);
            }
        }
        Ok(out)
    }

    pub fn ready(&mut self, d: Deed) -> Result<Ready, String> {
        let (mut window, mut app) = (0, String::new());
        let mut find = |t: &str, only: bool| {
            let w = one_window(t, only)?;
            window = w.hwnd;
            Ok::<_, String>(w.title)
        };
        let deed = match d {
            Deed::OpenApp(n, new) => {
                if self.apps.is_empty() {
                    self.apps = apps::installed();
                }
                let names: Vec<&str> = self.apps.iter().map(|a| a.name.as_str()).collect();
                let i = pick(&names, &n).ok_or_else(|| format!("There is no app called {n}. Installed are: {}", names.iter().take(LINES).cloned().collect::<Vec<_>>().join(", ")))?;
                app = self.apps[i].id.clone();
                let list = wins::Lister::default().list();
                let windows: Vec<(isize, &str, &str)> = list.iter().map(|w| (w.hwnd, w.aumid.as_str(), w.exe.as_str())).collect();
                let known: Vec<(&str, &str)> = self.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
                if !new {
                    window = drift_core::tasks::open_already(&app, &windows, &known).first().copied().unwrap_or(0);
                }
                Deed::OpenApp(names[i].into(), new)
            }
            Deed::Show(t) => Deed::Show(find(&t, false)?),
            Deed::Close(t) => Deed::Close(find(&t, true)?),
            Deed::Type(t, what) => Deed::Type(find(&t, true)?, what),
            Deed::Read(t) => Deed::Read(find(&t, false)?),
            Deed::Scroll(t, down) => Deed::Scroll(find(&t, false)?, down),
            Deed::Arrange(t, s) => Deed::Arrange(find(&t, false)?, s),
            Deed::Keys(t, c, n) => {
                let only = c.care() != drift_core::deeds::Care::Go;
                Deed::Keys(find(&t, only)?, c, n)
            }
            Deed::Slide(n, v, _) => {
                let thing = self.eyes.thing(n)?;
                if thing.kind != drift_core::deeds::Kind::Slider {
                    return Err(format!("{n} is not a slider"));
                }
                window = self.eyes.window;
                Deed::Slide(n, v, thing)
            }
            Deed::Press(n, _) => {
                let thing = self.eyes.thing(n)?;
                window = self.eyes.window;
                Deed::Press(n, thing)
            }
            Deed::Fill(n, text, enter, _) => {
                let thing = self.eyes.thing(n)?;
                if thing.kind != drift_core::deeds::Kind::Field {
                    return Err(format!("{n} is not a field"));
                }
                window = self.eyes.window;
                Deed::Fill(n, text, enter, thing)
            }
            Deed::List(p) => {
                let p = self.seen(&p)?;
                if !Path::new(&p).is_dir() {
                    return Err(format!("{p} is not a folder"));
                }
                Deed::List(p)
            }
            Deed::OpenFile(p) => {
                let p = self.seen(&p)?;
                if !Path::new(&p).is_dir() && runs(&p) {
                    return Err(format!("{} could be a program, and those are not opened this way", last(&p)));
                }
                Deed::OpenFile(p)
            }
            Deed::Rename(p, n) => {
                let p = self.given(&p)?;
                let to = Path::new(&p).with_file_name(&n);
                if std::fs::symlink_metadata(&to).is_ok() {
                    return Err(format!("There is already something called {n}"));
                }
                Deed::Rename(p, n)
            }
            Deed::Move(v, to) => {
                let to = self.seen(&to)?;
                if !Path::new(&to).is_dir() {
                    return Err(format!("{to} is not a folder"));
                }
                Deed::Move(self.all_given(&v)?, to)
            }
            Deed::Delete(v) => Deed::Delete(self.all_given(&v)?),
            Deed::OpenSite(..)
            | Deed::Windows
            | Deed::Find(_)
            | Deed::Media(_)
            | Deed::Missed(_)
            | Deed::Away(_)
            | Deed::Note(_)
            | Deed::Notes(_)
            | Deed::OpenNotes
            | Deed::Copied
            | Deed::Copy(_)
            | Deed::Timer(..)
            | Deed::StopTimer
            | Deed::Remind(..)
            | Deed::StartSetup(_)
            | Deed::SaveSetup(..)
            | Deed::FillSetup(..)
            | Deed::Volume(..)
            | Deed::Brightness(_)
            | Deed::Bluetooth(_)
            | Deed::Settings(..) => d,
        };
        Ok(Ready { deed, window, app })
    }

    /// Something was started. Wait for its window, and tell what is in it.
    fn arrived(&mut self, before: &[wins::Win], what: &str) -> Done {
        let until = Instant::now() + Duration::from_secs(8);
        let window = loop {
            std::thread::sleep(Duration::from_millis(250));
            let now = wins::Lister::default().list();
            // It is new, or it shows something else now.
            let other = |w: &&wins::Win| before.iter().find(|b| b.hwnd == w.hwnd).is_none_or(|b| b.title != w.title);
            let front = wins::root_owner(wins::foreground());
            let found = now.iter().find(|w| other(w) && wins::root_owner(w.hwnd) == front).or_else(|| now.iter().find(other));
            if let Some(w) = found {
                break w.hwnd;
            }
            if Instant::now() > until {
                // The same page again in the same window, for instance.
                match now.iter().find(|w| wins::root_owner(w.hwnd) == front) {
                    Some(w) => break w.hwnd,
                    None => return Ok(format!("{what} was started, but no new window has come up yet")),
                }
            }
        };
        self.now(window)
    }
    fn now(&mut self, window: isize) -> Done {
        Ok(self.eyes.read(window).unwrap_or_else(|e| format!("It was done, but what is in the window cannot be read: {e}")))
    }

    /// The page a browser shows, for a setup.
    pub fn address(&mut self, window: isize) -> Option<String> {
        self.eyes.address(window).and_then(|a| drift_core::deeds::site(&a).ok())
    }
    /// Show where something is about to happen.
    fn point(&self, n: usize) {
        if let Some((x, y)) = self.eyes.place(n) {
            self.pointer.go(x, y);
            self.pointer.press();
        }
    }
    fn point_at(&self, window: isize) {
        if let Some((x, y)) = wins::middle(window) {
            self.pointer.go(x, y);
        }
    }

    pub fn act(&mut self, r: &Ready) -> Done {
        let ok = |did: bool, t: &str| if did { Ok(t.to_string()) } else { Err("Windows did not do it".to_string()) };
        match &r.deed {
            Deed::OpenApp(..) if r.window != 0 => {
                front(r.window)?;
                self.now(r.window)
            }
            Deed::OpenApp(n, _) => {
                let before = wins::Lister::default().list();
                ok(apps::launch(&r.app, false), "")?;
                self.arrived(&before, n)
            }
            Deed::OpenSite(u, new) => {
                // Whoever is on a site already wants to stay in that tab, unless they said something else.
                let same = |a: &str| host(&a.to_lowercase()) == host(&u.to_lowercase());
                let here = [self.eyes.window, wins::foreground()].into_iter().filter(|w| *w != 0 && wins::exists(*w));
                if let Some(w) = here.filter(|_| !new).find(|w| self.eyes.address(*w).is_some_and(|a| same(&a))) {
                    return Err(format!(
                        "Nothing was opened: this site is open already in “{}”. Go on in that tab: read the window, then press what is wanted, scroll to find it, or use the search field of the page.",
                        wins::title(w)
                    ));
                }
                let before = wins::Lister::default().list();
                ok(util::open(u), "")?;
                self.arrived(&before, "The browser")
            }
            Deed::Read(_) => self.eyes.read(r.window),
            Deed::Press(n, t) => {
                self.point(*n);
                self.eyes.press(*n, t)?;
                std::thread::sleep(Duration::from_millis(400));
                self.now(r.window)
            }
            Deed::Fill(n, text, enter, t) => {
                front(r.window)?;
                self.point(*n);
                self.eyes.focus(*n, t)?;
                keys::select_all();
                std::thread::sleep(Duration::from_millis(60));
                type_in(r.window, text)?;
                if *enter {
                    if !in_front(r.window) {
                        return Err("Another window came to the front, so Enter was not pressed".into());
                    }
                    keys::enter();
                }
                std::thread::sleep(Duration::from_millis(400));
                self.now(r.window)
            }
            Deed::Scroll(_, down) => {
                front(r.window)?;
                self.point_at(r.window);
                keys::page(*down);
                std::thread::sleep(Duration::from_millis(400));
                self.now(r.window)
            }
            Deed::Windows => {
                let v: Vec<String> = wins::Lister::default().list().into_iter().map(|w| format!("{} ({})", w.title, util::file_stem(&w.exe))).collect();
                Ok(if v.is_empty() { "No windows are open".into() } else { v.join("\n") })
            }
            Deed::Show(_) => {
                wins::activate(r.window);
                Ok("It is in front".into())
            }
            Deed::Close(_) => {
                wins::close(r.window);
                let until = Instant::now() + Duration::from_millis(1500);
                while wins::exists(r.window) && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Ok(if wins::exists(r.window) { "It was asked to close but is still open. It may be asking the user whether to save." } else { "It is closed" }.into())
            }
            Deed::Find(w) => {
                let mut v = files::search(w, 30).unwrap_or_default();
                v.extend(files::elsewhere(w, 20));
                let v: Vec<String> = v.into_iter().filter(|h| self.places.open_to(&h.path).is_ok()).map(|h| h.path).collect();
                Ok(if v.is_empty() { "Nothing was found. Only what Windows has indexed can be found by name; list_folder sees everything in a folder.".into() } else { v.join("\n") })
            }
            Deed::List(p) => list(p),
            Deed::OpenFile(p) => ok(util::open(p), "It is opening"),
            Deed::Type(_, t) => {
                front(r.window)?;
                self.point_at(r.window);
                type_in(r.window, t).map(|_| "Typed. Enter was not pressed.".into())
            }
            // These belong to the bar.
            Deed::Volume(of, l) => crate::audio::adjust(of.as_deref(), *l),
            Deed::Settings(_, at) => {
                let before = wins::Lister::default().list();
                ok(util::open(at), "")?;
                self.arrived(&before, "The settings")
            }
            Deed::Keys(_, c, n) => {
                front(r.window)?;
                for _ in 0..*n {
                    if !in_front(r.window) {
                        return Err("Another window came to the front, so it was not pressed any more".into());
                    }
                    ok(keys::chord(c), "")?;
                    std::thread::sleep(Duration::from_millis(60));
                }
                std::thread::sleep(Duration::from_millis(300));
                self.now(r.window)
            }
            Deed::Slide(n, v, t) => {
                self.point(*n);
                self.eyes.slide(*n, t, *v)
            }
            Deed::Arrange(_, s) => {
                use drift_core::deeds::Size;
                match s {
                    Size::Minimize => wins::minimize(r.window),
                    Size::Maximize => wins::resize(r.window, true),
                    Size::Restore => wins::activate(r.window),
                }
                Ok("Done".into())
            }
            Deed::Media(_)
            | Deed::Missed(_)
            | Deed::Away(_)
            | Deed::Note(_)
            | Deed::Notes(_)
            | Deed::OpenNotes
            | Deed::Copied
            | Deed::Copy(_)
            | Deed::Timer(..)
            | Deed::StopTimer
            | Deed::Remind(..)
            | Deed::StartSetup(_)
            | Deed::SaveSetup(..)
            | Deed::FillSetup(..)
            | Deed::Brightness(_)
            | Deed::Bluetooth(_) => Err("Not here".into()),
            Deed::Rename(p, n) => {
                let to = Path::new(p).with_file_name(n);
                if std::fs::symlink_metadata(&to).is_ok() {
                    return Err(format!("There is already something called {n}"));
                }
                std::fs::rename(p, to).map(|_| "Renamed".into()).map_err(|e| e.to_string())
            }
            Deed::Move(v, to) => {
                shell(FO_MOVE, v, Some(to))?;
                gone(v, "Moved")
            }
            Deed::Delete(v) => {
                shell(FO_DELETE, v, None)?;
                gone(v, "In the Recycle Bin")
            }
        }
    }
}

fn one_window(want: &str, only: bool) -> Result<wins::Win, String> {
    let all = wins::Lister::default().list();
    let w = want.to_lowercase();
    let by = |f: &dyn Fn(&wins::Win) -> bool| all.iter().filter(|x| f(x)).cloned().collect::<Vec<_>>();
    let mut v = by(&|x| x.title.to_lowercase() == w);
    if v.is_empty() {
        v = by(&|x| x.title.to_lowercase().contains(&w) || util::file_stem(&x.exe).to_lowercase() == w);
    }
    let titles = |v: &[wins::Win]| v.iter().map(|w| w.title.clone()).collect::<Vec<_>>().join("\n");
    match v.len() {
        0 => Err(format!("No open window is called {want}. Open are:\n{}", titles(&all))),
        // The wrong one must not be closed or written into.
        n if n > 1 && only && v.iter().any(|x| x.title != v[0].title) => Err(format!("Which of these? Give the whole title:\n{}", titles(&v))),
        _ => Ok(v.remove(0)),
    }
}
fn list(p: &str) -> Done {
    let mut v = vec![];
    let mut more = 0;
    for e in std::fs::read_dir(p).map_err(|e| e.to_string())?.flatten() {
        if v.len() == LINES {
            more += 1;
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| util::to_local(d.as_secs() as i64));
        let size = if m.is_dir() { "folder".into() } else { format!("{} KB", m.len().div_ceil(1024)) };
        v.push(format!("{} | {size} | {}", e.file_name().to_string_lossy(), drift_core::date::Date::of(at).key()));
    }
    if more > 0 {
        v.push(format!("and {more} more that are not listed"));
    }
    Ok(if v.is_empty() { "The folder is empty".into() } else { v.join("\n") })
}
fn in_front(window: isize) -> bool {
    wins::root_owner(wins::foreground()) == wins::root_owner(window)
}
fn front(window: isize) -> Result<(), String> {
    wins::activate(window);
    let until = Instant::now() + Duration::from_secs(2);
    while !in_front(window) || keys::busy() {
        if Instant::now() > until {
            return Err("That window did not come to the front, so nothing was typed".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    std::thread::sleep(Duration::from_millis(150));
    Ok(())
}
/// Only into the window that was allowed, and no further once another one is in front.
fn type_in(window: isize, t: &str) -> Result<(), String> {
    for c in t.chars() {
        if !in_front(window) {
            return Err("Another window came to the front, so typing stopped halfway".into());
        }
        keys::write(c);
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(())
}
fn gone(v: &[String], t: &str) -> Done {
    let left: Vec<&str> = v.iter().filter(|p| std::fs::symlink_metadata(p).is_ok()).map(|p| last(p)).collect();
    if left.is_empty() {
        Ok(t.into())
    } else {
        Err(format!("Still where they were: {}", left.join(", ")))
    }
}
/// Through the shell, as when it is done by hand: with the Recycle Bin, and with undo in Explorer.
fn shell(what: u32, from: &[String], to: Option<&str>) -> Result<(), String> {
    let list = |v: &[&str]| v.iter().flat_map(|p| p.encode_utf16().chain([0])).chain([0]).collect::<Vec<u16>>();
    let from = list(&from.iter().map(String::as_str).collect::<Vec<_>>());
    let to = to.map(|t| list(&[t]));
    // What does not fit into the Recycle Bin would be gone for good; then Windows asks.
    let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | if what == FO_DELETE { FOF_WANTNUKEWARNING } else { FOF_RENAMEONCOLLISION };
    let mut op =
        SHFILEOPSTRUCTW { hwnd: hwnd(0), wFunc: what, pFrom: PCWSTR(from.as_ptr()), pTo: to.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr())), fFlags: flags.0 as u16, ..Default::default() };
    let r = unsafe { SHFileOperationW(&mut op) };
    match r {
        0 if op.fAnyOperationsAborted.as_bool() => Err("It was cancelled".into()),
        0 => Ok(()),
        n => Err(format!("Windows could not do it (error {n})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_go_where_they_should() {
        let home = std::env::temp_dir().join(format!("drift-hands-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let home = real(&text(&home)).unwrap();
        let at = |p: &str| text(&home.join(p));
        // The folder for temporary files is inside AppData, which is closed.
        let mut h = Hands { places: Places { home: text(&home), system: "C:".into(), fixed: vec![at("Downloads")] }, apps: vec![], eyes: Eyes::default(), pointer: Pointer::default() };
        for f in ["a.txt", "b.txt", "run.exe"] {
            std::fs::write(home.join("Downloads").join(f), "x").unwrap();
        }
        let mut go = |d: Deed| h.ready(d).and_then(|r| h.act(&r));
        assert!(go(Deed::List(at("Downloads"))).unwrap().contains("a.txt | 1 KB"));
        assert!(go(Deed::Rename(at(r"Downloads\a.txt"), "b.txt".into())).is_err());
        go(Deed::Rename(at(r"Downloads\a.txt"), "c.txt".into())).unwrap();
        go(Deed::Move(vec![at(r"Downloads\c.txt")], at("Documents"))).unwrap();
        assert!(Path::new(&at(r"Documents\c.txt")).is_file());
        for bad in [
            Deed::OpenFile(at(r"Downloads\run.exe")),
            Deed::Delete(vec![at("Downloads")]),
            Deed::Delete(vec![at(r"Downloads\..\..")]),
            Deed::List(r"C:\Windows".into()),
            Deed::List(r"\\localhost\c$".into()),
        ] {
            assert!(h.ready(bad.clone()).is_err(), "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(home);
    }
}
