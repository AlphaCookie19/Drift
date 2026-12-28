//! The brain of the assistant: Claude Code, running as a program of its own on the user's subscription. When it falls
//! over, the bar does not.
use crate::jobs::{Link, Msg};
use drift_core::brain::{self, Trouble};
use drift_core::config::{find_setup, Setup, WorkItem};
use drift_core::deeds::{host, Care, Deed, Level, Media};
use drift_core::i18n::tr;
use drift_core::talk::News;
use drift_platform::hands::{folders, Hands};
use drift_platform::util::{self, data_dir, thread};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

pub enum Event {
    News(News),
    Model(String),
    /// Seconds, and whether it is for focus; nothing ends the one that runs.
    Timer(Option<(i64, bool)>),
    Remind(String, i64),
    Brightness(Level, Sender<Result<String, String>>),
    Bluetooth(bool),
    Media(Media, Sender<Result<String, String>>),
    Missed(Option<f64>, Sender<String>),
    Away(bool),
    /// What is on the desk?
    Look(Sender<Desk>),
    SaveSetup(String, Vec<WorkItem>),
    /// It cannot go on. What to tell the user.
    Failed(String),
}

/// What the bar knows and the assistant does not.
pub struct Desk {
    /// Open apps: id, name and windows.
    pub open: Vec<(String, String, Vec<isize>)>,
    pub setups: Vec<Setup>,
}

struct Life {
    alive: AtomicBool,
    child: Mutex<Option<Child>>,
}
/// `None` ends it.
type Lines = Sender<Option<String>>;

pub struct Brain {
    /// Events carry it, so that what an earlier one still had to say is not taken for news.
    pub id: u32,
    lines: Lines,
    answers: Sender<bool>,
    life: Arc<Life>,
}

impl Brain {
    pub fn new(link: &Link, user: String) -> Brain {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.fetch_add(1, SeqCst);
        let (lines, rx) = channel();
        let (answers, heard) = channel();
        let life = Arc::new(Life { alive: AtomicBool::new(true), child: Mutex::new(None) });
        let voice = Voice { id, link: link.clone(), life: life.clone() };
        let back = lines.clone();
        thread("brain", move || run(voice, user, rx, back, heard));
        Brain { id, lines, answers, life }
    }
    pub fn ask(&self, text: &str, setups: &[Setup]) {
        let setups: Vec<&str> = setups.iter().map(|s| s.say.as_str()).collect();
        let _ = self.lines.send(Some(brain::request(text, &now(), &setups)));
    }
    pub fn answer(&self, yes: bool) {
        let _ = self.answers.send(yes);
    }
}
impl Drop for Brain {
    fn drop(&mut self) {
        self.life.alive.store(false, SeqCst);
        let _ = self.lines.send(None);
        if let Some(c) = self.life.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
}

/// `Monday, 2026-12-28 14:40`
fn now() -> String {
    let t = util::local_now();
    let (day, m) = (drift_core::date::Date::of(t), drift_core::date::minutes(t));
    let name = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][day.weekday()];
    format!("{name}, {} {:02}:{:02}", day.key(), m / 60, m % 60)
}

#[derive(Clone)]
struct Voice {
    id: u32,
    link: Link,
    life: Arc<Life>,
}
impl Voice {
    fn alive(&self) -> bool {
        self.life.alive.load(SeqCst)
    }
    fn say(&self, e: Event) {
        if self.alive() {
            self.link.send(Msg::Brain(self.id, e));
        }
    }
    fn fail(&self, why: &str) {
        self.say(Event::Failed(match brain::trouble(why) {
            Trouble::SignIn => tr("Claude Code is not signed in. Open a terminal, type claude, and sign in there.").into(),
            Trouble::Limit => tr("Claude has reached its limit for now. The bars next to it show when it starts again.").into(),
            Trouble::Old => tr("This Claude Code is too old. Open a terminal and type: claude update").into(),
            Trouble::Other if why.trim().is_empty() => tr("Claude stopped without saying why. Try again.").into(),
            Trouble::Other => why.trim().chars().take(300).collect(),
        }));
    }
}

/// How to start Claude Code. The program itself wherever there is one: a `.cmd` in between could not be stopped.
fn program() -> Option<Command> {
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = var("USERPROFILE").into_iter().flat_map(|h| [h.join(".local/bin"), h.join(".claude/local")]).collect();
    let npm = var("APPDATA").map(|a| a.join("npm"));
    dirs.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths).filter(|p| p.is_absolute()));
    dirs.extend(npm);
    let file = |p: PathBuf| p.is_file().then_some(p);
    if let Some(p) = dirs.iter().find_map(|d| file(d.join("claude.exe"))) {
        return Some(Command::new(p));
    }
    // Installed with npm.
    dirs.iter().filter(|d| d.join("claude.cmd").is_file()).find_map(|d| {
        let package = d.join("node_modules/@anthropic-ai/claude-code");
        if let Some(p) = file(package.join("bin/claude.exe")) {
            return Some(Command::new(p));
        }
        let script = file(package.join("cli.js"))?;
        let node = file(d.join("node.exe")).or_else(|| dirs.iter().find_map(|d| file(d.join("node.exe"))))?;
        let mut c = Command::new(node);
        c.arg(script);
        Some(c)
    })
}

fn start(user: &str) -> Result<Child, String> {
    let mut c = program().ok_or_else(|| tr("Claude Code was not found on this computer").to_string())?;
    // An empty folder, so that nothing in it is taken for part of the conversation.
    let dir = data_dir().join("assistant");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let servers = data_dir().join("assistant.json");
    std::fs::write(&servers, brain::servers()).map_err(|e| e.to_string())?;
    let user = if user.trim().is_empty() { "the user" } else { user.trim() };
    c.args(brain::arguments(&brain::instructions(user, &folders()), &servers.to_string_lossy()));
    // With a key in the environment it would be paid by use, not by the subscription.
    for k in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"] {
        c.env_remove(k);
    }
    c.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
    c.spawn().map_err(|e| e.to_string())
}

fn run(voice: Voice, user: String, lines: Receiver<Option<String>>, back: Lines, heard: Receiver<bool>) {
    let mut child = match start(&user) {
        Ok(c) => c,
        Err(e) => return voice.say(Event::Failed(e)),
    };
    let (Some(mut to), Some(from), Some(err)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else { return };
    {
        let mut place = voice.life.child.lock().unwrap();
        if !voice.alive() {
            let _ = child.kill();
        }
        *place = Some(child);
    }
    let complaint = Arc::new(Mutex::new(String::new()));
    let c = complaint.clone();
    thread("brain-errors", move || {
        for l in BufReader::new(err).split(b'\n').map_while(Result::ok) {
            let mut c = c.lock().unwrap();
            if c.len() < 2000 {
                *c += &String::from_utf8_lossy(&l);
                c.push('\n');
            }
        }
    });
    let v = voice.clone();
    thread("brain-hands", move || {
        let mut fingers = Fingers { voice: v.clone(), hands: Hands::default(), heard };
        brain::listen(BufReader::new(from), |l| drop(back.send(Some(l))), &mut fingers);
        // It should not have left on its own.
        let why = complaint.lock().unwrap().clone();
        v.fail(&why);
        let _ = back.send(None);
    });
    if writeln!(to, "{}", brain::hello()).is_ok() {
        for l in lines {
            let Some(l) = l else { break };
            if writeln!(to, "{l}").and_then(|_| to.flush()).is_err() {
                break;
            }
        }
    }
    drop(to);
    if let Some(mut c) = voice.life.child.lock().unwrap().take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

struct Fingers {
    voice: Voice,
    hands: Hands,
    heard: Receiver<bool>,
}
impl Fingers {
    fn desk(&self) -> Result<Desk, String> {
        let (tx, rx) = channel();
        self.voice.say(Event::Look(tx));
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "Drift did not answer".into())
    }
    /// Everything that is open: web pages by their address, the rest as apps.
    fn open_now(&mut self) -> Result<Vec<WorkItem>, String> {
        let mut out: Vec<WorkItem> = vec![];
        for (id, name, windows) in self.desk()?.open {
            let pages: Vec<String> = windows.iter().filter_map(|w| self.hands.address(*w)).collect();
            let app = pages.is_empty().then_some(WorkItem { name, open: id });
            for i in pages.into_iter().map(|p| WorkItem { name: host(&p).into(), open: p }).chain(app) {
                if !out.iter().any(|o| o.open == i.open) {
                    out.push(i);
                }
            }
        }
        if out.is_empty() {
            Err("Nothing is open that could be saved".into())
        } else {
            Ok(out)
        }
    }
    fn start_setup(&self, name: &str) -> Result<String, String> {
        let desk = self.desk()?;
        let Some(setup) = find_setup(&desk.setups, name).map(|i| &desk.setups[i]) else {
            return Err("There is no such setup. The user can open everything they need and say: save this as that setup. Or add it under Settings, Setups.".into());
        };
        if setup.items.is_empty() {
            return Err(format!("There is nothing in “{}” yet. The user can open everything they need and ask to save it as that. Or add it under Settings, Setups.", setup.say));
        }
        let mut did = vec![];
        for i in &setup.items {
            if !self.voice.alive() {
                break;
            }
            let there = desk.open.iter().any(|o| o.0 == i.open);
            let ok = there || if i.site() { util::open(&i.open) } else { drift_platform::apps::launch(&i.open, false) };
            did.push(format!(
                "{}: {}",
                i.name,
                if there {
                    "was open already"
                } else if ok {
                    "opened"
                } else {
                    "did not open"
                }
            ));
            // One after the other, so that they do not fight for the front.
            if !there {
                std::thread::sleep(Duration::from_millis(700));
            }
        }
        Ok(did.join("\n"))
    }
}
impl brain::Hands for Fingers {
    fn act(&mut self, deed: Deed) -> Result<String, String> {
        const STOPPED: &str = "The user pressed Stop.";
        let deed = if let Deed::SaveSetup(name, _) = deed { Deed::SaveSetup(name, self.open_now()?) } else { deed };
        // First see what it is really about, then ask about exactly that, then do exactly that.
        let ready = self.hands.ready(deed)?;
        let word = match ready.deed.care() {
            Care::Go => None,
            Care::Yes => Some(None),
            Care::Word(w) => Some(Some(w)),
        };
        if let Some(word) = word {
            // An answer to something else must not count for this.
            while self.heard.try_recv().is_ok() {}
            self.voice.say(Event::News(News::Ask(ready.deed.question(), word)));
            match self.heard.recv() {
                Ok(true) => {}
                Ok(false) => return Err("The user said no, or did not answer. Leave it alone.".into()),
                Err(_) => return Err(STOPPED.into()),
            }
        }
        if !self.voice.alive() {
            return Err(STOPPED.into());
        }
        self.voice.say(Event::News(News::Step(ready.deed.step())));
        let timer = match ready.deed.clone() {
            Deed::Timer(s, focus) => Some((s, focus)),
            Deed::StopTimer => None,
            Deed::Remind(what, at) => {
                if at <= util::local_now() {
                    return Err("That time is over already".into());
                }
                self.voice.say(Event::Remind(what, at));
                return Ok("Done".into());
            }
            Deed::Brightness(l) => {
                let (tx, rx) = channel();
                self.voice.say(Event::Brightness(l, tx));
                return rx.recv_timeout(Duration::from_secs(5)).unwrap_or(Err("Drift did not answer".into()));
            }
            Deed::Media(m) => {
                let (tx, rx) = channel();
                self.voice.say(Event::Media(m, tx));
                return rx.recv_timeout(Duration::from_secs(5)).unwrap_or(Err("Drift did not answer".into()));
            }
            Deed::Missed(hours) => {
                let (tx, rx) = channel();
                self.voice.say(Event::Missed(hours, tx));
                return rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "Drift did not answer".into());
            }
            Deed::Away(away) => {
                self.voice.say(Event::Away(away));
                return Ok("Done".into());
            }
            Deed::Bluetooth(on) => {
                self.voice.say(Event::Bluetooth(on));
                return Ok("Done".into());
            }
            Deed::StartSetup(name) => return self.start_setup(&name),
            Deed::SaveSetup(name, v) => {
                self.voice.say(Event::SaveSetup(name, v));
                return Ok("Saved".into());
            }
            _ => return self.hands.act(&ready),
        };
        self.voice.say(Event::Timer(timer));
        Ok("Done".into())
    }
    fn model(&mut self, name: String) {
        self.voice.say(Event::Model(brain::model_name(&name)));
    }
    fn answer(&mut self, text: Result<String, String>) {
        match text {
            Ok(t) => self.voice.say(Event::News(News::Answer(if t.is_empty() { tr("Done").into() } else { t }))),
            Err(t) => self.voice.fail(&t),
        }
    }
}
