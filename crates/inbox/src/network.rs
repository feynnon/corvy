//! Whether loading something large would cost the user something: the connection is a
//! phone's, or one they told macOS to save data on.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// If nobody can tell, it isn't. A yes counts for a minute: the service asks every few
/// seconds. `LOCAL_INBOX_METERED`: for tests, 1 or 0, or a file with that in it.
pub fn metered() -> bool {
    static YES: Mutex<Option<Instant>> = Mutex::new(None);
    if let Ok(set) = std::env::var("LOCAL_INBOX_METERED") {
        return set == "1" || std::fs::read_to_string(set).is_ok_and(|now| now == "1");
    }
    let mut yes = YES.lock().unwrap_or_else(|broken| broken.into_inner());
    if yes.is_none_or(|at| at.elapsed() > Duration::from_secs(60)) {
        *yes = os::metered().unwrap_or(false).then(Instant::now);
    }
    yes.is_some()
}

#[cfg(target_os = "macos")]
mod os {
    use block2::{Block, RcBlock};
    use std::ffi::c_void;
    use std::time::Duration;

    #[link(name = "Network", kind = "framework")]
    unsafe extern "C" {
        fn nw_path_monitor_create() -> *mut c_void;
        fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: *mut c_void);
        fn nw_path_monitor_set_update_handler(monitor: *mut c_void, handler: &Block<dyn Fn(*mut c_void)>);
        fn nw_path_monitor_start(monitor: *mut c_void);
        fn nw_path_monitor_cancel(monitor: *mut c_void);
        fn nw_path_is_expensive(path: *mut c_void) -> bool;
        fn nw_path_is_constrained(path: *mut c_void) -> bool;
        fn nw_release(object: *mut c_void);
        fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *mut c_void;
    }

    /// None if macOS doesn't say.
    pub fn metered() -> Option<bool> {
        let (tell, told) = std::sync::mpsc::channel();
        let handler = RcBlock::new(move |path: *mut c_void| {
            // SAFETY: macOS hands over a path that is good for as long as this runs.
            let _ = tell.send(unsafe { nw_path_is_expensive(path) || nw_path_is_constrained(path) });
        });
        // SAFETY: the monitor is used before it is released, and keeps the handler, which
        // may run on any thread: a sender is made for that.
        unsafe {
            let monitor = nw_path_monitor_create();
            if monitor.is_null() {
                return None;
            }
            nw_path_monitor_set_queue(monitor, dispatch_get_global_queue(0, 0));
            nw_path_monitor_set_update_handler(monitor, &handler);
            nw_path_monitor_start(monitor);
            let answer = told.recv_timeout(Duration::from_secs(2)).ok();
            nw_path_monitor_cancel(monitor);
            nw_release(monitor);
            answer
        }
    }

    #[test]
    fn macos_says_what_kind_of_network_this_is() {
        assert!(metered().is_some());
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    pub fn metered() -> Option<bool> {
        None
    }
}
