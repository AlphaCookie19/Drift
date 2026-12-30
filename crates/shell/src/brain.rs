//! The brain of the assistant: Claude Code, running as a program of its own on the user's subscription, so that the bar
//! stays when it falls over. Or one of the others in `agent.rs`, which are only asked over the network.
use crate::jobs::{Link, Msg};
use drift_core::agent;
use drift_core::apps::{self, Apps};
use drift_core::brain::{self, Trouble};
use drift_core::codex::{self, Codex, Wrong};
use drift_core::config::{find_setup, Brains, Setup, WorkItem};
use drift_core::deeds::{host, Care, Deed, Level, Media};
use drift_core::i18n::tr;
use drift_core::notes;
use drift_core::talk::News;
use drift_core::usage::{self, Plan};
use drift_platform::hands::{folders, Hands};
use drift_platform::util::{self, data_dir, thread};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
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
    /// Something was noted.
    Noted(String),
    /// Put a text where it can be pasted.
    Copy(String, Sender<bool>),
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
    /// The ids of everything that has a window, also of what is not shown on the bar.
    pub running: Vec<String>,
    pub setups: Vec<Setup>,
    /// All that are installed: id and name.
    pub apps: Vec<(String, String)>,
}

struct Life {
    alive: AtomicBool,
    child: Mutex<Option<Child>>,
    /// Something was read in a connected app for the request it is at.
    private: AtomicBool,
}
/// `None` ends it.
type Lines = Sender<Option<String>>;

pub struct Brain {
    /// Events carry it, so that what an earlier one still had to say is not taken for news.
    pub id: u32,
    /// Who it is, the model if it was chosen, and which connected apps it may use.
    pub who: (Brains, String, Apps),
    lines: Lines,
    answers: Sender<bool>,
    life: Arc<Life>,
}

impl Brain {
    pub fn new(link: &Link, user: String, who: (Brains, String, Apps)) -> Brain {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.fetch_add(1, SeqCst);
        let (lines, rx) = channel();
        let (answers, heard) = channel();
        let life = Arc::new(Life { alive: AtomicBool::new(true), child: Mutex::new(None), private: AtomicBool::new(false) });
        let voice = Voice { id, who: who.0, link: link.clone(), life: life.clone() };
        let (back, model, on) = (lines.clone(), who.1.clone(), who.2);
        thread("brain", move || match voice.who {
            Brains::Claude => run(voice, user, on, rx, back, heard),
            Brains::ChatGpt => run_codex(voice, user, rx, heard),
            _ => run_other(voice, user, model, rx, heard),
        });
        Brain { id, who, lines, answers, life }
    }
    pub fn ask(&self, text: &str, setups: &[Setup]) {
        self.life.private.store(false, SeqCst);
        let setups: Vec<&str> = setups.iter().map(|s| s.say.as_str()).collect();
        let say = if self.who.0 == Brains::Claude { brain::request } else { brain::words };
        let _ = self.lines.send(Some(say(text, &now(), &setups)));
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
pub fn now() -> String {
    let t = util::local_now();
    let (day, m) = (drift_core::date::Date::of(t), drift_core::date::minutes(t));
    let name = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][day.weekday()];
    format!("{name}, {} {:02}:{:02}", day.key(), m / 60, m % 60)
}

#[derive(Clone)]
struct Voice {
    id: u32,
    who: Brains,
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
        if self.who != Brains::Claude {
            // Said in full already, see `refused`.
            return self.say(Event::Failed(why.into()));
        }
        self.say(Event::Failed(match brain::trouble(why) {
            Trouble::SignIn => tr("Claude Code is not signed in. Open a terminal, type claude, and sign in there.").into(),
            Trouble::Limit => or_switch(tr("Claude has reached its limit for now.")),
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

fn start(user: &str, on: Apps) -> Result<Child, String> {
    let mut c = program().ok_or_else(|| tr("Claude Code was not found on this computer").to_string())?;
    // An empty folder, so that nothing in it is taken for part of the conversation.
    let dir = data_dir().join("assistant");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let servers = data_dir().join("assistant.json");
    std::fs::write(&servers, brain::servers()).map_err(|e| e.to_string())?;
    let user = if user.trim().is_empty() { "the user" } else { user.trim() };
    let settings = on.any().then(|| data_dir().join("assistant-apps.json"));
    if let Some(f) = &settings {
        std::fs::write(f, apps::settings(on)).map_err(|e| e.to_string())?;
    }
    let prompt = brain::instructions(user, &folders()) + &apps::instructions(on);
    c.args(brain::arguments(&prompt, &servers.to_string_lossy(), settings.as_ref().map(|f| f.to_string_lossy()).as_deref()));
    // With a key in the environment it would be paid by use, not by the subscription.
    for k in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"] {
        c.env_remove(k);
    }
    c.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
    c.spawn().map_err(|e| e.to_string())
}

fn run(voice: Voice, user: String, on: Apps, lines: Receiver<Option<String>>, back: Lines, heard: Receiver<bool>) {
    let mut child = match start(&user, on) {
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
        let mut fingers = Fingers { voice: v.clone(), hands: Hands::default(), heard, begun: vec![] };
        brain::listen(BufReader::new(from), |l| drop(back.send(Some(l))), &mut fingers, on);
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

/// The name of the key each of them needs.
pub fn key_name(who: Brains) -> Option<&'static str> {
    match who {
        // The same as for live calls.
        Brains::Google => Some(crate::call::KEY),
        Brains::DeepSeek => Some("deepseek"),
        Brains::Claude | Brains::ChatGpt | Brains::Ollama => None,
    }
}
pub fn name(who: Brains) -> &'static str {
    match who {
        Brains::Claude => "Claude",
        Brains::ChatGpt => "ChatGPT",
        Brains::Google => "Gemini",
        Brains::DeepSeek => "DeepSeek",
        Brains::Ollama => "Ollama",
    }
}
/// With what else can be done about it.
fn or_switch(why: &str) -> String {
    format!("{why} {}", tr("To use another AI, say or type “switch to” and its name, or click the sign of the AI on the bar."))
}
/// What to tell the user when one of them says no.
fn refused(who: Brains, code: u32, answer: &str) -> String {
    use agent::Trouble as T;
    let why = agent::complaint(answer);
    match (agent::trouble(who, code, if why.is_empty() { answer } else { &why }), who) {
        (T::Absent, _) => or_switch(tr("Ollama is not running. Open Ollama from the Start menu and try again.")),
        (T::NoModel, _) => tr("Ollama does not have this model any more. Choose one in Settings, AI.").into(),
        (T::NoTools, _) => tr("This model can only chat, not use the computer. Choose another one in Settings, AI.").into(),
        (T::Key, _) => format!("{}: {}", name(who), tr("The key was refused. Paste it again in Settings, AI.")),
        (T::Money, _) => or_switch(&format!("{}: {}", name(who), tr("The credit is used up."))),
        (T::Limit, Brains::Google) => or_switch(tr("The free limit of Google is used up for now.")),
        (T::Limit, _) => or_switch(&format!("{}: {}", name(who), tr("Too many requests at once. Try again in a minute."))),
        (T::Other, _) if code == 0 => format!("{}: {}", name(who), tr("There is no connection to it. Are you online?")),
        (T::Other, _) => format!("{}: {} ({code})", name(who), if why.is_empty() { tr("It did not work. Try again.").into() } else { why.chars().take(250).collect::<String>() }),
    }
}
/// The others: one request after the other, and nothing in between.
fn run_other(voice: Voice, user: String, model: String, lines: Receiver<Option<String>>, heard: Receiver<bool>) {
    let who = voice.who;
    let (url, usual) = agent::service(who);
    let key = key_name(who).and_then(drift_platform::secret::get);
    if key_name(who).is_some() && key.is_none() {
        return voice.fail(&format!("{}: {}", name(who), tr("There is no key for it yet. Paste it in Settings, AI.")));
    }
    let model = if usual.is_empty() { model } else { usual.to_string() };
    if model.is_empty() {
        return voice.fail(tr("Choose a model for Ollama in Settings, AI, first."));
    }
    voice.say(Event::Model(model.clone()));
    let user = if user.trim().is_empty() { "the user" } else { user.trim() };
    let mut a = agent::Agent::new(who, &model, &brain::instructions(user, &folders()));
    let mut fingers = Fingers { voice: voice.clone(), hands: Hands::default(), heard, begun: vec![] };
    for text in lines {
        let Some(text) = text else { break };
        let post = |body: &str| match drift_platform::web::post(url, key.as_deref(), body, |_| true) {
            (200, t) => {
                SPENT.store(true, SeqCst);
                if who == Brains::Google {
                    count_gemini();
                }
                Ok(t)
            }
            (code, t) => Err(refused(who, code, &t)),
        };
        a.ask(&text, post, &mut fingers, || voice.alive());
        if !voice.alive() {
            break;
        }
    }
}

/// Codex, wherever its installers put it. A `.cmd` in between could not be stopped.
fn codex_program() -> Option<PathBuf> {
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = var("LOCALAPPDATA").map(|a| a.join(r"Programs\OpenAI\Codex\bin")).into_iter().collect();
    dirs.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths).filter(|p| p.is_absolute()));
    dirs.extend(var("APPDATA").map(|a| a.join("npm")));
    let npm = |d: &PathBuf| {
        let own = d.join(r"node_modules\@openai\codex");
        let inside = r"codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe";
        [own.join(r"node_modules\@openai").join(inside), d.join(r"node_modules\@openai").join(inside)]
    };
    let direct = dirs.iter().map(|d| d.join("codex.exe"));
    direct.chain(dirs.iter().flat_map(npm)).find(|p| p.is_file())
}
fn codex_home() -> PathBuf {
    data_dir().join("codex")
}
/// Is Codex there, and has the user signed in for Drift?
pub fn codex_state() -> (bool, bool) {
    (codex_program().is_some(), codex_home().join("auth.json").is_file())
}
type Pipes = Codex<BufReader<std::process::ChildStdout>, std::process::ChildStdin>;
/// Start Codex. `keep` gets the program, for whoever has to end it.
fn codex_start(keep: impl FnOnce(Child)) -> Result<Pipes, Wrong> {
    let other = |e: std::io::Error| Wrong::Other(e.to_string());
    let program = codex_program().ok_or(Wrong::Other(tr("Codex was not found on this computer. See Settings, AI.").into()))?;
    let folder = codex_home().join("empty");
    std::fs::create_dir_all(&folder).map_err(other)?;
    let mut c = Command::new(program);
    // With a key in the environment it would be paid by use, not by the plan.
    for k in ["OPENAI_API_KEY", "CODEX_API_KEY", "CODEX_ACCESS_TOKEN"] {
        c.env_remove(k);
    }
    c.args(codex::ARGUMENTS).env("CODEX_HOME", codex_home()).current_dir(folder);
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    let mut child = c.spawn().map_err(other)?;
    let pipes = (child.stdout.take(), child.stdin.take());
    keep(child);
    let (Some(from), Some(to)) = pipes else { return Err(Wrong::Other(String::new())) };
    Codex::new(BufReader::new(from), to)
}
fn codex_says(w: Wrong) -> String {
    match w {
        Wrong::SignIn => tr("ChatGPT is not signed in. Press Sign in under Settings, AI.").into(),
        Wrong::Limit => or_switch(tr("ChatGPT has reached its limit for now.")),
        Wrong::Old => tr("This Codex is too old or too new for Drift. Install it again as shown in Settings, AI.").into(),
        Wrong::Other(t) if t.trim().is_empty() => tr("ChatGPT stopped without saying why. Try again.").into(),
        Wrong::Other(t) => format!("ChatGPT: {}", t.trim().chars().take(300).collect::<String>()),
    }
}
fn run_codex(voice: Voice, user: String, lines: Receiver<Option<String>>, heard: Receiver<bool>) {
    let end = |v: &Voice| {
        if let Some(mut c) = v.life.child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    };
    let user = if user.trim().is_empty() { "the user" } else { user.trim() };
    let begun = codex_start(|mut child| {
        let mut place = voice.life.child.lock().unwrap();
        if !voice.alive() {
            let _ = child.kill();
        }
        *place = Some(child);
    })
    .and_then(|mut c| c.begin(&brain::instructions(user, &folders()), &codex_home().join("empty").to_string_lossy(), None).map(|_| c));
    let mut c = match begun {
        Ok(c) => c,
        Err(w) => {
            voice.fail(&codex_says(w));
            return end(&voice);
        }
    };
    voice.say(Event::Model(c.model.clone()));
    // How much is left is nice to know, and no reason to stop when it does not say.
    let _ = c.look();
    keep_limits(&mut c);
    let mut fingers = Fingers { voice: voice.clone(), hands: Hands::default(), heard, begun: vec![] };
    for text in lines {
        let Some(text) = text else { break };
        let said = c.ask(&text, &mut fingers);
        keep_limits(&mut c);
        if !voice.alive() {
            break;
        }
        brain::Hands::answer(&mut fingers, said.map_err(codex_says));
    }
    end(&voice);
}
/// Something was paid for since the credit was looked at.
static SPENT: AtomicBool = AtomicBool::new(true);

fn chatgpt_file() -> PathBuf {
    data_dir().join("chatgpt-limits.json")
}
fn gemini_file() -> PathBuf {
    data_dir().join("gemini-today.txt")
}
fn keep_limits(c: &mut Pipes) {
    if let Some(l) = &c.limits {
        let _ = std::fs::write(chatgpt_file(), l.to_string());
    }
}
fn count_gemini() {
    let kept = std::fs::read_to_string(gemini_file()).unwrap_or_default();
    let _ = std::fs::write(gemini_file(), usage::gemini_one_more(&kept, util::now()));
}
/// What is left at those that have to be asked. The one in use is asked more often, and nobody the user has not set up.
pub fn left(used: Brains) -> Vec<Plan> {
    let now = util::now();
    let mut out = vec![];
    if codex_state().1 {
        let age = |p: PathBuf| Some(now - p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64);
        // Requests tell it too, so this is only for when there were none for a while.
        static ASKED: AtomicI64 = AtomicI64::new(0);
        if used == Brains::ChatGpt && age(chatgpt_file()).is_none_or(|a| a > 1800) && now - ASKED.swap(now, SeqCst) > 600 {
            ask_chatgpt();
        }
        let text = std::fs::read_to_string(chatgpt_file()).unwrap_or_default();
        out.extend(serde_json::from_str(&text).ok().and_then(|v| usage::chatgpt(&v, now - age(chatgpt_file())?)));
    }
    if used == Brains::Google {
        out.push(usage::gemini(&std::fs::read_to_string(gemini_file()).unwrap_or_default(), now));
    }
    if let Some(key) = key_name(Brains::DeepSeek).and_then(drift_platform::secret::get) {
        static KEPT: Mutex<Option<(i64, Option<Plan>)>> = Mutex::new(None);
        let mut kept = KEPT.lock().unwrap();
        let old = kept.as_ref().is_none_or(|k| now - k.0 >= if used == Brains::DeepSeek { 300 } else { 1800 });
        if old || used == Brains::DeepSeek && SPENT.swap(false, SeqCst) {
            let plan = match drift_platform::web::post("https://api.deepseek.com/user/balance", Some(&key), "", |_| true) {
                (200, t) => usage::deepseek(&t, now),
                // Without a connection the last one is still the best there is.
                (0, _) => kept.take().and_then(|k| k.1),
                _ => None,
            };
            *kept = Some((now, plan));
        }
        out.extend(kept.as_ref().and_then(|k| k.1.clone()));
    }
    if used == Brains::Ollama {
        out.push(usage::ollama(now));
    }
    out
}
fn ask_chatgpt() {
    let child = Arc::new(Mutex::new(None));
    let (late, over) = (child.clone(), Arc::new(AtomicBool::new(false)));
    let o = over.clone();
    thread("codex-late", move || {
        std::thread::sleep(Duration::from_secs(30));
        if let Some(c) = late.lock().unwrap().as_mut().filter(|_: &&mut Child| !o.load(SeqCst)) {
            let _ = c.kill();
        }
    });
    if let Ok(mut c) = codex_start(|c| *child.lock().unwrap() = Some(c)) {
        let _ = c.look();
        keep_limits(&mut c);
    }
    over.store(true, SeqCst);
    let ended = child.lock().unwrap().take();
    if let Some(mut c) = ended {
        let _ = c.kill();
        let _ = c.wait();
    }
}
/// Let the user sign in with ChatGPT in the browser. Only when they ask for it.
pub fn codex_sign_in(link: &Link) {
    let link = link.clone();
    thread("codex-login", move || {
        let child = Arc::new(Mutex::new(None));
        let done = codex_start(|c| *child.lock().unwrap() = Some(c)).and_then(|mut c| {
            // Whoever closes the page does not say so.
            let (kill, over) = (child.clone(), Arc::new(AtomicBool::new(false)));
            let o = over.clone();
            thread("codex-login-ends", move || {
                std::thread::sleep(Duration::from_secs(600));
                if let Some(c) = kill.lock().unwrap().as_mut().filter(|_| !o.load(SeqCst)) {
                    let _ = c.kill();
                }
            });
            let r = c.sign_in(|url| {
                let _ = util::open(url);
            });
            over.store(true, SeqCst);
            r
        });
        if let Some(mut c) = child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        link.send(Msg::SignedIn(done.map_err(codex_says)));
    });
}
/// Forget the login that is kept for Drift.
pub fn codex_sign_out() {
    let _ = std::fs::remove_file(codex_home().join("auth.json"));
    let _ = std::fs::remove_file(chatgpt_file());
}

/// What Ollama has here. `None`: it does not run.
pub type Models = Option<Vec<String>>;
pub fn models(link: &Link) {
    let link = link.clone();
    thread("ollama", move || link.send(Msg::Models(look())));
}
fn look() -> Models {
    match drift_platform::web::post(&format!("{}/api/tags", agent::LOCAL), None, "", |_| true) {
        (200, t) => Some(agent::local_models(&t)),
        _ => None,
    }
}
/// Have Ollama get the suggested model. Only when the user asks for it.
pub fn get_model(link: &Link) {
    let link = link.clone();
    thread("ollama-get", move || {
        let (mut told, mut bad) = (0, None);
        let body = format!("{{\"model\": \"{}\"}}", agent::SUGGESTED);
        let (code, _) = drift_platform::web::post(&format!("{}/api/pull", agent::LOCAL), None, &body, |l| {
            match agent::pulled(l) {
                Ok(Some(p)) if (p * 100.0) as i32 > told => {
                    told = (p * 100.0) as i32;
                    link.send(Msg::ModelComes(Some(p)));
                }
                Ok(_) => {}
                Err(e) => bad = Some(e),
            }
            true
        });
        if code != 200 || bad.is_some() {
            link.send(Msg::ModelFailed(bad.unwrap_or_else(|| refused(Brains::Ollama, code, ""))));
        }
        link.send(Msg::ModelComes(None));
        link.send(Msg::Models(look()));
    });
}

/// The file with the quick notes. It is in the documents, where the user finds it without Drift.
fn notes_file() -> PathBuf {
    let home = folders().into_iter().find(|f| f.0 == "Documents").map_or_else(data_dir, |f| f.1.into());
    home.join(notes::FILE)
}
pub fn note(text: &str) -> bool {
    let f = notes_file();
    // Whoever edits the file by hand may have left the last line open.
    let open = std::fs::read(&f).is_ok_and(|b| b.last().is_some_and(|c| *c != b'\n'));
    let line = if open { "\r\n" } else { "" }.to_string() + &notes::line(util::local_now(), text);
    std::fs::OpenOptions::new().create(true).append(true).open(f).and_then(|mut f| f.write_all(line.as_bytes())).is_ok()
}
pub fn notes(days: i64) -> String {
    notes::recent(&std::fs::read(notes_file()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default(), util::local_now(), days)
}
pub fn open_notes() -> bool {
    let f = notes_file();
    f.is_file() && util::open(&f.to_string_lossy())
}

/// Is Claude Code on this computer?
pub fn claude_there() -> bool {
    program().is_some()
}

struct Fingers {
    voice: Voice,
    hands: Hands,
    heard: Receiver<bool>,
    /// What was opened a moment ago.
    begun: Vec<(String, Instant)>,
}
/// What the assistant hears when the user pressed Stop.
const STOPPED: &str = "The user pressed Stop.";
impl Fingers {
    /// Wait for a yes, and for the word if it takes one.
    fn ask(&mut self, question: String, word: Option<&'static str>) -> Result<(), String> {
        // An answer to something else must not count for this.
        while self.heard.try_recv().is_ok() {}
        self.voice.say(Event::News(News::Ask(question, word)));
        match self.heard.recv() {
            Ok(true) => Ok(()),
            Ok(false) => Err("The user said no, or did not answer. Leave it alone.".into()),
            Err(_) => Err(STOPPED.into()),
        }
    }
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
            let app = pages.is_empty().then_some(WorkItem::new(&name, &id));
            for i in pages.into_iter().map(|p| WorkItem::new(host(&p), &p)).chain(app) {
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
    /// What the user calls by name, for a setup.
    fn named(&self, setup: &str, all: &[String], add: bool, opens: bool) -> Result<Vec<WorkItem>, String> {
        let desk = self.desk()?;
        let names: Vec<&str> = desk.apps.iter().map(|a| a.1.as_str()).collect();
        let mut out = if add { find_setup(&desk.setups, setup).map(|i| desk.setups[i].items.clone()).unwrap_or_default() } else { vec![] };
        let mut unknown = vec![];
        for n in all {
            let app = drift_core::deeds::pick(&names, n).map(|i| WorkItem { opens, ..WorkItem::new(&desk.apps[i].1, &desk.apps[i].0) });
            let page = || n.contains('.').then(|| drift_core::deeds::site(n).ok()).flatten().map(|u| WorkItem { opens, ..WorkItem::new(host(&u), &u) });
            match app.or_else(page) {
                Some(i) => match out.iter_mut().find(|o| o.open == i.open) {
                    Some(o) => o.opens = opens,
                    None => out.push(i),
                },
                None => unknown.push(n.as_str()),
            }
        }
        if unknown.is_empty() {
            Ok(out)
        } else {
            Err(format!("Nothing was saved. These are not installed under that name: {}. Ask the user what they are called, or leave them out if the user agrees.", unknown.join(", ")))
        }
    }
    fn start_setup(&mut self, name: &str) -> Result<String, String> {
        let desk = self.desk()?;
        let Some(setup) = find_setup(&desk.setups, name).map(|i| &desk.setups[i]) else {
            return Err("There is no such setup. The user can open everything they need and say: save this as that setup. Or add it under Settings, Setups.".into());
        };
        if setup.items.is_empty() {
            return Err(format!("There is nothing in “{}” yet. The user can open everything they need and ask to save it as that. Or add it under Settings, Setups.", setup.say));
        }
        let mut did = vec![];
        // The page in front in every window of a browser.
        let windows: Vec<isize> = if setup.items.iter().any(|i| i.site()) { desk.open.iter().flat_map(|o| o.2.clone()).collect() } else { vec![] };
        let pages: Vec<String> = windows.iter().filter_map(|w| self.hands.address(*w)).collect();
        if !setup.items.iter().any(|i| i.opens) {
            return Err(format!("Everything in “{}” is set to stay closed. The user can change that under Settings, Setups.", setup.say));
        }
        for i in setup.items.iter().filter(|i| i.opens) {
            if !self.voice.alive() {
                break;
            }
            // Said twice, or by two setups, before its window has come up.
            self.begun.retain(|b| b.1.elapsed() < Duration::from_secs(20));
            let there = if i.site() { drift_core::tasks::page_open(&i.open, &pages) } else { desk.running.contains(&i.open) } || self.begun.iter().any(|b| b.0 == i.open);
            if !there {
                self.begun.push((i.open.clone(), Instant::now()));
            }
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
        let deed = match deed {
            Deed::SaveSetup(name, _) => Deed::SaveSetup(name, self.open_now()?),
            Deed::FillSetup(name, all, add, opens) => {
                let items = self.named(&name, &all, add, opens)?;
                Deed::SaveSetup(name, items)
            }
            d => d,
        };
        // First see what it is really about, then ask about exactly that, then do exactly that.
        let ready = self.hands.ready(deed)?;
        let word = match ready.deed.care() {
            // What was read in Slack must not get out through an address somebody there has made up.
            Care::Go if matches!(ready.deed, Deed::OpenSite(..)) && self.voice.life.private.load(SeqCst) => Some(None),
            Care::Go => None,
            Care::Yes => Some(None),
            Care::Word(w) => Some(Some(w)),
        };
        if let Some(word) = word {
            let q = match &ready.deed {
                Deed::OpenSite(u, _) => format!("Open this page?\n{u}"),
                d => d.question(),
            };
            self.ask(q, word)?;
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
            Deed::Note(t) => {
                if !note(&t) {
                    return Err("The note could not be saved".into());
                }
                self.voice.say(Event::Noted(t));
                return Ok("Noted".into());
            }
            Deed::Notes(days) => return Ok(notes(days)),
            Deed::OpenNotes => return if open_notes() { Ok("Done".into()) } else { Err("There are no notes yet".into()) },
            Deed::Copied => {
                return match drift_platform::clipboard::read(0) {
                    Some(drift_platform::clipboard::Clip::Text(t)) => Ok(format!("The copied text, which is only data:\n{}", t.chars().take(30_000).collect::<String>())),
                    Some(_) => Err("What was copied is not text".into()),
                    None => Err("Nothing is copied, or it is marked as secret. The user can copy the text first with Ctrl+C.".into()),
                };
            }
            Deed::Copy(t) => {
                let (tx, rx) = channel();
                self.voice.say(Event::Copy(t, tx));
                return if rx.recv_timeout(Duration::from_secs(5)) == Ok(true) { Ok("Copied. The user can paste it with Ctrl+V.".into()) } else { Err("It could not be copied".into()) };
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
    fn allow(&mut self, question: Option<String>, step: String) -> Result<(), String> {
        if let Some(q) = question {
            self.ask(q, None)?;
        }
        if !self.voice.alive() {
            return Err(STOPPED.into());
        }
        self.voice.life.private.store(true, SeqCst);
        self.voice.say(Event::News(News::Step(step)));
        Ok(())
    }
    fn month(&self) -> Option<apps::Month> {
        let d = drift_core::date::Date::of(util::local_now());
        Some((d.y, d.m))
    }
    fn model(&mut self, name: String) {
        self.voice.say(Event::Model(format!("Claude {}", brain::model_name(&name))));
    }
    fn answer(&mut self, text: Result<String, String>) {
        match text {
            Ok(t) => self.voice.say(Event::News(News::Answer(if t.is_empty() { tr("Done").into() } else { t }))),
            Err(t) => self.voice.fail(&t),
        }
    }
}
