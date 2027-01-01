//! Reads the text in a picture with Vision, the text recognition that is part
//! of macOS. Nothing leaves this Mac, and nothing has to be installed.
//!
//! Pictures are read in a process of their own that can reach nothing:
//! `inbox picture-text`, in a sandbox without files, network or other
//! programs. Where that doesn't work, they are left out.

use anyhow::{bail, ensure, Context, Result};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::kinds;

/// A line of text as Vision found it. Sizes are parts of the picture's width
/// or height; `top` counts from the top edge.
#[derive(Debug, Clone)]
pub struct Line {
    pub text: String,
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub height: f64,
}

/// What the process may do: load itself and what belongs to macOS, and use
/// the chips Vision computes on. DIR is the program's folder, whose name
/// macOS looks up; what is in it stays closed. Inside an app macOS also wants to
/// know which one, from its Info.plist, and crashes without. IOSurfaceAccelerator makes
/// pictures larger and smaller: without it, small print is missed. The chip
/// that unpacks JPEGs isn't needed. IOAccelerator is the graphics chip of an
/// Intel Mac, AppleParavirt that of a virtual one.
const SANDBOX: &str = r#"(version 1)
(deny default (with no-report))
(import "system.sb")
(allow process-exec (literal (param "ME")))
(allow file-read* (literal (param "ME")) (literal (param "DIR"))
  (literal (param "APP")) (literal (param "CONTENTS")) (literal (param "INFO"))
  (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share") (subpath "/Library/Apple"))
(allow iokit-open-user-client
  (iokit-connection "IOAccelerator")
  (iokit-user-client-class "IOSurfaceRootUserClient" "IOSurfaceAcceleratorClient" "AGXDeviceUserClient"
    "AppleParavirtDeviceUserClient" "H11ANEInDirectPathClient"))
(allow mach-lookup (global-name "com.apple.appleneuralengine"))
"#;

/// Longest one picture may take; most take a second.
const TIMEOUT: Duration = Duration::from_secs(60);
/// More text than this is in no picture.
const MAX_TEXT: u64 = 1 << 20;

/// `program` in the sandbox. It gets no environment either.
pub fn in_sandbox(program: &Path) -> Result<Command> {
    in_sandbox_with(program, "")
}

/// The same, where `also` is allowed.
pub(crate) fn in_sandbox_with(program: &Path, also: &str) -> Result<Command> {
    let program = program.canonicalize()?;
    let dir = program.parent().context("a program without a folder")?;
    let mut command = Command::new("/usr/bin/sandbox-exec");
    command.args(["-p", &format!("{SANDBOX}{also}")]);
    let app = if dir.ends_with("Contents/MacOS") { dir.ancestors().nth(2) } else { None };
    let (app, contents) = app.map_or((dir.into(), dir.into()), |app| (app.to_path_buf(), app.join("Contents")));
    let info = contents.join("Info.plist");
    for (name, path) in [("ME", &*program), ("DIR", dir), ("APP", &*app), ("CONTENTS", &*contents), ("INFO", &*info)] {
        let mut value = std::ffi::OsString::from(name);
        value.push("=");
        value.push(path);
        command.arg("-D").arg(value);
    }
    command.arg(&program).env_clear().current_dir("/");
    Ok(command)
}

/// The text in a picture, empty if there is none. `program` is `inbox`.
pub fn text_in(program: &Path, picture: &[u8]) -> Result<String> {
    ensure!(kinds::is_picture(picture), "not a JPEG, PNG, GIF, WebP or HEIC");
    let text = ask(in_sandbox(program)?, &["picture-text"], picture, MAX_TEXT)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// Has a program in the sandbox do something with a picture or a sound: that goes
/// to its stdin, the answer (no more than `most` bytes) comes from its stdout.
pub(crate) fn ask(mut sandbox: Command, args: &[&str], file: &[u8], most: u64) -> Result<Vec<u8>> {
    let mut child = sandbox
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let (mut stdin, stdout) = (child.stdin.take().context("no stdin")?, child.stdout.take().context("no stdout")?);
    std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(file));
        let answer = s.spawn(move || {
            let mut answer = Vec::new();
            stdout.take(most).read_to_end(&mut answer).map(|_| answer)
        });
        let start = Instant::now();
        let ended = loop {
            match child.try_wait()? {
                Some(status) => break status,
                None if start.elapsed() > TIMEOUT => {
                    child.kill()?;
                    child.wait()?;
                    bail!("it took too long to read");
                }
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        crate::files::has_begun(ended)?;
        ensure!(ended.success(), "it can't be read ({ended})");
        Ok(answer.join().map_err(|_| anyhow::anyhow!("reading stopped"))??)
    })
}

/// Whether pictures can be read in the sandbox on this Mac. With a right
/// missing, on a chip or a macOS nobody tried, Vision finds no text and says
/// nothing; so it reads a made-up picture first.
pub fn check(program: &Path) -> Result<()> {
    let text = text_in(program, include_bytes!("../tests/screenshot.png"))?;
    ensure!(text.contains("Paket kommt am Freitag"), "Vision finds no text in the sandbox on this Mac");
    Ok(())
}

/// The picture or sound on stdin, if this is the sandbox.
pub(crate) fn given_in_sandbox() -> Result<Vec<u8>> {
    // The sandbox hides that there is a folder with the users in it.
    let hidden = std::fs::metadata("/Users").is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
    ensure!(hidden, "what others sent is only read in the sandbox");
    let mut file = Vec::new();
    std::io::stdin().read_to_end(&mut file)?;
    Ok(file)
}

/// `inbox picture-text`: the text of the picture on stdin, on stdout.
pub fn read_stdin() -> Result<()> {
    let picture = given_in_sandbox()?;
    print!("{}", put_together(&lines(&picture)?));
    Ok(())
}

/// Vision's thorough way, or its quick one where that fails: on a virtual Mac
/// with macOS 27 it does, whatever is asked. The quick one reads screenshots
/// nearly as well, but misses more in photos.
#[cfg(target_os = "macos")]
fn lines(picture: &[u8]) -> Result<Vec<Line>> {
    use objc2_vision::VNRequestTextRecognitionLevel as Level;
    recognize(picture, Level::Accurate).or_else(|e| recognize(picture, Level::Fast).map_err(|_| e))
}

#[cfg(target_os = "macos")]
fn recognize(picture: &[u8], level: objc2_vision::VNRequestTextRecognitionLevel) -> Result<Vec<Line>> {
    use objc2::rc::autoreleasepool;
    use objc2::AnyThread;
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
    use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};

    // Vision gives 0.3 to what it guesses in leaves and brickwork.
    const SURE_ENOUGH: f32 = 0.45;

    autoreleasepool(|_| {
        let data = NSData::with_bytes(picture);
        let handler =
            VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &NSDictionary::new());
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(level);
        request.setUsesLanguageCorrection(true);
        request.setAutomaticallyDetectsLanguage(true);
        request.setRecognitionLanguages(&NSArray::from_retained_slice(&[
            NSString::from_str("de-DE"),
            NSString::from_str("en-US"),
        ]));
        let one: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[one]))
            .map_err(|e| anyhow::anyhow!("the picture can't be read: {}", e.localizedDescription()))?;
        let found = request.results();
        Ok(found
            .iter()
            .flat_map(|all| all.iter())
            .filter_map(|o| {
                let best = o.topCandidates(1).firstObject()?;
                if best.confidence() < SURE_ENOUGH {
                    return None;
                }
                let b = unsafe { o.boundingBox() };
                Some(Line {
                    text: best.string().to_string(),
                    left: b.origin.x,
                    right: b.origin.x + b.size.width,
                    top: 1.0 - b.origin.y - b.size.height,
                    height: b.size.height,
                })
            })
            .collect())
    })
}

#[cfg(not(target_os = "macos"))]
fn lines(_picture: &[u8]) -> Result<Vec<Line>> {
    anyhow::bail!("reading pictures needs macOS")
}

/// Lines in reading order as text: a line that was only wrapped goes on, a
/// gap becomes an empty line. A stray character or two is not text.
fn put_together(lines: &[Line]) -> String {
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let text = line.text.trim();
        if let Some(before) = i.checked_sub(1).map(|i| &lines[i]) {
            let gap = line.top - (before.top + before.height);
            let size = before.height.max(line.height);
            let same_block = (line.left - before.left).abs() < 0.03
                && gap > -0.5 * size
                && gap < 0.9 * size
                // Vision's boxes for the same type differ by up to a half.
                && before.height.min(line.height) > 0.5 * size;
            // How far lines of this block reach. The line before was only
            // wrapped if the next word had no room in it.
            let reach = lines
                .iter()
                .filter(|l| (l.left - line.left).abs() < 0.03 && (l.top - line.top).abs() < 6.0 * size)
                .fold(0.0, |r: f64, l| r.max(l.right));
            let letters = |t: &str| t.chars().count() as f64;
            let word = letters(text.split_whitespace().next().unwrap_or("")) + 1.0;
            let word = word * (line.right - line.left) / letters(text).max(1.0);
            let wrapped = same_block && letters(&before.text) >= 20.0 && before.right + word > reach;
            let starts_item = text.starts_with(['-', '•', '·', '*', '–']);
            if wrapped && !starts_item {
                // "Nach-" + "richten", but not "E-Mail-" + "Adresse".
                if out.ends_with('-') && text.starts_with(char::is_lowercase) {
                    out.pop();
                } else {
                    out.push(' ');
                }
            } else if gap > 1.2 * size {
                out.push_str("\n\n");
            } else {
                out.push('\n');
            }
        }
        out.push_str(text);
    }
    let letters = out.chars().filter(|c| c.is_alphanumeric()).count();
    if letters < 3 { String::new() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, left: f64, right: f64, top: f64) -> Line {
        Line { text: text.into(), left, right, top, height: 0.02 }
    }

    #[test]
    fn wrapped_lines_go_on_and_gaps_stay() {
        let page = [
            line("Your order", 0.1, 0.4, 0.05),
            line("We have sent your parcel today. It will ar-", 0.1, 0.9, 0.12),
            line("rive on Friday, between eight in the morning", 0.1, 0.88, 0.145),
            line("and noon.", 0.1, 0.25, 0.17),
            line("- Jacket", 0.1, 0.3, 0.195),
            line("- Shoes", 0.1, 0.3, 0.22),
        ];
        assert_eq!(
            put_together(&page),
            "Your order\n\nWe have sent your parcel today. It will arrive on Friday, between eight in the morning and noon.\n- Jacket\n- Shoes"
        );
    }

    #[test]
    fn bubbles_on_both_sides_stay_apart() {
        let chat = [line("Are you coming?", 0.05, 0.4, 0.1), line("Yes, at eight", 0.6, 0.95, 0.125)];
        assert_eq!(put_together(&chat), "Are you coming?\nYes, at eight");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_quick_way_reads_a_screenshot_too() {
        let quick = |picture| recognize(picture, objc2_vision::VNRequestTextRecognitionLevel::Fast);
        let text = put_together(&quick(include_bytes!("../tests/screenshot.png")).unwrap());
        assert!(text.contains("Paket kommt am Freitag") && text.contains("Übergabe"), "{text}");
        assert!(quick(b"\xff\xd8\xff only the start").is_err());
    }

    #[test]
    fn a_stray_character_is_not_text() {
        assert_eq!(put_together(&[line("Il", 0.4, 0.42, 0.5)]), "");
        assert_eq!(put_together(&[]), "");
        assert_eq!(put_together(&[line("EXIT", 0.4, 0.42, 0.5)]), "EXIT");
    }
}
