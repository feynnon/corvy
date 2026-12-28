//! Reads the text in a picture with Vision, the text recognition that is part
//! of macOS. Nothing leaves this Mac, and nothing has to be installed.

use anyhow::Result;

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

/// The text in a picture, empty if there is none.
pub fn text_in(picture: &[u8]) -> Result<String> {
    Ok(put_together(&lines(picture)?))
}

#[cfg(target_os = "macos")]
fn lines(picture: &[u8]) -> Result<Vec<Line>> {
    use objc2::rc::autoreleasepool;
    use objc2::AnyThread;
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
    use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

    // Vision gives 0.3 to what it guesses in leaves and brickwork.
    const SURE_ENOUGH: f32 = 0.45;

    autoreleasepool(|_| {
        let data = NSData::with_bytes(picture);
        let handler =
            VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &NSDictionary::new());
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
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

    #[test]
    fn a_stray_character_is_not_text() {
        assert_eq!(put_together(&[line("Il", 0.4, 0.42, 0.5)]), "");
        assert_eq!(put_together(&[]), "");
        assert_eq!(put_together(&[line("EXIT", 0.4, 0.42, 0.5)]), "EXIT");
    }

    /// Vision itself, on a made-up screenshot.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_screenshot_is_read_and_a_broken_picture_is_an_error() {
        let text = text_in(include_bytes!("../tests/screenshot.png")).unwrap();
        assert_eq!(
            text,
            "Dein Paket kommt am Freitag\n\nWir haben deine Bestellung heute verschickt. Sie kommt am Freitag zwischen 8 und 12 Uhr. Für die Übergabe brauchst du nur deinen Namen.\n\nJacke, Größe M\n59,90 €"
        );
        assert!(text_in(b"not a picture").is_err());
    }
}
