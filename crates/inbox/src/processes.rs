//! The programs that run as this user: which file is behind each, how it was started and when.
//! macOS is asked itself. What `ps` prints is only the text a program was started with.

use anyhow::Result;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub number: i32,
    /// The file that runs, wherever a link to it lies. None: that file is gone, as after an
    /// update.
    pub program: Option<PathBuf>,
    /// The path it was started by.
    pub called: PathBuf,
    /// What stood behind that.
    pub args: Vec<String>,
    /// In seconds since 1970.
    pub since: i64,
}

#[cfg(target_os = "macos")]
impl Process {
    /// Asks it to end. One that has ended by itself meanwhile is fine, too.
    pub fn end(&self) -> Result<()> {
        // SAFETY: a number and a signal. Never 0 or less, which would mean more than one.
        let sent = self.number > 1 && unsafe { libc::kill(self.number, libc::SIGTERM) } == 0;
        let why = std::io::Error::last_os_error();
        anyhow::ensure!(sent || (self.number > 1 && why.raw_os_error() == Some(libc::ESRCH)), "process {} doesn't end: {why}", self.number);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub fn mine() -> Result<Vec<Process>> {
    // SAFETY: asks for nothing but a number.
    let me = unsafe { libc::getuid() };
    let mut args = Vec::new();
    Ok(numbers()?.into_iter().filter_map(|number| {
        let about = about(number).filter(|about| about.pbi_uid == me)?;
        let (called, rest) = started_with(read_args(number, &mut args)?)?;
        Some(Process { number, program: program(number), called, args: rest, since: about.pbi_start_tvsec as i64 })
    }).collect())
}

#[cfg(target_os = "macos")]
fn numbers() -> Result<Vec<i32>> {
    // More may start while this asks.
    let mut all = vec![0i32; 4096];
    loop {
        let bytes = i32::try_from(size_of_val(all.as_slice()))?;
        // SAFETY: as many bytes as the list has.
        let found = unsafe { libc::proc_listallpids(all.as_mut_ptr().cast(), bytes) };
        let found = usize::try_from(found).map_err(|_| std::io::Error::last_os_error())?;
        if found < all.len() {
            all.truncate(found);
            return Ok(all);
        }
        all.resize(all.len() * 2, 0);
    }
}

#[cfg(target_os = "macos")]
fn about(number: i32) -> Option<libc::proc_bsdinfo> {
    // SAFETY: numbers and bytes, for which zero is a value.
    let mut about: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = size_of_val(&about) as i32;
    // SAFETY: the kernel writes this struct, if it says that it wrote all of it.
    let got = unsafe { libc::proc_pidinfo(number, libc::PROC_PIDTBSDINFO, 0, (&raw mut about).cast(), size) };
    (got == size).then_some(about)
}

#[cfg(target_os = "macos")]
fn program(number: i32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: as many bytes as there are.
    let long = unsafe { libc::proc_pidpath(number, path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(long).ok().filter(|long| *long > 0)?);
    Some(std::ffi::OsString::from_vec(path).into())
}

/// `into` is kept for the next one: it has to be as long as what a program may be started with.
#[cfg(target_os = "macos")]
fn read_args(number: i32, into: &mut Vec<u8>) -> Option<&[u8]> {
    let ask = |name: &mut [i32], to: *mut u8, mut size: usize| {
        // SAFETY: the kernel writes no more than `size` and says how much that was.
        let done = unsafe { libc::sysctl(name.as_mut_ptr(), name.len() as u32, to.cast(), &mut size, std::ptr::null_mut(), 0) };
        (done == 0).then_some(size)
    };
    if into.is_empty() {
        let mut most = 0i32;
        ask(&mut [libc::CTL_KERN, libc::KERN_ARGMAX], (&raw mut most).cast(), size_of::<i32>())?;
        into.resize(usize::try_from(most).ok()?, 0);
    }
    let size = ask(&mut [libc::CTL_KERN, libc::KERN_PROCARGS2, number], into.as_mut_ptr(), into.len())?;
    into.get(..size)
}

/// How many arguments there are, the path, some zeros, and the arguments with a zero behind
/// each. The first is the program's name for itself. Then comes its environment, which is
/// nobody's business.
#[cfg(target_os = "macos")]
fn started_with(said: &[u8]) -> Option<(PathBuf, Vec<String>)> {
    use std::os::unix::ffi::OsStrExt;
    let (count, rest) = said.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let end = rest.iter().position(|b| *b == 0)?;
    let (path, rest) = rest.split_at(end);
    let args = &rest[rest.iter().position(|b| *b != 0)?..];
    let args = args.split(|b| *b == 0).take(count).skip(1).map(|arg| String::from_utf8_lossy(arg).into_owned());
    Some((std::ffi::OsStr::from_bytes(path).into(), args.collect()))
}

#[cfg(not(target_os = "macos"))]
impl Process {
    pub fn end(&self) -> Result<()> {
        anyhow::bail!("this needs macOS")
    }
}

#[cfg(not(target_os = "macos"))]
pub fn mine() -> Result<Vec<Process>> {
    Ok(vec![])
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn what_a_program_was_started_with() {
        let said = [&2i32.to_ne_bytes()[..], b"/x/Corvy bin/corvy\0\0\0\0corvy\0mcp\0HOME=/x\0"].concat();
        assert_eq!(started_with(&said), Some(("/x/Corvy bin/corvy".into(), vec!["mcp".into()])));
        for broken in [&said[..3], &said[..9], &[0xff; 20][..], &[][..]] {
            assert_eq!(started_with(broken), None);
        }
    }

    #[test]
    fn this_test_is_among_them() {
        let all = mine().unwrap();
        let this = all.iter().find(|p| p.number == std::process::id() as i32).unwrap();
        assert_eq!(this.program.as_deref(), Some(std::env::current_exe().unwrap().canonicalize().unwrap().as_path()));
        let now = jiff::Timestamp::now().as_second();
        assert!((now - 3600..=now).contains(&this.since), "{}", this.since);
        assert_eq!(this.args, std::env::args().skip(1).collect::<Vec<_>>());
    }
}
