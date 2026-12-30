//! A live call: Gemini hears and speaks, Claude does what is wanted, and the user alone can say yes to it. Threads of its
//! own carry the sound; what is said arrives here as news.
use crate::app::{App, Tick};
use crate::brain::Brain;
use crate::jobs::{Link, Msg};
use crate::state::*;
use crate::views::topic;
use drift_core::i18n::tr;
use drift_core::live::{self, Heard, Trouble, Wish};
use drift_core::talk::{Phase, Talk};
use drift_platform::secret;
use drift_platform::socket::Socket;
use drift_platform::util::thread;
use drift_platform::voice::{self, Speaker};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the key is kept as.
pub const KEY: &str = "gemini";
/// An answer is over when nothing follows for so long: “yes” may go on with “terday”.
const PAUSE: u64 = 900;
/// Nobody has said anything for so long: then somebody forgot to hang up.
const FORGOTTEN: u64 = 5 * 60_000;
/// Text that is kept to be shown.
const SHOWN: usize = 400;

pub enum Event {
    Heard(Heard),
    /// How the microphone does, for the report.
    Microphone(String),
    /// It is over, for this reason.
    Over(String),
}
/// What there is to see of a call.
#[derive(Default)]
pub struct Shown {
    /// The other side is there.
    pub on: bool,
    pub muted: bool,
    /// The last words of the user, and those of the answer.
    pub said: String,
    pub answer: String,
    /// What was said since it asked for permission: by the user, and by itself.
    reply: String,
    own: String,
    /// It was called by its name, so it says that it is there.
    pub greets: bool,
    /// What the user has said together with its name.
    pub asks: Option<String>,
    /// The next words of the user begin something new.
    over: bool,
}
enum Out {
    Sound(Vec<i16>),
    Text(String),
}

/// Dropped, it is hung up.
pub struct Call {
    pub id: u32,
    out: Sender<Out>,
    stop: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    socket: Line,
    /// What is being done for it.
    wish: Option<Wish>,
}
type Line = Arc<Mutex<Option<Arc<Socket>>>>;

impl Call {
    fn new(link: &Link, user: String, voice: String, key: String) -> Call {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.fetch_add(1, SeqCst);
        let (out, rx) = channel();
        let c = Call { id, out: out.clone(), stop: Default::default(), muted: Default::default(), socket: Default::default(), wish: None };
        let all = Ends { id, link: link.clone(), stop: c.stop.clone(), muted: c.muted.clone(), line: c.socket.clone() };
        let e = all.clone();
        thread("call-out", move || e.speak(rx));
        thread("call", move || all.run(&user, &voice, &key, out));
        c
    }
    fn send(&self, text: String) {
        let _ = self.out.send(Out::Text(text));
    }
}
impl Drop for Call {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // Closing may have to wait for something that is being sent.
        let line = self.socket.clone();
        thread("call-end", move || {
            if let Some(s) = line.lock().unwrap().take() {
                s.close();
            }
        });
    }
}

#[derive(Clone)]
struct Ends {
    id: u32,
    link: Link,
    stop: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    line: Line,
}
impl Ends {
    fn tell(&self, e: Event) {
        if !self.stop.load(SeqCst) {
            self.link.send(Msg::Call(self.id, e));
        }
    }
    /// Everything goes out one after the other. While there is no connection sound is lost, and the rest waits.
    fn speak(&self, rx: Receiver<Out>) {
        for o in rx {
            let text = match o {
                Out::Sound(s) => {
                    if let Some(l) = self.now() {
                        l.send(&live::sound(&s));
                    }
                    continue;
                }
                Out::Text(t) => t,
            };
            let until = Instant::now() + Duration::from_secs(20);
            while !self.stop.load(SeqCst) && Instant::now() < until && !self.now().is_some_and(|l| l.send(&text)) {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    fn now(&self) -> Option<Arc<Socket>> {
        self.line.lock().unwrap().clone()
    }
    fn run(&self, user: &str, voice: &str, key: &str, out: Sender<Out>) {
        let speaker = Speaker::new();
        let mut handle: Option<String> = None;
        let mut hears = false;
        let mut misses = 0;
        while !self.stop.load(SeqCst) {
            let why = match Socket::open(live::HOST, &live::path(key)) {
                Err(e) => e.message(),
                Ok(s) => {
                    let s = Arc::new(s);
                    if s.send(&live::setup(user, voice, &crate::brain::now(), handle.as_deref())) {
                        self.listen(&s, &speaker, &mut handle, &mut misses, || {
                            if !std::mem::replace(&mut hears, true) {
                                self.microphone(out.clone(), speaker.speaks.clone());
                            }
                        })
                    } else {
                        "nothing could be sent".into()
                    }
                }
            };
            *self.line.lock().unwrap() = None;
            misses += 1;
            // A key that is wrong stays wrong. The rest may be a short interruption.
            if live::trouble(&why) != Trouble::Other || !hears || misses > 4 {
                return self.tell(Event::Over(why));
            }
            std::thread::sleep(Duration::from_millis(400 * misses));
        }
    }
    /// Until the line is cut; then why.
    fn listen(&self, s: &Arc<Socket>, speaker: &Speaker, handle: &mut Option<String>, misses: &mut u64, mut ready: impl FnMut()) -> String {
        loop {
            let m = match s.receive() {
                Ok(m) => m,
                Err(e) => return e,
            };
            if self.stop.load(SeqCst) {
                return String::new();
            }
            for h in live::read(&m) {
                match h {
                    Heard::Ready => {
                        // Before that it wants to hear nothing else.
                        *self.line.lock().unwrap() = Some(s.clone());
                        *misses = 0;
                        ready();
                        self.tell(Event::Heard(Heard::Ready));
                    }
                    Heard::Sound(s) => speaker.play(s),
                    Heard::Interrupted => {
                        speaker.hush();
                        self.tell(Event::Heard(Heard::Interrupted));
                    }
                    Heard::Handle(h) => *handle = Some(h),
                    // Better in between than in the middle of a word later.
                    Heard::Leaving if handle.is_some() => return "leaving".into(),
                    Heard::Leaving => {}
                    h => self.tell(Event::Heard(h)),
                }
            }
        }
    }
    fn microphone(&self, out: Sender<Out>, speaks: Arc<AtomicBool>) {
        let e = self.clone();
        thread("call-microphone", move || {
            // Small parts are collected, so that not every one needs a message.
            let mut part: Vec<i16> = vec![];
            let how = voice::listen(&e.stop, &speaks, |s| {
                if e.muted.load(SeqCst) {
                    return part.clear();
                }
                part.extend_from_slice(s);
                if part.len() >= live::IN as usize / 20 {
                    let _ = out.send(Out::Sound(std::mem::take(&mut part)));
                }
            });
            match how {
                Some(h) if e.stop.load(SeqCst) => e.link.send(Msg::Call(e.id, Event::Microphone(h))),
                _ => e.tell(Event::Over(tr("The microphone cannot be used. Look under Privacy, Microphone in the Windows settings.").into())),
            }
        });
    }
}

fn add(to: &mut String, more: &str) {
    *to += more;
    let n = to.chars().count();
    if n > SHOWN {
        *to = to.chars().skip(n - SHOWN).collect();
    }
}

impl App {
    /// The user has said its name.
    pub fn call_by_name(&mut self) {
        self.call();
        if let Some(s) = &mut self.st.call {
            s.greets = true;
            self.later(Tick::CallForgotten, crate::wake::NOBODY);
        }
    }
    /// The call button: begin, or show where the key goes.
    pub fn call(&mut self) {
        if self.call.is_some() {
            return;
        }
        let Some(key) = secret::get(KEY).filter(|k| live::is_key(k)) else {
            self.st.gemini = false;
            self.say(tr("A live call needs a key from Google"), tr("It is free. Paste it here once."));
            return self.open(What::Settings(Page::Ai), None, None);
        };
        // One microphone is enough.
        (self.take, self.st.dictate) = (None, crate::hear::Dictate::Off);
        if self.st.talk.as_ref().is_some_and(|t| !t.busy()) {
            self.st.talk = None;
        }
        self.cancel(Tick::Talk);
        self.call = Some(Call::new(&self.link, self.user_name(), self.st.cfg.ai.voice.clone(), key));
        self.st.call = Some(Shown::default());
        self.call_log = "connecting".into();
        self.later(Tick::CallForgotten, FORGOTTEN);
        self.listen_for_name();
        self.dirty |= topic::ALL;
    }
    /// The name to use for the user.
    pub fn user_name(&self) -> String {
        Some(self.st.cfg.general.name.clone()).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| self.st.user.clone())
    }
    pub fn hang_up(&mut self) {
        if self.call.is_some() && self.brain.is_some() {
            self.later(Tick::Brain, crate::talk::REMEMBERS);
        }
        (self.call, self.st.call) = (None, None);
        self.listen_for_name();
        self.cancel(Tick::CallReply);
        self.cancel(Tick::CallForgotten);
        self.dirty |= topic::ALL;
    }
    pub fn call_mute(&mut self) {
        let (Some(c), Some(s)) = (&self.call, &mut self.st.call) else { return };
        s.muted ^= true;
        c.muted.store(s.muted, SeqCst);
        if s.muted {
            c.send(live::quiet());
        }
        self.dirty |= topic::PILL;
    }
    pub fn call_says(&mut self, id: u32, e: Event) {
        if let Event::Microphone(how) = &e {
            self.call_log = format!("{}, microphone {how}", self.call_log);
            return;
        }
        let (Some(c), Some(s)) = (self.call.as_mut().filter(|c| c.id == id), &mut self.st.call) else { return };
        self.dirty |= topic::PILL;
        match e {
            Event::Microphone(_) => {}
            Event::Over(why) => {
                // Never the address, because the key is in it.
                self.call_log = format!("over: {why}");
                let text = match live::trouble(&why) {
                    Trouble::Key => tr("Google did not take the key. Check it in the settings under AI.").to_string(),
                    Trouble::Limit => tr("The free use of Google is up for now. Try again later.").into(),
                    Trouble::Other => format!("{} {why}", tr("The call was cut off.")),
                };
                self.hang_up();
                self.say(tr("Live call"), &text);
            }
            Event::Heard(h) => match h {
                Heard::Ready => {
                    s.on = true;
                    self.call_log = "connected".into();
                    if let Some(t) = s.asks.take() {
                        add(&mut s.said, &t);
                        c.send(live::first(&t));
                    }
                    if std::mem::take(&mut s.greets) {
                        c.send(live::tell("The user has just called you by saying Hey Drift. Say only that you are there, in one to three words, such as Yes? or I'm here."));
                    }
                }
                Heard::User(t) => {
                    if std::mem::take(&mut s.over) {
                        s.said.clear();
                        s.answer.clear();
                    }
                    add(&mut s.said, &t);
                    let asked = self.st.talk.as_ref().is_some_and(|t| matches!(t.phase, Phase::Asking(_)));
                    if asked {
                        add(&mut s.reply, &t);
                    }
                    self.later(Tick::CallReply, PAUSE);
                    self.later(Tick::CallForgotten, FORGOTTEN);
                }
                Heard::Own(t) => {
                    s.over = true;
                    add(&mut s.answer, &t);
                    add(&mut s.own, &t);
                }
                Heard::Interrupted | Heard::TurnOver => s.over = true,
                Heard::Do(w, what) => {
                    if live::wants_mute(&s.said) || live::wants_mute(&what) {
                        c.send(live::noted(&w, "The microphone of the call was muted instead, which is what the user meant."));
                        if !s.muted {
                            self.call_mute();
                        }
                        return;
                    }
                    let busy = self.st.talk.as_ref().map(|t| matches!(t.phase, Phase::Asking(_)));
                    if what.trim().is_empty() {
                        return c.send(live::result(&w, "Nothing was said about what to do. Ask the user."));
                    }
                    // This is what the model says, so it must never count as the answer of the user.
                    if busy == Some(true) {
                        return c.send(live::noted(&w, "Nothing was done. Drift still waits for the user to answer the question before."));
                    }
                    if let Some(old) = c.wish.replace(w) {
                        c.send(live::noted(&old, "Dropped for something newer."));
                    }
                    self.talk_request(what);
                }
                Heard::Stop(w) => {
                    if let Some(old) = c.wish.take() {
                        c.send(live::noted(&old, "Stopped by the user."));
                    }
                    c.send(live::result(&w, "Stopped."));
                    (self.brain, self.st.talk) = (None, None);
                    self.cancel(Tick::Talk);
                }
                Heard::Away(w, away) => {
                    c.send(live::result(
                        &w,
                        if away { "Done: the bar shows that the user is away. Say one short sentence." } else { "Done: the bar shows that the user is back. Say one short sentence." },
                    ));
                    self.mark_away(away);
                }
                Heard::Mute(w) => {
                    c.send(live::result(&w, "Muted. Only the user can unmute, with the microphone button."));
                    if !s.muted {
                        self.call_mute();
                    }
                }
                Heard::Note(w, text) => {
                    let ok = !text.is_empty() && crate::brain::note(&text);
                    c.send(live::result(&w, if ok { "Saved. Say only: Noted." } else { "It could not be saved. Tell the user." }));
                    if ok {
                        self.say(tr("Noted"), &text);
                    }
                }
                Heard::Notes(w, days) => c.send(live::result(&w, &crate::brain::notes(days))),
                // It may still be saying goodbye.
                Heard::End => self.later(Tick::CallForgotten, 2500),
                Heard::Cancelled(ids) => {
                    // The user went on talking. What was begun goes on, and is told as news.
                    if c.wish.as_ref().is_some_and(|w| ids.contains(&w.id)) {
                        c.wish = None;
                    }
                }
                Heard::Sound(_) | Heard::Handle(_) | Heard::Leaving => {}
            },
        }
    }
    /// The user has stopped talking after a question. Only their own words decide it, and never what the model makes of them.
    pub fn call_reply(&mut self) {
        // It does not depend on what the model makes of it.
        if self.st.call.as_ref().is_some_and(|s| !s.muted && live::wants_mute(&s.said)) {
            return self.call_mute();
        }
        let (Some(s), Some(Phase::Asking(a))) = (&mut self.st.call, self.st.talk.as_ref().map(|t| &t.phase)) else { return };
        let word = a.word.filter(|_| a.sure);
        let Some(yes) = live::agreed(&s.reply, word, &s.own) else {
            return s.reply.clear();
        };
        self.talk_answer(yes);
    }
    /// The task has got somewhere: the voice asks, or tells how it went.
    pub fn call_task(&mut self) {
        let (Some(c), Some(s), Some(t)) = (&mut self.call, &mut self.st.call, &self.st.talk) else { return };
        match &t.phase {
            Phase::Asking(a) => {
                s.reply.clear();
                s.own.clear();
                c.send(if a.sure { live::ask_word() } else { live::ask(&a.what) });
            }
            Phase::Done(text) => match c.wish.take() {
                Some(w) => c.send(live::result(&w, text)),
                None => c.send(live::tell(&format!("The task is finished. Tell the user in one sentence: {text}"))),
            },
            _ => {}
        }
    }
    pub fn brain_for(&mut self, text: &str) {
        let user = self.user_name();
        let link = &self.link;
        let who = (self.st.cfg.ai.brain, self.st.cfg.ai.local_model.clone(), self.st.cfg.ai.apps);
        // Another one was chosen since, or a connected app was switched on or off.
        if self.brain.as_ref().is_some_and(|b| b.who != who) {
            self.brain = None;
        }
        self.brain.get_or_insert_with(|| Brain::new(link, user, who)).ask(text, &self.st.cfg.setups);
        self.st.talk.get_or_insert_with(Talk::default).request(text.into());
    }
    /// Keep the key that was pasted. It is never shown again, and never leaves this computer except to Google.
    pub fn keep_key(&mut self) {
        let k = self.st.draft(Field::Gemini).trim().to_string();
        if k.is_empty() {
            return;
        }
        if !live::is_key(&k) {
            return self.say(tr("That does not look like a key"), tr("Copy it again from Google AI Studio."));
        }
        self.st.drafts.remove(&Field::Gemini);
        self.st.gemini = secret::keep(KEY, &k);
        self.set_field(None);
        self.dirty |= topic::ALL;
        if self.st.gemini {
            self.say(tr("The key is saved"), tr("Press the wave button on the bar to call."));
        } else {
            self.say(tr("The key could not be saved"), "");
        }
    }
    pub fn forget_key(&mut self) {
        self.hang_up();
        secret::forget(KEY);
        self.brain = None;
        self.st.gemini = false;
        self.dirty |= topic::ALL;
    }
}
