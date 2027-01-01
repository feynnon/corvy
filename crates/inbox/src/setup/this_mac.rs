//! What setting up wants from this Mac: files that change, programs that run,
//! answers, and time. It all comes from here, so that tests can have a made-up Mac
//! (every_move/mac.rs).
#![cfg_attr(test, allow(dead_code, unused_imports))]

use crate::store::Store;
use anyhow::{Result, anyhow};
use serde_json::Value;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

pub use crate::matrix::{bridge_logout, bridge_whoami};
pub(crate) use crate::sender::at_the_bridge;
pub use crate::speech::forget_cache;
pub use std::os::unix::fs::OpenOptionsExt as Mode;
pub use std::process::Command;
pub use std::sync::Mutex;
pub use std::time::Instant;

pub mod fs {
    pub use std::fs::*;
    pub use std::os::unix::fs::symlink;
}

pub mod thread {
    pub use std::thread::{scope, sleep};
}

/// Seconds since 1970.
pub fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// The messages of a network that its bridge has, without having said what became of them.
pub fn on_its_way(index: &Path, network: &str, owner: &str) -> Result<Vec<String>> {
    Store::open_read(index)?.on_its_way(network, owner)
}

pub fn nobody_will_say(index: &Path, messages: &[String]) -> Result<()> {
    Store::open(index)?.nobody_will_say(messages)
}

/// Whether another program has this port.
pub fn is_taken(port: u16) -> bool {
    let here = (Ipv4Addr::LOCALHOST, port);
    TcpListener::bind(here).is_err() || TcpStream::connect(here).is_ok()
}

/// Whether something answers there, and is content.
pub fn answers(url: &str) -> bool {
    ureq::get(url).timeout(Duration::from_secs(5)).call().is_ok()
}

/// Whether the server took it, and its answer.
pub fn post(url: &str, body: Value) -> Result<(bool, Value)> {
    match ureq::post(url).timeout(Duration::from_secs(60)).send_json(body) {
        Ok(r) => Ok((true, r.into_json::<Value>()?)),
        Err(ureq::Error::Status(_, r)) => Ok((false, r.into_json().unwrap_or_default())),
        Err(e) => Err(anyhow!("the server doesn't answer: {e}")),
    }
}

#[cfg(target_os = "macos")]
pub fn trash(path: &Path) -> Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| anyhow!("{} could not be moved to the Trash: {}", path.display(), e.localizedDescription()))
}

#[cfg(not(target_os = "macos"))]
pub fn trash(path: &Path) -> Result<()> {
    anyhow::bail!("delete {} by hand", path.display())
}
