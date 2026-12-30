//! Records from the microphone into a file. One recording at a time, on a thread
//! of its own, which tells the window every 50 ms how long and how loud it is
//! (event `recording`). Nothing listens unless the user pressed the button, and
//! macOS shows its orange dot meanwhile.
//!
//! LOCAL_INBOX_MICROPHONE: a sound file that is "heard" instead, for tests;
//! `denied` is a microphone Corvy may not use.

use inbox::sound;
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::Emitter;

struct Live {
    id: String,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn stand_in() -> Option<std::ffi::OsString> {
    std::env::var_os("LOCAL_INBOX_MICROPHONE")
}

/// Whether Corvy may use the microphone. The first time, macOS asks the user,
/// and this waits for the answer.
pub fn allowed() -> bool {
    stand_in().map_or_else(os::allowed, |f| f != "denied")
}

/// Starts to record into `file`, for so many seconds at most. If it ends by
/// itself, the event says so.
pub fn start(app: tauri::AppHandle, id: &str, file: &Path, longest: u32) -> Result<(), String> {
    let mut live = LIVE.lock().unwrap_or_else(|broken| broken.into_inner());
    end(live.take());
    let stop = Arc::new(AtomicBool::new(false));
    // The recorder stays on one thread; how its start went comes back from it.
    let (started, start) = std::sync::mpsc::channel();
    let thread = std::thread::spawn({
        let (id, file, stop) = (id.to_string(), file.to_path_buf(), stop.clone());
        move || {
            let mic: anyhow::Result<Box<dyn Microphone>> = match stand_in() {
                Some(f) => Played::start(Path::new(&f), &file).map(|p| Box::new(p) as _),
                None => os::start(&file),
            };
            let mic = match mic {
                Ok(m) => m,
                Err(e) => {
                    let _ = started.send(Err(format!("The microphone could not be used: {e:#}.")));
                    return;
                }
            };
            let _ = started.send(Ok(()));
            let began = Instant::now();
            while !stop.load(Ordering::Relaxed) && began.elapsed().as_secs() < longest.into() {
                // None: the microphone was unplugged, or the Mac went to sleep.
                let Some(level) = mic.level() else { break };
                let _ = app.emit("recording", json!({ "id": id, "seconds": began.elapsed().as_secs_f64(), "level": level }));
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(mic);
            if !stop.load(Ordering::Relaxed) {
                let _ = app.emit("recording", json!({ "id": id, "ended": true }));
            }
        }
    });
    start.recv().unwrap_or_else(|_| Err("The microphone could not be used.".into()))?;
    *live = Some(Live { id: id.into(), stop, thread });
    Ok(())
}

/// Stops what is being recorded, if anything is. Its file is whole then.
pub fn stop() {
    end(LIVE.lock().unwrap_or_else(|broken| broken.into_inner()).take());
}

/// Stops this one, if it is still being recorded; not one that came after it.
pub fn stop_only(id: &str) {
    end(LIVE.lock().unwrap_or_else(|broken| broken.into_inner()).take_if(|live| live.id == id));
}

fn end(live: Option<Live>) {
    if let Some(live) = live {
        live.stop.store(true, Ordering::Relaxed);
        let _ = live.thread.join();
    }
}

/// The window goes away: nothing listens where nobody sees it. What was recorded
/// waits in its chat.
pub fn out_of_sight(app: &tauri::AppHandle) {
    if LIVE.lock().is_ok_and(|live| live.is_some()) {
        let _ = app.emit("recording", json!({ "ended": true }));
        stop();
    }
}

/// Dropping it ends the recording and completes the file.
trait Microphone {
    /// How loud it is now, 0 to 100; None if it has stopped by itself.
    fn level(&self) -> Option<u32>;
}

/// A sound file in place of the microphone.
struct Played {
    samples: Vec<f32>,
    to: std::path::PathBuf,
    began: Instant,
}

impl Played {
    fn start(from: &Path, to: &Path) -> anyhow::Result<Played> {
        std::fs::write(to, [])?;
        Ok(Played { samples: sound::samples(from)?, to: to.into(), began: Instant::now() })
    }

    fn at(&self) -> usize {
        (self.began.elapsed().as_secs_f64() * sound::RATE as f64) as usize
    }
}

impl Microphone for Played {
    fn level(&self) -> Option<u32> {
        let part = self.samples.get(self.at()..)?;
        let part = &part[..part.len().min(sound::RATE as usize / 20)];
        let mean = part.iter().map(|s| s * s).sum::<f32>() / part.len().max(1) as f32;
        Some(sound::loudness(10.0 * mean.max(1e-9).log10()))
    }
}

impl Drop for Played {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.to, sound::wav(&self.samples[..self.at().min(self.samples.len())]));
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::Microphone;
    use anyhow::{anyhow, bail, Context, Result};
    use inbox::sound;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::AnyThread;
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    use objc2_avf_audio::{AVAudioRecorder, AVFormatIDKey, AVLinearPCMBitDepthKey, AVNumberOfChannelsKey, AVSampleRateKey};
    use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
    use std::path::Path;

    /// The question shows the text in Info.plist. Corvy.entitlements lets it be
    /// asked at all: without that, the answer is always no.
    pub fn allowed() -> bool {
        // SAFETY: plain calls into AVFoundation; both may come from any thread.
        unsafe {
            let Some(audio) = AVMediaTypeAudio else { return false };
            match AVCaptureDevice::authorizationStatusForMediaType(audio) {
                AVAuthorizationStatus::Authorized => true,
                AVAuthorizationStatus::NotDetermined => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let answer = block2::RcBlock::new(move |yes: Bool| {
                        let _ = tx.send(yes.as_bool());
                    });
                    AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answer);
                    rx.recv().unwrap_or(false)
                }
                _ => false,
            }
        }
    }

    struct Recorder(Retained<AVAudioRecorder>);

    /// Ready to record, but not listening yet.
    pub(super) fn recorder(file: &Path) -> Result<Retained<AVAudioRecorder>> {
        const LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
        let path = file.to_str().context("the folder's name isn't readable")?;
        // SAFETY: the keys are constants of the system and their values have
        // the types it documents for them.
        unsafe {
            let keys = [AVFormatIDKey, AVSampleRateKey, AVNumberOfChannelsKey, AVLinearPCMBitDepthKey];
            let keys: Vec<&NSString> = keys.into_iter().collect::<Option<_>>().context("this macOS can't record")?;
            let object = |n| -> Retained<AnyObject> { NSNumber::new_u32(n).into_super().into_super().into() };
            let values = [LINEAR_PCM, sound::RATE, 1, 16].map(object);
            let settings = NSDictionary::from_retained_objects(&keys, &values);
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            AVAudioRecorder::initWithURL_settings_error(AVAudioRecorder::alloc(), &url, &settings)
                .map_err(|e| anyhow!("{}", e.localizedDescription()))
        }
    }

    pub fn start(file: &Path) -> Result<Box<dyn Microphone>> {
        let r = recorder(file)?;
        // SAFETY: only this thread has the recorder.
        unsafe {
            r.setMeteringEnabled(true);
            if !r.record() {
                bail!("macOS didn't start the recording");
            }
        }
        Ok(Box::new(Recorder(r)))
    }

    impl Microphone for Recorder {
        fn level(&self) -> Option<u32> {
            // SAFETY: only this thread has the recorder.
            unsafe {
                self.0.updateMeters();
                self.0.isRecording().then(|| sound::loudness(self.0.averagePowerForChannel(0)))
            }
        }
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            // SAFETY: only this thread has the recorder.
            unsafe { self.0.stop() }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    pub fn allowed() -> bool {
        true
    }
    pub fn start(_: &std::path::Path) -> anyhow::Result<Box<dyn super::Microphone>> {
        anyhow::bail!("recording needs macOS")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_file_stands_in_for_the_microphone() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from.wav"), dir.path().join("to.wav"));
        std::fs::write(&from, sound::wav(&vec![0.5; sound::RATE as usize * 3])).unwrap();
        let mic = Played::start(&from, &to).unwrap();
        assert!(mic.level() > Some(80));
        std::thread::sleep(Duration::from_millis(300));
        drop(mic);
        let seconds = sound::measure(&to).unwrap().0;
        assert!((0.3..0.9).contains(&seconds), "{seconds}");
    }

    /// Without listening: macOS takes the format, and no one is asked anything.
    #[test]
    #[cfg(target_os = "macos")]
    fn macos_records_in_our_format() {
        let dir = tempfile::tempdir().unwrap();
        os::recorder(&dir.path().join("a.wav")).unwrap();
    }
}
