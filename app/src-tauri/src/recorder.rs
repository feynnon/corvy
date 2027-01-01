//! Records from the microphone into a file. One recording at a time, on a thread
//! of its own, which tells the window every 50 ms how long and how loud it is
//! (event `recording`), and asks itself just as often whether it is still wanted.
//! Nothing listens unless the user pressed the button, and macOS shows its orange
//! dot meanwhile.
//!
//! LOCAL_INBOX_MICROPHONE: a sound file that is "heard" instead, for tests;
//! `denied` is a microphone Corvy may not use.

use inbox::says::because;
use inbox::sound;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

struct Live {
    id: String,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

/// What is listened to.
#[derive(Debug, PartialEq)]
pub enum Source {
    Microphone,
    /// A sound file in its place.
    File(OsString),
}

impl Source {
    pub fn now() -> Result<Source, String> {
        Source::of(std::env::var_os("LOCAL_INBOX_MICROPHONE"), crate::outbox::tested())
    }

    /// A test presses buttons by itself, and anyone with a shell can start one: it
    /// never gets the microphone the user allowed Corvy, nor is macOS asked for it.
    fn of(file: Option<OsString>, tested: bool) -> Result<Source, String> {
        match file {
            Some(file) => Ok(Source::File(file)),
            None if tested => Err("A test hears only a sound file.".into()),
            None => Ok(Source::Microphone),
        }
    }

    /// Whether Corvy may use it. The first time, macOS asks the user, and this
    /// waits for the answer.
    pub fn allowed(&self) -> bool {
        match self {
            Source::Microphone => os::allowed(),
            Source::File(file) => file != "denied",
        }
    }

    fn listen(&self, to: &Path) -> anyhow::Result<Box<dyn Microphone>> {
        match self {
            Source::Microphone => os::start(to),
            Source::File(file) => Ok(Box::new(Played::start(Path::new(file), to)?)),
        }
    }
}

/// Whether the user's screen is locked, or somebody else has it.
pub fn screen_locked() -> bool {
    os::screen_locked()
}

/// Starts to record into `file`, for so many seconds at most, as long as it is
/// `wanted`. If it ends by itself, `tell` hears so, and `why`.
pub fn start(source: Source, id: &str, file: &Path, longest: u32, wanted: impl Fn() -> bool + Send + 'static, tell: impl Fn(Value) + Send + 'static) -> Result<(), String> {
    let mut live = LIVE.lock().unwrap_or_else(|broken| broken.into_inner());
    // Called off meanwhile: then the one that is running stays.
    if !wanted() {
        return Err(NOT_WANTED.into());
    }
    end(live.take());
    let stop = Arc::new(AtomicBool::new(false));
    // The recorder stays on one thread; how its start went comes back from it.
    let (started, start) = std::sync::mpsc::channel();
    let thread = std::thread::spawn({
        let (id, file, stop) = (id.to_string(), file.to_path_buf(), stop.clone());
        move || {
            if !wanted() {
                let _ = started.send(Err(NOT_WANTED.into()));
                return;
            }
            let mic = match source.listen(&file) {
                Ok(m) => m,
                Err(e) => {
                    let _ = started.send(Err(because("microphone-failed", format!("{e:#}"))));
                    return;
                }
            };
            let _ = started.send(Ok(()));
            let goes_on = || !stop.load(Ordering::Relaxed) && wanted();
            let awake = os::Awake::begin(AWAKE, AWAKE_FOR);
            let why = listen(&*mic, longest, goes_on, asleep, |seconds, level| tell(json!({ "id": id, "seconds": seconds, "level": level })));
            drop(awake); // first: macOS may hang with the microphone
            drop(mic);
            if !stop.load(Ordering::Relaxed) {
                tell(json!({ "id": id, "ended": true, "why": why }));
            }
        }
    });
    start.recv().unwrap_or_else(|_| Err("microphone-failed".into()))?;
    *live = Some(Live { id: id.into(), stop, thread });
    Ok(())
}

/// While you speak you touch nothing. The screen would go dark, be locked, and end the
/// recording. After this long it may: one that was forgotten doesn't keep it open.
const AWAKE_FOR: Duration = Duration::from_secs(600);
const AWAKE: &str = "Corvy is recording what you say";

pub const NOT_WANTED: &str = "not-wanted";

/// Until it isn't to go on, or can't. Says why if nobody wanted it to end: `long`,
/// `slept`, `locked`, `gone` if the microphone gives nothing any more, `silent` if
/// it never gave anything.
fn listen(mic: &dyn Microphone, longest: u32, goes_on: impl Fn() -> bool, asleep: impl Fn() -> Duration, tell: impl Fn(f64, u32)) -> Option<&'static str> {
    let (began, slept) = (Instant::now(), asleep());
    let mut time = Time { last: 0.0, moved: began, ever: false };
    for round in 0u32.. {
        if !goes_on() {
            break;
        }
        // Nobody sees then that Corvy listens. macOS is asked once a second.
        if round % 20 == 0 && mic.locked() {
            return Some("locked");
        }
        if asleep().saturating_sub(slept) > Duration::from_secs(1) {
            return Some("slept");
        }
        let Some(level) = mic.level() else { return Some("gone") };
        if let Some(why) = time.over(mic.at(), Instant::now()) {
            return Some(why);
        }
        let seconds = began.elapsed().as_secs_f64();
        if seconds >= longest.into() {
            return Some("long");
        }
        tell(seconds, level);
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// The time of a microphone. One that was unplugged, or never works, may not say so:
/// then only its time stands still.
struct Time {
    last: f64,
    moved: Instant,
    ever: bool,
}

impl Time {
    /// Why it is over with it, if it is. Its time may also begin anew, when macOS
    /// goes over to another microphone; and until one begins it may take a while.
    fn over(&mut self, at: f64, now: Instant) -> Option<&'static str> {
        if at != self.last {
            *self = Time { last: at, moved: now, ever: true };
        }
        let patience = Duration::from_secs(if self.last > 0.0 { 3 } else { 10 });
        (now.duration_since(self.moved) > patience).then_some(if self.ever { "gone" } else { "silent" })
    }
}

/// For how long this Mac has slept since it was switched on. `Instant` stands
/// still meanwhile, so the two clocks of macOS are compared.
fn asleep() -> Duration {
    #[cfg(target_os = "macos")]
    {
        let clock = |which| {
            let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            // SAFETY: `t` is there for the call, which only writes it.
            unsafe { libc::clock_gettime(which, &mut t) };
            Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
        };
        clock(libc::CLOCK_MONOTONIC_RAW).saturating_sub(clock(libc::CLOCK_UPTIME_RAW))
    }
    #[cfg(not(target_os = "macos"))]
    Duration::ZERO
}

/// Stops what is being recorded, if anything is. Its file is whole then.
pub fn stop() {
    end(LIVE.lock().unwrap_or_else(|broken| broken.into_inner()).take());
}

/// As Corvy ends. If macOS hangs with the microphone, that isn't waited for: the
/// next start puts the file right (voice.rs).
pub fn leave() {
    let (done, stopped) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        stop();
        let _ = done.send(());
    });
    let _ = stopped.recv_timeout(Duration::from_secs(2));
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

/// Dropping it ends the recording and completes the file.
trait Microphone {
    /// How loud it is now, 0 to 100; None if it has stopped by itself.
    fn level(&self) -> Option<u32>;
    /// How much it has heard so far, in seconds.
    fn at(&self) -> f64;
    /// Whether the screen is locked. A sound file doesn't mind.
    fn locked(&self) -> bool {
        false
    }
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

    fn samples(&self) -> usize {
        (self.at() * sound::RATE as f64) as usize
    }
}

impl Microphone for Played {
    fn level(&self) -> Option<u32> {
        let part = self.samples.get(self.samples()..)?;
        let part = &part[..part.len().min(sound::RATE as usize / 20)];
        let mean = part.iter().map(|s| s * s).sum::<f32>() / part.len().max(1) as f32;
        Some(sound::loudness(10.0 * mean.max(1e-9).log10()))
    }

    fn at(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }
}

impl Drop for Played {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.to, sound::wav(&self.samples[..self.samples().min(self.samples.len())]));
    }
}

/// The Mac is locked, or another user has the screen; also if macOS doesn't say.
#[cfg(target_os = "macos")]
pub fn nobody_at_the_screen() -> bool {
    os::session().is_none_or(os::locked)
}

#[cfg(target_os = "macos")]
mod os {
    use super::Microphone;
    use anyhow::{anyhow, bail, Context, Result};
    use inbox::sound;
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::AnyThread;
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    use objc2_avf_audio::{AVAudioRecorder, AVFormatIDKey, AVLinearPCMBitDepthKey, AVNumberOfChannelsKey, AVSampleRateKey};
    use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString, NSURL};
    use std::path::Path;
    use std::ptr::NonNull;
    use std::time::Duration;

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

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        /// None without a screen, as over ssh.
        fn CGSessionCopyCurrentDictionary() -> Option<NonNull<Session>>;
    }

    type Session = NSDictionary<NSString, AnyObject>;

    /// What macOS says of this user's session.
    pub(super) fn session() -> Option<Retained<Session>> {
        // SAFETY: a CFDictionary is an NSDictionary, and this one is ours to release.
        unsafe { CGSessionCopyCurrentDictionary().and_then(|s| Retained::from_raw(s.as_ptr())) }
    }

    pub(super) fn screen_locked() -> bool {
        session().is_some_and(locked)
    }

    /// Locked, or another user has the screen.
    pub(super) fn locked(session: Retained<Session>) -> bool {
        autoreleasepool(|_| {
            let says = |key: &NSString| session.objectForKey(key).and_then(|v| Some(v.downcast_ref::<NSNumber>()?.boolValue()));
            says(ns_string!("CGSSessionScreenIsLocked")) == Some(true) || says(ns_string!("kCGSSessionOnConsoleKey")) == Some(false)
        })
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithDescription(kind: &NSString, name: &NSString, details: Option<&NSString>, reason: Option<&NSString>, bundle: Option<&NSString>, seconds: f64, then: &NSString, id: &mut u32) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    /// The screen doesn't go dark by itself until this is dropped, or for so long at
    /// most: macOS sees to that, also if Corvy hangs or is killed. `pmset -g assertions`
    /// shows it by its name. Without it a recording works, too.
    pub struct Awake(Option<u32>);

    impl Awake {
        pub fn begin(name: &str, longest: Duration) -> Awake {
            let (kind, then) = (ns_string!("PreventUserIdleDisplaySleep"), ns_string!("TimeoutActionRelease"));
            let mut id = 0;
            // SAFETY: an NSString is a CFString, and all are there for the call.
            let failed = unsafe { IOPMAssertionCreateWithDescription(kind, &NSString::from_str(name), None, None, None, longest.as_secs_f64(), then, &mut id) };
            Awake((failed == 0).then_some(id))
        }
    }

    impl Drop for Awake {
        fn drop(&mut self) {
            // SAFETY: ours, and given back once. macOS doesn't mind if its time was over.
            self.0.into_iter().for_each(|id| unsafe { IOPMAssertionRelease(id); });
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

        fn at(&self) -> f64 {
            // SAFETY: only this thread has the recorder.
            unsafe { self.0.currentTime() }
        }

        fn locked(&self) -> bool {
            screen_locked()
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
    pub(super) fn screen_locked() -> bool {
        false
    }
    pub struct Awake;
    impl Awake {
        pub fn begin(_: &str, _: std::time::Duration) -> Awake {
            Awake
        }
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

    /// Three seconds of sound, as a microphone.
    fn speaking(dir: &Path) -> Source {
        let from = dir.join("from.wav");
        std::fs::write(&from, sound::wav(&vec![0.5; sound::RATE as usize * 3])).unwrap();
        Source::File(from.into())
    }

    #[test]
    fn a_test_never_gets_the_real_microphone() {
        assert!(Source::of(None, true).is_err(), "and macOS isn't asked for it");
        assert_eq!(Source::of(None, false), Ok(Source::Microphone));
        assert_eq!(Source::of(Some("a.wav".into()), true), Ok(Source::File("a.wav".into())));
        assert!(!Source::File("denied".into()).allowed());
    }

    /// How often this program keeps the screen on under that name, as macOS sees it.
    fn awake(name: &str) -> usize {
        let all = std::process::Command::new("/usr/bin/pmset").args(["-g", "assertions"]).output().unwrap().stdout;
        let mine = format!("pid {}(", std::process::id());
        String::from_utf8_lossy(&all).lines().filter(|l| l.contains(&mine) && l.contains(" PreventUserIdleDisplaySleep ") && l.contains(name)).count()
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_forgotten_recording_does_not_keep_the_screen_on() {
        const NAME: &str = "Corvy is being tested";
        let mine = os::Awake::begin(NAME, Duration::from_secs(1));
        assert_eq!(awake(NAME), 1);
        let began = Instant::now();
        while awake(NAME) > 0 {
            assert!(began.elapsed() < Duration::from_secs(20), "macOS ends it");
            std::thread::sleep(Duration::from_millis(200));
        }
        drop(mine);
        assert!(AWAKE_FOR <= Duration::from_secs(600));
    }

    /// LIVE is one for all, so this is one test.
    #[test]
    fn it_listens_only_as_long_as_it_is_wanted() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("to.wav");
        let start = |id: &str, longest: u32, wanted: &Arc<AtomicBool>| {
            let (said, heard) = std::sync::mpsc::channel();
            let wanted = wanted.clone();
            start(speaking(dir.path()), id, &to, longest, move || wanted.load(Ordering::Relaxed), move |what| drop(said.send(what))).map(|()| heard)
        };
        let ended = |heard: &std::sync::mpsc::Receiver<Value>| loop {
            let what = heard.recv_timeout(Duration::from_secs(5)).expect("it says that it ended");
            if what["ended"] == true {
                return what;
            }
        };
        // Closed, or called off, before it began.
        let wanted = Arc::new(AtomicBool::new(false));
        assert_eq!(start("v1", 60, &wanted).unwrap_err(), NOT_WANTED);
        assert!(!to.exists() && LIVE.lock().unwrap().is_none(), "nothing listened");
        // And while it listens: nobody has to stop it, and what was heard is whole.
        wanted.store(true, Ordering::Relaxed);
        let heard = start("v2", 60, &wanted).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(awake(AWAKE), 1, "the screen stays on meanwhile");
        wanted.store(false, Ordering::Relaxed);
        assert_eq!(ended(&heard), json!({ "id": "v2", "ended": true, "why": null }));
        assert_eq!(awake(AWAKE), 0, "and no longer");
        assert!(sound::measure(&to).unwrap().0 > 0.2);
        // The longest there can be, and a microphone that is gone.
        wanted.store(true, Ordering::Relaxed);
        assert_eq!(ended(&start("v3", 1, &wanted).unwrap())["why"], "long");
        assert_eq!(ended(&start("v4", 60, &wanted).unwrap())["why"], "gone");
        assert_eq!(awake(AWAKE), 0);
        // Stopped, it says nothing: whoever stopped it knows.
        let heard = start("v5", 60, &wanted).unwrap();
        stop_only("v4");
        assert!(LIVE.lock().unwrap().is_some(), "that is another one");
        // One that was called off before it began doesn't end it either.
        let off = Arc::new(AtomicBool::new(false));
        assert_eq!(start("v6", 60, &off).unwrap_err(), NOT_WANTED);
        assert!(LIVE.lock().unwrap().as_ref().is_some_and(|live| live.id == "v5"), "it goes on");
        stop_only("v5");
        assert!(LIVE.lock().unwrap().is_none() && heard.iter().all(|what| what["ended"].is_null()));
        assert_eq!(awake(AWAKE), 0);

        // Corvy ends: what was heard is whole, ...
        let heard = start("v7", 60, &wanted).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        leave();
        assert!(heard.iter().count() > 0 && sound::measure(&to).unwrap().0 > 0.2);
        // ... but it doesn't wait for ever if macOS hangs with the microphone, as it stops
        let quick = || {
            let began = Instant::now();
            leave();
            began.elapsed() < Duration::from_secs(4)
        };
        let (go, hangs) = std::sync::mpsc::channel::<()>();
        *LIVE.lock().unwrap() = Some(Live { id: "v8".into(), stop: Default::default(), thread: std::thread::spawn(move || hangs.recv().unwrap()) });
        assert!(quick());
        go.send(()).unwrap();
        // or as it starts: who starts one holds this.
        let starting = LIVE.lock().unwrap();
        assert!(starting.is_none() && quick());
    }

    /// Goes on for ever, but its time stands still after `until` seconds, and the
    /// screen is locked after `seen` more looks.
    struct Unplugged {
        began: Instant,
        until: f64,
        seen: std::cell::Cell<u32>,
    }

    impl Microphone for Unplugged {
        fn level(&self) -> Option<u32> {
            Some(0)
        }

        fn at(&self) -> f64 {
            self.began.elapsed().as_secs_f64().min(self.until)
        }

        fn locked(&self) -> bool {
            self.seen.replace(self.seen.get().saturating_sub(1)) == 0
        }
    }

    #[test]
    fn sleep_a_locked_screen_and_a_microphone_that_only_seems_to_go_on_end_it() {
        let mic = |until| Unplugged { began: Instant::now(), until, seen: 1000.into() };
        let began = Instant::now();
        assert_eq!(listen(&mic(0.2), 60, || true, asleep, |_, _| {}), Some("gone"));
        assert!((3.0..6.0).contains(&began.elapsed().as_secs_f64()));
        // The Mac sleeps for an hour after the first moment.
        let looked = std::cell::Cell::new(0);
        let sleeps = || { looked.set(looked.get() + 1); Duration::from_secs(if looked.get() > 4 { 3600 } else { 0 }) };
        let began = Instant::now();
        assert_eq!(listen(&mic(60.0), 60, || true, sleeps, |_, _| {}), Some("slept"));
        assert!(began.elapsed() < Duration::from_secs(2));
        assert!(asleep().abs_diff(asleep()) < Duration::from_millis(1), "awake, that stays as it is");
        // The screen is locked after a second.
        let (began, mic) = (Instant::now(), Unplugged { seen: 1.into(), ..mic(60.0) });
        assert_eq!(listen(&mic, 60, || true, asleep, |_, _| {}), Some("locked"));
        assert!((0.9..4.0).contains(&began.elapsed().as_secs_f64()));
    }

    #[test]
    fn the_time_of_a_microphone_says_whether_it_works() {
        let began = Instant::now();
        // What it says at which second.
        let over = |says: &[(u64, f64)]| {
            let mut time = Time { last: 0.0, moved: began, ever: false };
            says.iter().find_map(|(second, at)| Some((*second, time.over(*at, began + Duration::from_secs(*second))?)))
        };
        assert_eq!(over(&[(1, 1.0), (2, 2.0), (4, 2.0), (6, 2.0)]), Some((6, "gone")));
        assert_eq!(over(&[(1, 0.0), (9, 0.0), (11, 0.0)]), Some((11, "silent")), "it never gave anything");
        assert_eq!(over(&[(9, 0.0), (10, 0.5), (12, 2.5)]), None, "one that takes long to begin");
        // macOS goes over to another one, whose time begins anew.
        assert_eq!(over(&[(5, 5.0), (6, 0.0), (10, 0.0), (12, 1.0), (14, 3.0)]), None);
        assert_eq!(over(&[(5, 5.0), (7, 0.5), (9, 2.5), (11, 4.5)]), None);
        assert_eq!(over(&[(5, 5.0), (6, 0.0), (17, 0.0)]), Some((17, "gone")));
    }

    /// Whoever runs this may have the screen locked or none at all, so only that
    /// macOS is understood.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_locked_screen_is_known() {
        use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString};
        let session = |key: &NSString, yes: bool| NSDictionary::from_retained_objects(&[key], &[NSNumber::new_bool(yes).into_super().into_super().into()]);
        assert!(os::locked(session(ns_string!("CGSSessionScreenIsLocked"), true)));
        assert!(!os::locked(session(ns_string!("CGSSessionScreenIsLocked"), false)));
        assert!(os::locked(session(ns_string!("kCGSSessionOnConsoleKey"), false)), "another user has the screen");
        assert!(!os::locked(session(ns_string!("kCGSSessionOnConsoleKey"), true)));
        if let Some(mine) = os::session() {
            assert!(mine.objectForKey(ns_string!("kCGSSessionOnConsoleKey")).is_some());
        }
    }

    /// Without listening: macOS takes the format, and no one is asked anything.
    #[test]
    #[cfg(target_os = "macos")]
    fn macos_records_in_our_format() {
        let dir = tempfile::tempdir().unwrap();
        os::recorder(&dir.path().join("a.wav")).unwrap();
    }
}
