//! Records from the microphone, only while somebody dictates or is on a call. Nothing is written to the disk.
use drift_core::hearing::{LONGEST, RATE};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const PART: usize = RATE as usize / 10;

/// Everything until `stop`, at most `LONGEST`. `None`: there is no microphone, or Windows does not let us have it.
pub fn record(stop: &AtomicBool) -> Option<Vec<i16>> {
    let mut out: Vec<i16> = vec![];
    let ok = stream(stop, |part| {
        out.extend_from_slice(part);
        out.len() < LONGEST * RATE as usize
    });
    (ok && !out.is_empty()).then_some(out)
}
/// Hands over every tenth of a second until `stop`, or until `each` says that it is enough. `false`: it did not begin.
pub fn stream(stop: &AtomicBool, mut each: impl FnMut(&[i16]) -> bool) -> bool {
    unsafe {
        let Ok(event) = CreateEventW(None, false, false, None) else { return false };
        let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let mut h = HWAVEIN::default();
        // Windows converts from whatever the microphone delivers.
        if waveInOpen(Some(&mut h), WAVE_MAPPER, &f, Some(event.0 as usize), None, CALLBACK_EVENT) != 0 {
            let _ = CloseHandle(event);
            return false;
        }
        // They stay where they are until the device is closed.
        let mut sound = vec![vec![0i16; PART]; 8];
        let mut heads: Vec<WAVEHDR> = sound.iter_mut().map(|b| WAVEHDR { lpData: windows::core::PSTR(b.as_mut_ptr() as _), dwBufferLength: (PART * 2) as u32, ..Default::default() }).collect();
        let size = size_of::<WAVEHDR>() as u32;
        for d in &mut heads {
            waveInPrepareHeader(h, d, size);
            waveInAddBuffer(h, d, size);
        }
        let ok = waveInStart(h) == 0;
        let mut next = 0;
        let mut quiet = 0;
        let mut take = |heads: &mut Vec<WAVEHDR>, again: bool| {
            let (mut any, mut more) = (false, true);
            // They come back in the order they were given.
            for _ in 0..heads.len() {
                let d = &mut heads[next];
                // The driver changes it behind our back.
                if std::ptr::read_volatile(&raw const d.dwFlags) & WHDR_DONE == 0 {
                    break;
                }
                let n = std::ptr::read_volatile(&raw const d.dwBytesRecorded) as usize / 2;
                if n > 0 {
                    any = true;
                    more &= each(std::slice::from_raw_parts(d.lpData.0 as *const i16, n.min(PART)));
                }
                d.dwFlags &= !WHDR_DONE;
                d.dwBytesRecorded = 0;
                if again {
                    waveInAddBuffer(h, d, size);
                }
                next = (next + 1) % heads.len();
            }
            (any, more)
        };
        while ok && !stop.load(SeqCst) {
            WaitForSingleObject(event, 200);
            let (any, more) = take(&mut heads, true);
            quiet = if any { 0 } else { quiet + 1 };
            // Unplugged, or the time is up.
            if quiet > 15 || !more {
                break;
            }
        }
        // Gives back what is recorded so far.
        waveInReset(h);
        take(&mut heads, false);
        for d in &mut heads {
            waveInUnprepareHeader(h, d, size);
        }
        waveInClose(h);
        let _ = CloseHandle(event);
        ok
    }
}
