//! Waits for “Hey Drift”. A small model on this computer does that, in a process of its own with little priority. What it
//! hears is compared and forgotten: nothing is written down and nothing leaves the computer.
use crate::app::{App, Tick};
use crate::hear::{able, get_model, Dictate, Ears};
use crate::jobs::{Link, Msg};
use drift_core::hearing::{called, window, Pieces, WAKE};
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
            for _ in BufReader::new(from).lines().map_while(Result::ok) {
                if !stop.load(SeqCst) {
                    link.send(Msg::Woken(true));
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
        s.full(p, &sound).is_ok() && called(&(0..s.full_n_segments()).filter_map(|i| s.get_segment(i)?.to_str_lossy().ok().map(|t| t.into_owned())).collect::<String>())
    };
    let mut pieces = Pieces::default();
    mic::stream(&AtomicBool::new(false), |part| {
        let yes = pieces.add(part).is_some_and(|p| heard(&p));
        !yes || writeln!(std::io::stdout(), "yes").and_then(|_| std::io::stdout().flush()).is_ok()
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
