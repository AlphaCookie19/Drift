//! From speech to text on this computer. The model runs in a process of its own that ends right after, so it neither
//! takes the bar down with it nor stays in memory.
use crate::jobs::{Link, Msg};
use drift_core::hearing::{self, clean, hint, silent, threads, window, FILE, MODEL, SIZE, SUM};
use drift_core::i18n::tr;
use drift_platform::util::{data_dir, sha256, thread};
use drift_platform::{mic, web};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Whether there is something to hear with.
#[derive(Clone, Debug, PartialEq)]
pub enum Ears {
    Missing,
    /// 0–1.
    Fetching(f32),
    Ready,
    Failed(String),
}
/// Where dictating has got to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dictate {
    Off,
    On,
    Writing,
}

fn model() -> PathBuf {
    data_dir().join("voice").join(FILE)
}
pub fn able() -> bool {
    is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c") && is_x86_feature_detected!("bmi2")
}
pub fn ears() -> Ears {
    if !able() {
        Ears::Failed(tr("The processor of this computer is too old for this").into())
    } else if std::fs::metadata(model()).is_ok_and(|m| m.len() == SIZE) {
        Ears::Ready
    } else {
        Ears::Missing
    }
}
/// Fetch a model, see that it is the right one, and put it in its place.
pub fn get_model(m: &hearing::Model, at: &std::path::Path, so_far: impl FnMut(usize)) -> Result<(), String> {
    let b = web::fetch(m.from, m.size as usize, so_far).map_err(|e| e.message())?;
    if b.len() as u64 != m.size || sha256(&b) != m.sum {
        return Err(tr("What arrived is not what was published").into());
    }
    std::fs::create_dir_all(at.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
    let part = at.with_extension("part");
    std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, at)).map_err(|e| e.to_string())
}
/// Called only when the user asks for it.
pub fn fetch(link: &Link) {
    let link = link.clone();
    thread("voice-model", move || {
        let mut told = 0;
        let done = get_model(&hearing::Model { from: MODEL, size: SIZE, sum: SUM, file: FILE, hint: "" }, &model(), |n| {
            let p = n as u64 * 100 / SIZE;
            if p > told {
                told = p;
                link.send(Msg::Ears(Ears::Fetching(p as f32 / 100.0)));
            }
        });
        link.send(Msg::Ears(done.map_or_else(Ears::Failed, |_| ears())));
    });
}

/// One dictation. Dropped, it never happened.
pub struct Take {
    pub id: u32,
    stop: Arc<AtomicBool>,
    gone: Arc<AtomicBool>,
}
impl Take {
    pub fn new(link: &Link, apps: Vec<String>) -> Take {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let t = Take { id: NEXT.fetch_add(1, SeqCst), stop: Default::default(), gone: Default::default() };
        let (id, stop, gone, link) = (t.id, t.stop.clone(), t.gone.clone(), link.clone());
        thread("dictate", move || {
            let sound = mic::record(&stop);
            if gone.load(SeqCst) {
                return;
            }
            link.send(Msg::Recorded(id));
            link.send(Msg::Heard(
                id,
                match sound {
                    None => Err(tr("The microphone cannot be used. Look under Privacy, Microphone in the Windows settings.").into()),
                    Some(s) if silent(&s) => Ok(None),
                    Some(s) => write_down(&s, &hint(&apps), &gone),
                },
            ));
        });
        t
    }
    pub fn finish(&self) {
        self.stop.store(true, SeqCst);
    }
}
impl Drop for Take {
    fn drop(&mut self) {
        self.gone.store(true, SeqCst);
        self.stop.store(true, SeqCst);
    }
}

/// Write down what was said together with the name.
pub fn write(link: &Link, sound: Vec<i16>, apps: Vec<String>) {
    let link = link.clone();
    thread("called", move || {
        let text = write_down(&sound, &format!("{} {}", hearing::AFTER_HINT, hint(&apps)), &AtomicBool::new(false));
        link.send(Msg::CalledFor(text.ok().flatten()));
    });
}
fn write_down(sound: &[i16], hint: &str, gone: &AtomicBool) -> Result<Option<String>, String> {
    let fail = |e: std::io::Error| e.to_string();
    let mut c = Command::new(std::env::current_exe().map_err(fail)?);
    c.arg("--hear").arg(model()).arg(hint).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    let mut p = c.spawn().map_err(fail)?;
    let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
    // It reads everything before it writes anything, so neither waits for the other.
    if let Some(mut i) = p.stdin.take() {
        let _ = i.write_all(&bytes);
    }
    let until = Instant::now() + Duration::from_secs(90);
    let done = loop {
        match p.try_wait().map_err(fail)? {
            Some(s) => break s.success(),
            None if gone.load(SeqCst) || Instant::now() > until => {
                let _ = p.kill();
                let _ = p.wait();
                break false;
            }
            None => std::thread::sleep(Duration::from_millis(30)),
        }
    };
    let mut text = String::new();
    if let Some(mut o) = p.stdout.take() {
        let _ = o.read_to_string(&mut text);
    }
    if done {
        Ok(clean(&text))
    } else {
        Err(tr("That could not be written down").into())
    }
}

/// The process of its own: sound comes in, text goes out.
pub fn run(model: &str, hint: &str) -> bool {
    use whisper_rs::*;
    let mut b = vec![];
    if !able() || std::io::stdin().read_to_end(&mut b).is_err() {
        return false;
    }
    let sound: Vec<f32> = b.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect();
    let go = || -> Result<String, WhisperError> {
        let c = WhisperContext::new_with_params(model, WhisperContextParameters::default())?;
        let mut s = c.create_state()?;
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_n_threads(threads(std::thread::available_parallelism().map_or(2, |n| n.get())));
        p.set_language(Some("en"));
        p.set_initial_prompt(hint);
        p.set_audio_ctx(window(sound.len()));
        p.set_suppress_blank(true);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        s.full(p, &sound)?;
        Ok((0..s.full_n_segments()).filter_map(|i| s.get_segment(i)?.to_str_lossy().ok().map(|t| t.into_owned())).collect())
    };
    match go() {
        Ok(t) => std::io::stdout().write_all(t.as_bytes()).is_ok(),
        Err(_) => false,
    }
}
/// For the settings and the panel, in words.
pub fn size() -> String {
    format!("{} MB", hearing::SIZE / 1_000_000)
}
