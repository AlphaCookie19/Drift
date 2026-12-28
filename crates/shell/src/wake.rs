//! Waits for “Hey Drift”. A small model on this computer does that, in a process of its own with little priority. What it
//! hears is compared and forgotten: nothing is written down and nothing leaves the computer.
use crate::app::{App, Tick};
use crate::hear::{able, get_model, Dictate, Ears};
use crate::jobs::{Link, Msg};
use drift_core::hearing::{after_name, called, only_name, window, Cut, Pieces, WAKE};
use drift_core::i18n::tr;
use drift_core::{agent, notes};
use drift_platform::{mic, util};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

/// How long to wait before trying the microphone again.
const AGAIN: u64 = 60_000;
/// More samples than anything that is said to it can have.
const MOST: usize = 16_000 * 60;
/// How long a call goes on after a request that began it, if nothing more is said.
const REQUEST: u64 = 120_000;
/// Whoever was called by mistake leaves soon.
pub const NOBODY: u64 = 15_000;

fn model() -> PathBuf {
    util::data_dir().join("voice").join(WAKE.file)
}
fn there() -> bool {
    std::fs::metadata(model()).is_ok_and(|m| m.len() == WAKE.size)
}

/// Dropped, nobody listens any more.
pub struct Wake {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}
impl Wake {
    fn new(link: &Link) -> Wake {
        let w = Wake { stop: Default::default(), child: Default::default() };
        let (stop, child, link) = (w.stop.clone(), w.child.clone(), link.clone());
        util::thread("wake", move || {
            let Some(from) = (|| {
                let mut c = Command::new(std::env::current_exe().ok()?);
                // It ends when this program does, because then nobody holds the other end of its input.
                c.arg("--wake").arg(model()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
                c.creation_flags((CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS).0);
                let mut p = c.spawn().ok()?;
                let from = p.stdout.take()?;
                *child.lock().unwrap() = Some(p);
                Some(from)
            })() else {
                return link.send(Msg::Woken(false));
            };
            if stop.load(SeqCst) {
                return end(&child);
            }
            let mut from = BufReader::new(from);
            let mut line = String::new();
            while from.read_line(&mut line).is_ok_and(|n| n > 0) {
                // Only the name, or how many samples of what was said with it follow.
                let what = match line.trim().parse::<usize>() {
                    Ok(n) => {
                        let mut b = vec![0; n.min(MOST) * 2];
                        if from.read_exact(&mut b).is_err() {
                            break;
                        }
                        Msg::Called(b.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect())
                    }
                    Err(_) => Msg::Woken(true),
                };
                line.clear();
                if !stop.load(SeqCst) {
                    link.send(what);
                }
            }
            if !stop.load(SeqCst) {
                link.send(Msg::Woken(false));
            }
            end(&child);
        });
        w
    }
}
fn end(child: &Mutex<Option<Child>>) {
    if let Some(mut c) = child.lock().unwrap().take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}
impl Drop for Wake {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        end(&self.child);
    }
}

/// The process of its own: a line goes out whenever it was called.
pub fn run(model: &str) -> bool {
    use whisper_rs::*;
    if !able() {
        return false;
    }
    std::thread::spawn(|| {
        let _ = std::io::stdin().read(&mut [0]);
        std::process::exit(0);
    });
    let Ok(c) = WhisperContext::new_with_params(model, WhisperContextParameters::default()) else { return false };
    let Ok(mut s) = c.create_state() else { return false };
    let mut heard = |sound: &[i16]| {
        let sound: Vec<f32> = sound.iter().map(|s| *s as f32 / 32768.0).collect();
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_n_threads(2);
        p.set_language(Some("en"));
        p.set_initial_prompt(WAKE.hint);
        p.set_audio_ctx(window(sound.len()));
        p.set_no_context(true);
        p.set_single_segment(true);
        p.set_max_tokens(12);
        p.set_temperature_inc(0.0);
        p.set_suppress_blank(true);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        let ok = s.full(p, &sound).is_ok();
        let text: String = (0..s.full_n_segments()).filter_map(|i| s.get_segment(i)?.to_str_lossy().ok().map(|t| t.into_owned())).collect();
        (ok && called(&text)).then_some(text)
    };
    let mut pieces = Pieces::default();
    mic::stream(&AtomicBool::new(false), |part| {
        let mut out = std::io::stdout().lock();
        let told = match pieces.add(part) {
            Some(Cut::Start(p)) => match heard(&p) {
                // Whoever goes on talking has said more than the name, and all of it counts.
                Some(t) if pieces.speaking() || !only_name(p.len()) && after_name(&t).is_some_and(|r| !r.is_empty()) => {
                    pieces.go_on(p);
                    Ok(())
                }
                Some(_) => writeln!(out, "yes"),
                None => Ok(()),
            },
            Some(Cut::Whole(v)) => writeln!(out, "{}", v.len()).and_then(|_| out.write_all(&v.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<_>>())),
            None => Ok(()),
        };
        told.and_then(|_| out.flush()).is_ok()
    });
    false
}

impl App {
    /// Begin or stop listening for its name, whatever is right now. In a call and while dictating the microphone is busy.
    pub fn listen_for_name(&mut self) {
        let want = self.st.cfg.ai.wake && self.st.ears == Ears::Ready && self.call.is_none() && self.st.dictate == Dictate::Off && !self.run.hands_off;
        if !want {
            self.wake = None;
        } else if self.wake.is_none() && !self.waiting(Tick::Wake) {
            if there() {
                self.wake = Some(Wake::new(&self.link));
            } else if !std::mem::replace(&mut self.wake_fetching, true) {
                // Whoever has the voice model has said yes to one already, and this is a small one.
                let link = self.link.clone();
                util::thread("wake-model", move || link.send(Msg::WakeModel(get_model(&WAKE, &model(), |_| {}).is_ok())));
            }
        }
        self.st.wakes = self.wake.is_some();
    }
    pub fn wake_model(&mut self, ok: bool) {
        self.wake_fetching = false;
        if !ok {
            self.later(Tick::Wake, 10 * AGAIN);
        }
        self.listen_for_name();
        self.dirty |= crate::views::topic::PILL;
    }
    /// It was called, and something was said with it. That is written down on this computer first: a note stays here.
    pub fn called(&mut self, sound: Vec<i16>) {
        if self.wake.is_none() || util::locked() {
            return;
        }
        let names = self.st.tasks.iter().map(|t| self.st.app_name(&t.id)).collect();
        self.st.dictate = Dictate::Writing;
        crate::hear::write(&self.link, sound, names);
        self.listen_for_name();
        self.dirty |= crate::views::topic::PILL;
    }
    pub fn called_for(&mut self, text: Option<String>) {
        if self.st.dictate == Dictate::Writing && self.take.is_none() {
            self.st.dictate = Dictate::Off;
        }
        self.dirty |= crate::views::topic::PILL;
        let rest = text.as_deref().map(|t| after_name(t).unwrap_or_default()).unwrap_or_default();
        if let Some(n) = notes::taken(&rest) {
            self.note(&n);
        } else if self.call.is_some() || self.take.is_some() {
            // The user did not wait for it.
        } else if notes::opened(&rest) {
            self.open_notes();
        } else if agent::swap(&rest).is_some() || !self.st.gemini && !rest.is_empty() {
            self.talk_request(rest);
        } else if self.st.gemini {
            self.call_by_name();
            if let Some(s) = self.st.call.as_mut().filter(|_| !rest.is_empty()) {
                (s.greets, s.asks) = (false, Some(rest));
                self.later(Tick::CallForgotten, REQUEST);
            }
        } else {
            self.dictate();
        }
        self.listen_for_name();
    }
    /// Write it down, and show that this is done.
    pub fn note(&mut self, text: &str) -> bool {
        let ok = crate::brain::note(text);
        if ok {
            self.say(tr("Noted"), text);
        } else {
            self.say(tr("The note could not be saved"), tr("Is the file with the notes open in a program that locks it?"));
        }
        ok
    }
    pub fn open_notes(&mut self) {
        if !crate::brain::open_notes() {
            self.say(tr("There are no notes yet"), tr("Say: Hey Drift, note, and what you want to remember"));
        }
    }
    /// `false`: it cannot listen, because there is no microphone or somebody has it alone.
    pub fn woken(&mut self, called: bool) {
        if self.wake.is_none() {
            return;
        }
        if !called {
            (self.wake, self.st.wakes) = (None, false);
            self.dirty |= crate::views::topic::PILL;
            return self.later(Tick::Wake, AGAIN);
        }
        // Nobody can see what it does while the screen is locked, and it may be anybody.
        if util::locked() {
            return;
        }
        if self.st.gemini {
            self.call_by_name();
        } else {
            self.dictate();
        }
    }
}
