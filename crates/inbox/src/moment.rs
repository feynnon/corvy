//! Moments on the clock that stands still while the Mac sleeps. All of Corvy's
//! programs read the same one, so what one of them wrote down means the same to the
//! next. It begins anew when the Mac is started.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    /// Which start of the Mac.
    boot: u64,
    /// In nanoseconds since then.
    up: u64,
}

impl Moment {
    /// In a test's world no two are the same (turns.rs).
    pub fn now() -> Moment {
        #[cfg(test)]
        if let Some(up) = crate::turns::awake(true) {
            return Moment { boot: 0, up: up.as_nanos() as u64 };
        }
        Moment { boot: boot(), up: up() }
    }

    /// For how long the Mac has been awake since. From before it was started,
    /// nobody knows: longer than anything.
    pub fn elapsed(&self) -> Duration {
        #[cfg(test)]
        if let Some(up) = crate::turns::awake(false) {
            return Duration::from_nanos((up.as_nanos() as u64).saturating_sub(self.up));
        }
        if self.boot == boot() { Duration::from_nanos(up().saturating_sub(self.up)) } else { Duration::MAX }
    }
}

fn up() -> u64 {
    #[cfg(target_os = "macos")]
    const CLOCK: libc::clockid_t = libc::CLOCK_UPTIME_RAW;
    #[cfg(not(target_os = "macos"))]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: it writes one timespec, into `now`.
    unsafe { libc::clock_gettime(CLOCK, &mut now) };
    now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64
}

/// The name macOS gives each start, made short.
fn boot() -> u64 {
    static BOOT: OnceLock<u64> = OnceLock::new();
    *BOOT.get_or_init(|| {
        let name = name_of_boot();
        name.bytes().filter_map(|b| (b as char).to_digit(16)).take(15).fold(0, |all, digit| all << 4 | u64::from(digit))
    })
}

#[cfg(target_os = "macos")]
fn name_of_boot() -> String {
    let (mut name, mut size) = ([0u8; 64], 64);
    // SAFETY: at most `size` bytes are written, into `name`.
    unsafe { libc::sysctlbyname(c"kern.bootsessionuuid".as_ptr(), name.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
    String::from_utf8_lossy(&name[..size.min(64)]).into_owned()
}

#[cfg(not(target_os = "macos"))]
fn name_of_boot() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_means_the_same_to_every_program() {
        let before = Moment::now();
        assert!(before.boot > 0 && before.boot < 1 << 60);
        std::thread::sleep(Duration::from_millis(5));
        let read: Moment = serde_json::from_str(&serde_json::to_string(&before).unwrap()).unwrap();
        assert!(read == before && (5..5000).contains(&read.elapsed().as_millis()));
        assert_eq!(Moment { boot: 1, ..before }.elapsed(), Duration::MAX, "the Mac was started anew");
    }
}
