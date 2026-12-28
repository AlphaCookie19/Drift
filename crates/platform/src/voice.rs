//! Both ends of a call: the microphone without what the speakers play, and the speakers.
use crate::mic;
use std::cell::{Cell, UnsafeCell};
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::{E_POINTER, PROPERTYKEY};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::DxMediaObjects::*;
use windows::Win32::Media::MediaFoundation::{FORMAT_WaveFormatEx, MEDIATYPE_Audio, MEDIASUBTYPE_PCM};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

/// The part of Windows that takes the sound of the speakers out of that of the microphone (`CWMAudioAEC`).
const CLEANER: GUID = GUID::from_u128(0x745057c7_f353_4f2d_a7ee_58434477730e);
/// One microphone, with the echo taken out.
const MODE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x6f52c567_0360_4bd2_9617_ccbf1421c939), pid: 2 };
const ONE_MICROPHONE: i32 = 0;
const RATE: u32 = drift_core::live::IN;

fn format(rate: u32) -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 }
}

#[implement(IMediaBuffer)]
struct Bucket {
    // On an even address, because samples are read from it.
    b: UnsafeCell<Vec<i16>>,
    n: Cell<u32>,
}
impl IMediaBuffer_Impl for Bucket_Impl {
    fn SetLength(&self, n: u32) -> Result<()> {
        self.n.set(n);
        Ok(())
    }
    fn GetMaxLength(&self) -> Result<u32> {
        Ok(unsafe { &*self.b.get() }.len() as u32 * 2)
    }
    fn GetBufferAndLength(&self, b: *mut *mut u8, n: *mut u32) -> Result<()> {
        if b.is_null() && n.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            if !b.is_null() {
                *b = (*self.b.get()).as_mut_ptr() as _;
            }
            if !n.is_null() {
                *n = self.n.get();
            }
        }
        Ok(())
    }
}

/// `Ok(false)`: it began, and then nothing came.
fn cleaned(stop: &AtomicBool, each: &mut impl FnMut(&[i16])) -> Result<bool> {
    unsafe {
        let dmo: IMediaObject = CoCreateInstance(&CLEANER, None, CLSCTX_INPROC_SERVER)?;
        dmo.cast::<IPropertyStore>()?.SetValue(&MODE, &PROPVARIANT::from(ONE_MICROPHONE))?;
        let mut f = format(RATE);
        let t = DMO_MEDIA_TYPE {
            majortype: MEDIATYPE_Audio,
            subtype: MEDIASUBTYPE_PCM,
            bFixedSizeSamples: true.into(),
            lSampleSize: 2,
            formattype: FORMAT_WaveFormatEx,
            cbFormat: size_of::<WAVEFORMATEX>() as u32,
            pbFormat: &mut f as *mut _ as _,
            ..Default::default()
        };
        dmo.SetOutputType(0, Some(&t), 0)?;
        dmo.AllocateStreamingResources()?;
        let own = ComObject::new(Bucket { b: UnsafeCell::new(vec![0; RATE as usize / 2]), n: Cell::new(0) });
        let mut out = [DMO_OUTPUT_DATA_BUFFER { pBuffer: ManuallyDrop::new(Some(own.to_interface())), ..Default::default() }];
        let mut last = Instant::now();
        let mut done = Ok(true);
        while !stop.load(SeqCst) {
            own.n.set(0);
            out[0].dwStatus = 0;
            let mut status = 0;
            if let Err(e) = dmo.ProcessOutput(0, &mut out, &mut status) {
                done = Err(e);
                break;
            }
            let n = own.n.get() as usize / 2;
            if n > 0 {
                last = Instant::now();
                let b = &*own.b.get();
                each(&b[..n.min(b.len())]);
            } else if last.elapsed() > Duration::from_secs(3) {
                done = Ok(false);
                break;
            }
            if out[0].dwStatus & DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE.0 as u32 == 0 {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = dmo.FreeStreamingResources();
        ManuallyDrop::drop(&mut out[0].pBuffer);
        done
    }
}
/// Everything from the microphone until `stop`. Where Windows cannot take the echo out, nothing is heard while `speaks`.
/// Says how it went; `None`: the microphone cannot be used.
pub fn listen(stop: &AtomicBool, speaks: &AtomicBool, mut each: impl FnMut(&[i16])) -> Option<String> {
    let mut heard = false;
    let how = cleaned(stop, &mut |s: &[i16]| {
        heard = true;
        each(s);
    });
    if stop.load(SeqCst) {
        return Some("without echo".into());
    }
    let ok = mic::stream(stop, |s| {
        if !speaks.load(SeqCst) {
            each(s);
        }
        true
    });
    (ok || heard).then(|| format!("plain, because {how:?}"))
}

enum Cmd {
    Play(Vec<i16>),
    Hush,
}
/// What the other side says. Dropped, it is quiet.
pub struct Speaker {
    tx: Sender<Cmd>,
    /// Something is being said now.
    pub speaks: Arc<AtomicBool>,
}
struct Block {
    head: WAVEHDR,
    // The header points into it.
    _sound: Vec<i16>,
    silence: bool,
}
impl Speaker {
    pub fn new() -> Speaker {
        let (tx, rx) = channel();
        let speaks = Arc::new(AtomicBool::new(false));
        let on = speaks.clone();
        crate::util::thread("speaker", move || unsafe {
            let mut h = HWAVEOUT::default();
            let f = format(drift_core::live::OUT);
            if waveOutOpen(Some(&mut h), WAVE_MAPPER, &f, None, None, CALLBACK_NULL) != 0 {
                return;
            }
            let size = size_of::<WAVEHDR>() as u32;
            let mut queue: VecDeque<Box<Block>> = VecDeque::new();
            let add = |queue: &mut VecDeque<Box<Block>>, mut sound: Vec<i16>, silence: bool| {
                let head = WAVEHDR { lpData: PSTR(sound.as_mut_ptr() as _), dwBufferLength: sound.len() as u32 * 2, ..Default::default() };
                let mut b = Box::new(Block { head, _sound: sound, silence });
                if waveOutPrepareHeader(h, &mut b.head, size) == 0 && waveOutWrite(h, &mut b.head, size) == 0 {
                    queue.push_back(b);
                }
            };
            loop {
                let next = rx.recv_timeout(Duration::from_millis(20));
                while queue.front().is_some_and(|b| std::ptr::read_volatile(&raw const b.head.dwFlags) & WHDR_DONE != 0) {
                    if let Some(mut b) = queue.pop_front() {
                        waveOutUnprepareHeader(h, &mut b.head, size);
                    }
                }
                match next {
                    Ok(Cmd::Play(s)) if !s.is_empty() => add(&mut queue, s, false),
                    Ok(Cmd::Play(_)) | Err(RecvTimeoutError::Timeout) => {}
                    Ok(Cmd::Hush) => {
                        waveOutReset(h);
                        for mut b in queue.drain(..) {
                            waveOutUnprepareHeader(h, &mut b.head, size);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                // The echo is found by comparing, so something always plays, even if it is nothing.
                while queue.len() < 3 {
                    let n = queue.len();
                    add(&mut queue, vec![0; drift_core::live::OUT as usize / 25], true);
                    if queue.len() == n {
                        break;
                    }
                }
                on.store(queue.iter().any(|b| !b.silence), SeqCst);
            }
            waveOutReset(h);
            for mut b in queue.drain(..) {
                waveOutUnprepareHeader(h, &mut b.head, size);
            }
            waveOutClose(h);
            on.store(false, SeqCst);
        });
        Speaker { tx, speaks }
    }
    pub fn play(&self, s: Vec<i16>) {
        let _ = self.tx.send(Cmd::Play(s));
    }
    /// Not another word.
    pub fn hush(&self) {
        let _ = self.tx.send(Cmd::Hush);
    }
}
impl Default for Speaker {
    fn default() -> Self {
        Speaker::new()
    }
}
