//! Maps for the places in chats, from OpenFreeMap: OpenStreetMap's data, no
//! account. Off until the user turns `maps` on, and only the window asks.
//!
//! The service must not learn a place, only its area. So whatever is looked at,
//! the same whole block of a fixed grid is loaded, in a fixed order: someone
//! who reads along at the other end knows an area some ten kilometres across.
//! Nothing but numbers goes out, to this one address, and no redirect is
//! followed. The map stays on this Mac and is deleted when `maps` is turned
//! off, because it tells which areas were looked at.
//!
//! What comes back is data from others. It is stored as it came and only read
//! by the window (`app/ui/map.js`).

use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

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
/// What the service allows for one download, and what fits on the disk.
const AT_ONCE: &str = "4";
const LARGEST: &str = "3000000";
const LARGEST_AREA: u64 = 50 << 20;
const KEPT: u64 = 300 << 20;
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
}

fn maps() -> Maps<'static> {
    Maps { dir: config::data_dir().join("maps"), server: SERVER }
}

/// Makes sure that the map around a place is on this Mac. False: maps are off,
/// and nothing was asked.
pub fn load(lat: f64, long: f64) -> Result<bool> {
    // One after the other: the service wants few requests at once.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if !Settings::load().maps {
        return Ok(false);
    }
    let maps = maps();
    let done = maps.load(lat, long);
    // Turned off meanwhile.
    if !Settings::load().maps {
        forget()?;
        return Ok(false);
    }
    done.map(|()| true)
}

/// A tile that was loaded; empty where there is nothing, as at sea.
pub fn tile(t: Tile) -> Option<Vec<u8>> {
    Settings::load().maps.then(|| std::fs::read(maps().dir.join(t.file())).ok())?
}

/// Deletes all maps.
pub fn forget() -> Result<()> {
    match std::fs::remove_dir_all(maps().dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

impl Maps<'_> {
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
        done?;
        self.tidy()
    }

    fn fetch(&self, tiles: &[Tile], coming: &Path) -> Result<()> {
        let version = self.version(coming)?;
        let wanted: Vec<(String, String)> =
            tiles.iter().map(|t| (format!("{}/planet/{version}/{}/{}/{}.pbf", self.server, t.z, t.x, t.y), t.file())).collect();
        // As they lie there, packed: the window unpacks them.
        let answers = self.curl(coming, &wanted, &["--header", "Accept-Encoding: gzip"])?;
        let mut size = 0;
        for (code, name) in &answers {
            let file = coming.join(name);
            match code {
                200 => size += std::fs::metadata(&file)?.len(),
                // Nothing is there, as at sea. Remembered, or it is asked again.
                204 | 404 => std::fs::write(&file, "")?,
                _ => continue,
            }
            if size > LARGEST_AREA {
                bail!("the map is larger than it can be");
            }
            std::fs::rename(&file, self.dir.join(name))?;
        }
        let came: BTreeSet<&str> = answers.iter().filter(|(code, _)| [200, 204, 404].contains(code)).map(|(_, name)| name.as_str()).collect();
        if came.len() < wanted.len() {
            bail!("the map didn't arrive completely");
        }
        Ok(())
    }

    /// The service has a new map every week, each at its own address. Only the
    /// name of the newest is taken from the answer, never an address.
    fn version(&self, coming: &Path) -> Result<String> {
        let name = "planet.json";
        let answers = self.curl(coming, &[(format!("{}/planet", self.server), name.into())], &[])?;
        if answers != [(200, name.to_string())] {
            bail!("the map service doesn't answer");
        }
        let about: Value = serde_json::from_slice(&std::fs::read(coming.join(name))?).context("the map service's answer is not valid")?;
        let version = about["tiles"][0].as_str().and_then(|t| t.strip_suffix("/{z}/{x}/{y}.pbf")).and_then(|t| t.rsplit('/').next());
        let plain = |v: &&str| (1..=60).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        Ok(version.filter(plain).context("the map service's answer is not valid")?.into())
    }

    /// Loads addresses into files and returns how each was answered. macOS's own
    /// curl does it: the parts of Corvy only speak to this Mac, without TLS.
    /// `wanted` has only what is put together here.
    fn curl(&self, dir: &Path, wanted: &[(String, String)], more: &[&str]) -> Result<Vec<(u16, String)>> {
        let proto = if self.server.starts_with("https:") { "=https" } else { "=http" };
        let mut child = Command::new("/usr/bin/curl")
            // First of all: no settings from a file. And none from outside.
            .args(["-q", "--silent", "--globoff", "--proto", proto, "--max-redirs", "0"])
            .args(["--connect-timeout", "10", "--max-time", "60", "--max-filesize", LARGEST])
            .args(["--parallel", "--parallel-max", AT_ONCE, "--fail-early"])
            // The service wants to know which program asks. Not whose it is.
            .args(["--user-agent", "Corvy"])
            .args(more)
            .args(["--write-out", "%{http_code} %{filename_effective}\n", "--config", "-"])
            .env_clear()
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let list: String = wanted.iter().map(|(url, file)| format!("url = \"{url}\"\noutput = \"{file}\"\n")).collect();
        child.stdin.take().context("curl takes nothing")?.write_all(list.as_bytes())?;
        let said = child.wait_with_output()?;
        let said = String::from_utf8_lossy(&said.stdout);
        // "000": it never answered.
        let answers: Vec<_> = said.lines().filter_map(|l| l.split_once(' ')).filter_map(|(code, file)| Some((code.parse().ok()?, file.to_string()))).collect();
        let ours = |file: &String| wanted.iter().any(|(_, name)| name == file);
        Ok(answers.into_iter().filter(|(code, file)| *code != 0 && ours(file)).collect())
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

fn make_private(dir: &Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    Ok(std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;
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
                let _ = write!(c, "HTTP/1.1 {code} x\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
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
        let maps = Maps { dir: dir.path().join("maps"), server: &server };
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
    fn the_sea_is_empty_and_not_asked_for_again() {
        let dir = tempfile::tempdir().unwrap();
        let (server, heard) = service(|here, path| if path == "/planet" { newest(here) } else { (404, String::new(), b"no".into()) });
        let maps = Maps { dir: dir.path().join("maps"), server: &server };
        maps.load(SPOT.0, SPOT.1).unwrap();
        let once = heard.lock().unwrap().len();
        maps.load(SPOT.0, SPOT.1).unwrap();
        assert_eq!(heard.lock().unwrap().len(), once);
        assert_eq!(std::fs::metadata(maps.dir.join(block(SPOT.0, SPOT.1).unwrap()[0].file())).unwrap().len(), 0);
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
            let done = Maps { dir: dir.path().join("maps"), server: &server }.load(SPOT.0, SPOT.1);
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
            assert!(Maps { dir: dir.path().join("maps"), server: &server }.load(SPOT.0, SPOT.1).is_err());
        }
        assert!(others.lock().unwrap().is_empty());
    }

    #[test]
    fn a_tile_that_is_too_large_is_not_taken() {
        let dir = tempfile::tempdir().unwrap();
        let (server, _) = service(|here, path| if path == "/planet" { newest(here) } else { (200, String::new(), vec![0; 3_000_001]) });
        let maps = Maps { dir: dir.path().join("maps"), server: &server };
        assert!(maps.load(SPOT.0, SPOT.1).is_err());
        assert_eq!(std::fs::read_dir(&maps.dir).unwrap().count(), 0);
    }

    #[test]
    fn an_area_has_a_limit_and_so_have_all_of_them() {
        let dir = tempfile::tempdir().unwrap();
        let (server, _) = service(|here, path| if path == "/planet" { newest(here) } else { (200, String::new(), vec![0; 400_000]) });
        let maps = Maps { dir: dir.path().join("maps"), server: &server };
        assert!(maps.load(SPOT.0, SPOT.1).is_err());
        let size = || std::fs::read_dir(&maps.dir).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum::<u64>();
        assert!(size() <= LARGEST_AREA);
        // What was loaded first goes first.
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        for (name, long_ago) in [("old", true), ("new", false)] {
            let file = std::fs::File::create(maps.dir.join(name)).unwrap();
            file.set_len(KEPT - size().min(KEPT - 1)).unwrap();
            if long_ago {
                file.set_modified(old).unwrap();
            }
        }
        maps.tidy().unwrap();
        assert!(size() <= KEPT && !maps.dir.join("old").exists() && maps.dir.join("new").exists());
    }
}
