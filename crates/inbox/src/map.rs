//! Maps for the places in chats, from OpenFreeMap: OpenStreetMap's data, no
//! account. Only the window asks, and nobody once the user has turned `maps` off.
//!
//! The service must not learn a place, only its area. So whatever is looked at,
//! the same whole block of a fixed grid is loaded, in a fixed order: someone
//! who reads along at the other end knows an area that is 20 kilometres across
//! at the equator, 12 in the middle of Europe, 4 far in the north.
//! Nothing but numbers goes out, to this one address, and no redirect is
//! followed. The map stays on this Mac and is deleted when `maps` is turned
//! off, because it tells which areas were looked at.
//!
//! What comes back is data from others. It is stored as it came and only read
//! by the window (`app/ui/map.js`).

use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

use crate::config::{self, Settings};

const SERVER: &str = "https://tiles.openfreemap.org";
/// The nearest and the farthest zoom there are files of. Nearer than that, the
/// window draws the nearest larger.
const NEAR: u32 = 14;
const FAR: u32 = 6;
/// A block is this many of the nearest tiles wide, and the next one begins
/// `STEP` further on: so a place never lies at the edge of its block.
const WIDE: i64 = 12;
const STEP: i64 = 8;
/// What the service allows at once, how large a tile and all that comes in one
/// go may be, and how much stays on the disk.
const AT_ONCE: &str = "4";
const LARGEST: &str = "3000000";
const LARGEST_AREA: u64 = 50 << 20;
const KEPT: u64 = 300 << 20;
/// How long an area may take. What came until then stays, so the next try goes
/// on from there. Where nothing moves any more, curl gives up long before.
const PATIENCE: Duration = Duration::from_secs(120);
/// How often it is looked whether to go on loading.
const LOOK: Duration = Duration::from_millis(50);
/// Streets change: after that a tile is loaded again.
const FRESH: Duration = Duration::from_secs(365 * 24 * 3600);

/// One square of the map. At zoom z there are 2^z beside each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tile {
    z: u32,
    x: u32,
    y: u32,
}

impl Tile {
    pub fn new(z: u32, x: u32, y: u32) -> Option<Tile> {
        ((FAR..=NEAR).contains(&z) && x < 1 << z && y < 1 << z).then_some(Tile { z, x, y })
    }

    /// "14/8186/5448"
    pub fn parse(path: &str) -> Option<Tile> {
        let mut parts = path.split('/').map(|n| n.parse().ok());
        let tile = Tile::new(parts.next()??, parts.next()??, parts.next()??)?;
        parts.next().is_none().then_some(tile)
    }

    fn file(&self) -> String {
        format!("{}-{}-{}.pbf", self.z, self.x, self.y)
    }
}

/// The tiles to load for a place: always all of its block, so the list is the
/// same for every place in the middle of it. None: nowhere on the map.
fn block(lat: f64, long: f64) -> Option<Vec<Tile>> {
    // The map ends before the poles.
    if !(lat.abs() < 85.0 && long.abs() <= 180.0) {
        return None;
    }
    let all = f64::from(1u32 << NEAR);
    let x = (long + 180.0) / 360.0 * all;
    let y = (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * all;
    let first = |n: f64| (n as i64).div_euclid(STEP) * STEP - (WIDE - STEP) / 2;
    let (x, y) = (first(x), first(y));
    let mut tiles = vec![];
    for z in (FAR..=NEAR).rev() {
        let size = 1i64 << (NEAR - z);
        // Far away the block is less than a tile: then what is around it too.
        let range = |from: i64| match z {
            0..=11 => {
                let middle = (from + WIDE / 2).div_euclid(size);
                middle - 1..=middle + 1
            }
            _ => from.div_euclid(size)..=(from + WIDE - 1).div_euclid(size),
        };
        let across = 1i64 << z;
        for x in range(x) {
            // The map goes on round the world, but not over the poles.
            let x = x.rem_euclid(across) as u32;
            tiles.extend(range(y).filter_map(|y| Tile::new(z, x, y.try_into().ok()?)));
        }
    }
    Some(tiles)
}

/// The tiles on this Mac, and where they come from.
struct Maps<'a> {
    dir: PathBuf,
    server: &'a str,
    /// Whether the user has maps on. Asked again and again while one loads.
    on: &'a dyn Fn() -> bool,
    /// Corvy is quitting.
    leaving: &'a AtomicBool,
    patience: Duration,
}

static LEAVING: AtomicBool = AtomicBool::new(false);
/// One area after the other: the service wants few requests at once.
static ONE: Mutex<()> = Mutex::new(());

fn dir() -> PathBuf {
    config::data_dir().join("maps")
}

/// Makes sure that the map around a place is on this Mac. False: maps are off,
/// or were turned off meanwhile. Takes as long as the service does, so not on a
/// thread that others need.
pub fn load(lat: f64, long: f64) -> Result<bool> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    Maps { dir: dir(), server: SERVER, on: &|| Settings::load().maps, leaving: &LEAVING, patience: PATIENCE }.look(lat, long)
}

/// Corvy quits: nothing goes on loading without it.
pub fn stop() {
    LEAVING.store(true, Ordering::Relaxed);
    let until = Instant::now() + Duration::from_secs(1);
    while matches!(ONE.try_lock(), Err(TryLockError::WouldBlock)) && Instant::now() < until {
        std::thread::sleep(LOOK / 5);
    }
}

/// A tile that was loaded; empty where there is nothing, as at sea.
pub fn tile(t: Tile) -> Option<Vec<u8>> {
    Settings::load().maps.then(|| std::fs::read(dir().join(t.file())).ok())?
}

/// Deletes all maps.
pub fn forget() -> Result<()> {
    delete(&dir()).context("the maps on this Mac could not be deleted")
}

fn delete(dir: &Path) -> Result<()> {
    // Something may be on its way in, also from another Corvy. Whoever loads it
    // notices soon that maps are off.
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match std::fs::remove_dir_all(dir) {
            Err(e) if [ErrorKind::DirectoryNotEmpty, ErrorKind::NotFound].contains(&e.kind()) && dir.exists() && Instant::now() < until => std::thread::sleep(LOOK),
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => return Ok(()),
        }
    }
}

impl Maps<'_> {
    fn look(&self, lat: f64, long: f64) -> Result<bool> {
        if !(self.on)() {
            return Ok(false);
        }
        let done = self.load(lat, long);
        if (self.on)() {
            return done.map(|()| true);
        }
        // Turned off meanwhile. What came after they were deleted goes too.
        delete(&self.dir)?;
        Ok(false)
    }

    /// Why loading has to end now, if it has to.
    fn enough(&self, coming: &Path, until: Instant) -> Option<&'static str> {
        match () {
            _ if self.leaving.load(Ordering::Relaxed) => Some("Corvy is quitting"),
            _ if !(self.on)() => Some("maps were turned off"),
            _ if Instant::now() > until => Some("the map takes too long"),
            _ if size(coming) > LARGEST_AREA => Some("the map is larger than it can be"),
            _ => None,
        }
    }

    fn load(&self, lat: f64, long: f64) -> Result<()> {
        let tiles = block(lat, long).context("this place is not on the map")?;
        let there = |t: &Tile| {
            let age = std::fs::metadata(self.dir.join(t.file())).and_then(|m| m.modified()).map(|at| at.elapsed().unwrap_or_default());
            age.is_ok_and(|age| age < FRESH)
        };
        let missing: Vec<Tile> = tiles.into_iter().filter(|t| !there(t)).collect();
        if missing.is_empty() {
            return Ok(());
        }
        // Only the user may see which areas are here.
        make_private(&self.dir)?;
        let coming = self.dir.join("coming");
        let _ = std::fs::remove_dir_all(&coming);
        make_private(&coming)?;
        let done = self.fetch(&missing, &coming);
        let _ = std::fs::remove_dir_all(&coming);
        // Also what came of one that failed needs room.
        self.tidy().and(done)
    }

    fn fetch(&self, tiles: &[Tile], coming: &Path) -> Result<()> {
        let until = Instant::now() + self.patience;
        let version = self.version(coming, until)?;
        let wanted: Vec<(String, String)> =
            tiles.iter().map(|t| (format!("{}/planet/{version}/{}/{}/{}.pbf", self.server, t.z, t.x, t.y), t.file())).collect();
        // As they lie there, packed: the window unpacks them.
        let (answers, ended) = self.curl(coming, until, &wanted, &["--header", "Accept-Encoding: gzip"])?;
        let (mut came, mut size) = (0, 0);
        for (code, name) in &answers {
            let file = coming.join(name);
            match code {
                200 => size += std::fs::metadata(&file)?.len(),
                // Nothing is there. Remembered, or it is asked again.
                204 => std::fs::write(&file, "")?,
                _ => continue,
            }
            if size > LARGEST_AREA {
                break;
            }
            std::fs::rename(&file, self.dir.join(name))?;
            came += 1;
        }
        if let Some(why) = ended {
            bail!(why);
        }
        if came < wanted.len() {
            bail!("the map didn't arrive completely");
        }
        Ok(())
    }

    /// The service has a new map every week, each at its own address. Only the
    /// name of the newest is taken from the answer, never an address.
    fn version(&self, coming: &Path, until: Instant) -> Result<String> {
        let name = "planet.json";
        let (answers, ended) = self.curl(coming, until, &[(format!("{}/planet", self.server), name.into())], &[])?;
        if let Some(why) = ended {
            bail!(why);
        }
        if answers != [(200, name.to_string())] {
            bail!("the map service doesn't answer");
        }
        let about: Value = serde_json::from_slice(&std::fs::read(coming.join(name))?).context("the map service's answer is not valid")?;
        let version = about["tiles"][0].as_str().and_then(|t| t.strip_suffix("/{z}/{x}/{y}.pbf")).and_then(|t| t.rsplit('/').next());
        let plain = |v: &&str| (1..=60).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        Ok(version.filter(plain).context("the map service's answer is not valid")?.into())
    }

    /// Loads addresses into files. Returns how those were answered that came to
    /// their end, and why it stopped before the last one, if it had to. macOS's
    /// own curl does it: the parts of Corvy only speak to this Mac, without TLS.
    /// `wanted` has only what is put together here.
    fn curl(&self, dir: &Path, until: Instant, wanted: &[(String, String)], more: &[&str]) -> Result<(Vec<(u16, String)>, Option<&'static str>)> {
        if let Some(why) = self.enough(dir, until) {
            bail!(why);
        }
        let mut child = self.command().args(more).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
        let list: String = wanted.iter().map(|(url, file)| format!("url = \"{url}\"\noutput = \"{file}\"\n")).collect();
        let mut says = child.stderr.take().context("curl says nothing")?;
        let said = std::thread::spawn(move || {
            let mut said = vec![];
            let _ = says.read_to_end(&mut said);
            String::from_utf8_lossy(&said).into_owned()
        });
        let given = child.stdin.take().context("curl takes nothing")?.write_all(list.as_bytes());
        let ended = loop {
            if child.try_wait()?.is_some() {
                break None;
            }
            if let Some(why) = self.enough(dir, until) {
                child.kill()?;
                child.wait()?;
                break Some(why);
            }
            std::thread::sleep(LOOK);
        };
        given?;
        let said = said.join().unwrap_or_default();
        // "0 200 name": all of it came. Cut off, it says 200 as well, but not 0.
        let whole = |line: &str| {
            let (code, file) = line.strip_prefix("0 ")?.split_once(' ')?;
            Some((code.parse().ok()?, file.to_string()))
        };
        let ours = |file: &String| wanted.iter().any(|(_, name)| name == file);
        Ok((said.lines().filter_map(whole).filter(|(_, file)| ours(file)).collect(), ended))
    }

    fn command(&self) -> Command {
        let proto = if self.server.starts_with("https:") { "=https" } else { "=http" };
        let mut curl = Command::new("/usr/bin/curl");
        // First of all: no settings from a file. And none from outside.
        curl.args(["-q", "--silent", "--globoff", "--proto", proto, "--max-redirs", "0"])
            .args(["--connect-timeout", "10", "--max-time", "60", "--max-filesize", LARGEST])
            // Under 100 bytes a second for 15 seconds: nobody is there any more.
            .args(["--speed-limit", "100", "--speed-time", "15"])
            .args(["--parallel", "--parallel-max", AT_ONCE, "--fail-early"])
            // The service wants to know which program asks. Not whose it is.
            .args(["--user-agent", "Corvy"])
            // To where it is said at once, not when curl is done.
            .args(["--write-out", "%{stderr}%{exitcode} %{http_code} %{filename_effective}\n", "--config", "-"])
            .env_clear();
        curl
    }

    /// Deletes what was loaded first, until the rest has room.
    fn tidy(&self) -> Result<()> {
        let mut all = vec![];
        for file in std::fs::read_dir(&self.dir)? {
            let about = file?;
            let meta = about.metadata()?;
            if meta.is_file() {
                all.push((meta.modified()?, meta.len(), about.path()));
            }
        }
        let mut size: u64 = all.iter().map(|(_, len, _)| len).sum();
        all.sort();
        for (_, len, path) in all {
            if size <= KEPT {
                break;
            }
            std::fs::remove_file(path)?;
            size -= len;
        }
        Ok(())
    }
}

/// How much is in a folder.
fn size(dir: &Path) -> u64 {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files.filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum()
}

fn make_private(dir: &Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    Ok(std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;

    /// A made-up spot in the middle of the sea.
    const SPOT: (f64, f64) = (40.03, -30.02);
    const VERSION: &str = "20260101_000000_pt";

    /// How a request is answered: the code, other headers, the body.
    type Answer = (u16, String, Vec<u8>);

    /// A map service that keeps everything it is told.
    fn service(answer: impl Fn(&str, &str) -> Answer + Send + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", server.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(vec![]));
        let (log, here) = (heard.clone(), at.clone());
        std::thread::spawn(move || {
            for mut c in server.incoming().flatten() {
                let mut head = String::new();
                let mut lines = BufReader::new(c.try_clone().unwrap());
                while lines.read_line(&mut head).is_ok_and(|n| n > 2) {}
                let path = head.split(' ').nth(1).unwrap_or("").to_string();
                // Like the real one, it packs whatever is asked for packed.
                let packed = path == "/planet" && head.contains("gzip");
                log.lock().unwrap().push(head);
                let (code, more, body) = if packed { (200, String::new(), vec![0x1f, 0x8b]) } else { answer(&here, &path) };
                let long = if more.contains("Content-Length") { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
                let _ = write!(c, "HTTP/1.1 {code} x\r\n{more}{long}Connection: close\r\n\r\n");
                let _ = c.write_all(&body);
            }
        });
        (at, heard)
    }

    fn newest(here: &str) -> Answer {
        (200, String::new(), format!(r#"{{"tiles":["{here}/planet/{VERSION}/{{z}}/{{x}}/{{y}}.pbf"]}}"#).into())
    }

    fn as_usual(here: &str, path: &str) -> Answer {
        if path == "/planet" { newest(here) } else { (200, String::new(), path.into()) }
    }

    /// Maps are on and stay on.
    fn maps<'a>(dir: &tempfile::TempDir, server: &'a str) -> Maps<'a> {
        static STAYS: AtomicBool = AtomicBool::new(false);
        Maps { dir: dir.path().join("maps"), server, on: &|| true, leaving: &STAYS, patience: PATIENCE }
    }

    /// A service that takes its time for every tile.
    fn slow(here: &str, path: &str) -> Answer {
        if path != "/planet" {
            std::thread::sleep(Duration::from_millis(10));
        }
        as_usual(here, path)
    }

    fn paths(heard: &Mutex<Vec<String>>) -> Vec<String> {
        heard.lock().unwrap().iter().map(|h| h.split(' ').nth(1).unwrap().to_string()).collect()
    }

    #[test]
    fn a_tile_is_one_there_is() {
        assert_eq!(Tile::parse("14/8186/5448"), Tile::new(14, 8186, 5448));
        for no in ["", "14", "14/1", "14/1/1/1", "15/1/1", "5/1/1", "14/16384/1", "6/1/64", "14/-1/1", "14/1/../1", "14/1/1.pbf", "../../etc"] {
            assert_eq!(Tile::parse(no), None, "{no}");
        }
    }

    #[test]
    fn the_service_learns_the_area_not_the_place() {
        // Everywhere in the middle of a block, some eight tiles across, the
        // same is asked for, in the same order.
        let tiles = block(SPOT.0, SPOT.1).unwrap();
        let near: Vec<_> = tiles.iter().filter(|t| t.z == NEAR).collect();
        assert_eq!(near.len(), (WIDE * WIDE) as usize);
        let place = |t: &Tile| {
            let n = std::f64::consts::PI * (1.0 - 2.0 * (f64::from(t.y) + 0.5) / 16384.0);
            (n.sinh().atan().to_degrees(), (f64::from(t.x) + 0.5) / 16384.0 * 360.0 - 180.0)
        };
        let same = near.iter().filter(|t| { let (lat, long) = place(t); block(lat, long).unwrap() == tiles }).count();
        assert_eq!(same, (STEP * STEP) as usize);
        // Wherever it is, there is map around it, also far away.
        for i in 0..2000 {
            let (lat, long) = (f64::from(i % 169) - 84.0, f64::from(i * 7 % 3600) / 10.0 - 180.0);
            let tiles = block(lat, long).unwrap();
            assert!(tiles.len() < 280, "{lat} {long}: {}", tiles.len());
            for z in FAR..=NEAR {
                let all = f64::from(1u32 << z);
                let x = ((long + 180.0) / 360.0 * all) as u32;
                let y = ((1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * all) as u32;
                assert!(tiles.contains(&Tile { z, x: x % (1 << z), y }), "{lat} {long} at {z}");
            }
        }
        for (lat, long) in [(90.0, 0.0), (0.0, 181.0), (f64::NAN, 0.0), (0.0, f64::INFINITY)] {
            assert_eq!(block(lat, long), None);
        }
    }

    #[test]
    fn an_area_is_loaded_once_and_only_the_user_can_see_it() {
        let dir = tempfile::tempdir().unwrap();
        let (server, heard) = service(as_usual);
        let maps = maps(&dir, &server);
        maps.load(SPOT.0, SPOT.1).unwrap();
        let tiles = block(SPOT.0, SPOT.1).unwrap();
        let asked = paths(&heard);
        assert_eq!(asked[0], "/planet");
        let there: BTreeSet<String> = tiles.iter().map(|t| format!("/planet/{VERSION}/{}/{}/{}.pbf", t.z, t.x, t.y)).collect();
        assert_eq!(asked[1..].iter().cloned().collect::<BTreeSet<_>>(), there);
        assert_eq!(asked.len(), tiles.len() + 1);
        // Who asks is a program, and nothing about whose.
        for (n, head) in heard.lock().unwrap().iter().enumerate() {
            let said: Vec<&str> = head.lines().skip(1).filter(|l| !l.is_empty() && !l.starts_with("Host:")).collect();
            assert_eq!(said, ["User-Agent: Corvy", "Accept: */*", "Accept-Encoding: gzip"][..if n == 0 { 2 } else { 3 }]);
        }
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&maps.dir), 0o700);
        assert!(!maps.dir.join("coming").exists());
        let t = tiles[0];
        assert_eq!(std::fs::read_to_string(maps.dir.join(t.file())).unwrap(), format!("/planet/{VERSION}/{}/{}/{}.pbf", t.z, t.x, t.y));
        // Looked at again, nobody is asked.
        maps.load(SPOT.0 + 0.001, SPOT.1).unwrap();
        assert_eq!(heard.lock().unwrap().len(), tiles.len() + 1);
    }

    #[test]
    fn what_is_empty_is_not_asked_for_again_but_what_was_not_found_is() {
        for (code, stays) in [(204, true), (404, false), (500, false)] {
            let dir = tempfile::tempdir().unwrap();
            let (server, heard) = service(move |here, path| if path == "/planet" { newest(here) } else { (code, String::new(), vec![]) });
            let maps = maps(&dir, &server);
            assert_eq!(maps.load(SPOT.0, SPOT.1).is_ok(), stays, "{code}");
            let once = heard.lock().unwrap().len();
            assert_eq!(maps.load(SPOT.0, SPOT.1).is_ok(), stays, "{code}");
            assert_eq!(heard.lock().unwrap().len(), if stays { once } else { 2 * once }, "{code}");
            assert_eq!(size(&maps.dir), 0);
        }
    }

    #[test]
    fn a_tile_that_was_cut_off_is_loaded_again() {
        let dir = tempfile::tempdir().unwrap();
        let cut = block(SPOT.0, SPOT.1).unwrap()[20];
        let (name, broken) = (format!("/{}/{}/{}.pbf", cut.z, cut.x, cut.y), Arc::new(AtomicBool::new(true)));
        let still = broken.clone();
        // The headers promise more than there comes.
        let (server, _) = service(move |here, path| match path.ends_with(&name) && still.load(Ordering::Relaxed) {
            true => (200, "Content-Length: 900\r\n".into(), b"half a tile".into()),
            false => as_usual(here, path),
        });
        let maps = maps(&dir, &server);
        assert!(maps.load(SPOT.0, SPOT.1).is_err());
        assert!(!maps.dir.join(cut.file()).exists());
        broken.store(false, Ordering::Relaxed);
        maps.load(SPOT.0, SPOT.1).unwrap();
        assert!(std::fs::read_to_string(maps.dir.join(cut.file())).unwrap().starts_with("/planet/"));
    }

    #[test]
    fn turned_off_while_it_loads_it_ends_at_once_and_nothing_stays() {
        // Whoever turns it off deletes the maps, or didn't get to it.
        for deletes in [true, false, true, false] {
            let dir = tempfile::tempdir().unwrap();
            let (server, heard) = service(slow);
            let on = AtomicBool::new(true);
            let maps = Maps { on: &|| on.load(Ordering::Relaxed), ..maps(&dir, &server) };
            let folder = maps.dir.clone();
            std::thread::scope(|s| {
                let (on, heard) = (&on, &heard);
                let off = s.spawn(move || {
                    let until = Instant::now() + Duration::from_secs(5);
                    while heard.lock().unwrap().len() < 20 && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(3));
                    }
                    on.store(false, Ordering::Relaxed);
                    if deletes {
                        delete(&folder).unwrap();
                    }
                    heard.lock().unwrap().len()
                });
                assert!(!maps.look(SPOT.0, SPOT.1).unwrap());
                let then = off.join().unwrap();
                std::thread::sleep(Duration::from_millis(100));
                let later = heard.lock().unwrap().len();
                assert!(later <= then + 8 && later < 60, "{then} {later}");
            });
            assert!(!maps.dir.exists());
        }
    }

    #[test]
    fn maps_are_deleted_also_while_more_arrive() {
        for _ in 0..5 {
            let dir = tempfile::tempdir().unwrap();
            let maps = dir.path().join("maps");
            // As long as it takes to notice that maps are off.
            let until = Instant::now() + Duration::from_millis(200);
            std::thread::scope(|s| {
                for n in 0..3 {
                    let coming = maps.join("coming");
                    s.spawn(move || {
                        for i in 0.. {
                            if Instant::now() > until {
                                break;
                            }
                            let _ = std::fs::create_dir_all(&coming);
                            let _ = std::fs::write(coming.join(format!("{n}-{}", i % 50)), "x");
                        }
                    });
                }
                std::thread::sleep(Duration::from_millis(50));
                delete(&maps).unwrap();
            });
        }
    }

    #[test]
    fn when_corvy_quits_or_it_takes_too_long_it_ends_and_what_came_stays() {
        // On a busy Mac curl alone may take half of it.
        const A_WHILE: Duration = Duration::from_millis(1500);
        for quits in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            // The first tiles come at once, all of them would take far longer.
            let (slow, asked) = (Arc::new(AtomicBool::new(true)), AtomicUsize::new(0));
            let slowly = slow.clone();
            let (server, heard) = service(move |here, path| {
                if asked.fetch_add(1, Ordering::Relaxed) > 20 && slowly.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                as_usual(here, path)
            });
            let leaving = AtomicBool::new(false);
            let patience = if quits { PATIENCE } else { A_WHILE };
            let maps = Maps { leaving: &leaving, patience, ..maps(&dir, &server) };
            let began = Instant::now();
            std::thread::scope(|s| {
                s.spawn(|| {
                    std::thread::sleep(A_WHILE);
                    leaving.store(quits, Ordering::Relaxed);
                });
                let why = maps.look(SPOT.0, SPOT.1).unwrap_err().to_string();
                assert_eq!(why, if quits { "Corvy is quitting" } else { "the map takes too long" });
            });
            assert!(began.elapsed() < A_WHILE * 4);
            let asked = heard.lock().unwrap().len();
            std::thread::sleep(Duration::from_millis(200));
            assert!(heard.lock().unwrap().len() <= asked + 4);
            // The next try goes on from there.
            let came = std::fs::read_dir(&maps.dir).unwrap().count();
            assert!(came > 5, "{came}");
            leaving.store(false, Ordering::Relaxed);
            slow.store(false, Ordering::Relaxed);
            heard.lock().unwrap().clear();
            let _ = Maps { patience: PATIENCE, ..maps }.look(SPOT.0, SPOT.1);
            assert_eq!(heard.lock().unwrap().len() - 1, block(SPOT.0, SPOT.1).unwrap().len() - came);
        }
    }

    #[test]
    fn nothing_from_outside_changes_how_it_is_asked() {
        let (other, others) = service(as_usual);
        let dir = tempfile::tempdir().unwrap();
        let (server, _) = service(as_usual);
        // SAFETY: only curl reads these, and it doesn't get them.
        unsafe {
            for var in ["http_proxy", "all_proxy", "ALL_PROXY"] {
                std::env::set_var(var, &other);
            }
        }
        maps(&dir, &server).load(SPOT.0, SPOT.1).unwrap();
        assert!(others.lock().unwrap().is_empty());
        // ~/.curlrc is read unless this comes first, and the real service is only asked with TLS.
        let curl = maps(&dir, SERVER).command();
        let args: Vec<&str> = curl.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(args[0], "-q");
        assert!(args.windows(2).any(|a| a == ["--proto", "=https"]) && !args.contains(&"--location"));
    }

    #[test]
    fn nothing_else_is_asked_whatever_the_service_says() {
        let (other, others) = service(as_usual);
        let away = other.clone();
        // Another address in its answer, or an answer that sends elsewhere.
        for (how, says) in [
            ("elsewhere", format!(r#"{{"tiles":["{other}/planet/{VERSION}/{{z}}/{{x}}/{{y}}.pbf"]}}"#)),
            ("no name", format!(r#"{{"tiles":["{other}/planet/a%0ab/{{z}}/{{x}}/{{y}}.pbf"]}}"#)),
            ("a line more", r#"{"tiles":["x/a\"\nurl = \"b/{z}/{x}/{y}.pbf"]}"#.into()),
            ("up", r#"{"tiles":["x/../{z}/{x}/{y}.pbf"]}"#.into()),
            ("nothing", "{}".into()),
            ("not even that", "<html>".into()),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (server, heard) = service(move |_, path| (200, String::new(), if path == "/planet" { says.clone().into() } else { b"tile".into() }));
            let done = maps(&dir, &server).load(SPOT.0, SPOT.1);
            assert_eq!(done.is_ok(), how == "elsewhere", "{how}");
            if how != "elsewhere" {
                assert_eq!(paths(&heard), ["/planet"], "{how}");
            }
        }
        for first in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let away = away.clone();
            let (server, _) = service(move |here, path| match path {
                "/planet" if !first => newest(here),
                _ => (302, format!("Location: {away}/planet\r\n"), vec![]),
            });
            assert!(maps(&dir, &server).load(SPOT.0, SPOT.1).is_err());
        }
        assert!(others.lock().unwrap().is_empty());
    }

    #[test]
    fn a_tile_that_is_too_large_is_not_taken() {
        let dir = tempfile::tempdir().unwrap();
        let (server, _) = service(|here, path| if path == "/planet" { newest(here) } else { (200, String::new(), vec![0; 3_000_001]) });
        let maps = maps(&dir, &server);
        assert!(maps.load(SPOT.0, SPOT.1).is_err());
        assert_eq!(std::fs::read_dir(&maps.dir).unwrap().count(), 0);
    }

    #[test]
    fn an_area_has_a_limit_and_so_have_all_of_them() {
        let dir = tempfile::tempdir().unwrap();
        let (server, heard) = service(|here, path| if path == "/planet" { newest(here) } else { (200, String::new(), vec![0; 900_000]) });
        let maps = maps(&dir, &server);
        assert!(maps.load(SPOT.0, SPOT.1).is_err());
        assert!(size(&maps.dir) <= LARGEST_AREA);
        // It ended on the way, not after all of it was on the disk.
        let asked = heard.lock().unwrap().len();
        assert!(asked < block(SPOT.0, SPOT.1).unwrap().len(), "{asked}");
        // What was loaded first goes first.
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        for (name, long_ago) in [("old", true), ("new", false)] {
            let file = std::fs::File::create(maps.dir.join(name)).unwrap();
            file.set_len(KEPT - size(&maps.dir).min(KEPT - 1)).unwrap();
            if long_ago {
                file.set_modified(old).unwrap();
            }
        }
        // Also after one that failed.
        assert!(maps.load(SPOT.0, SPOT.1).is_err());
        assert!(size(&maps.dir) <= KEPT && !maps.dir.join("old").exists() && maps.dir.join("new").exists());
    }
}
