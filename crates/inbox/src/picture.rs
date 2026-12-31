//! Makes a picture ready to be sent: upright, no larger than the network takes,
//! and without what the camera or the phone wrote into it. The bridges pass a
//! JPEG on as it is, and a photo from a phone says where it was taken.
//!
//! It is drawn anew from its pixels, so nothing else can come along. That
//! happens where the text in pictures is read too (ocr.rs), in a process of its
//! own that can reach nothing.

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

use crate::ocr;

/// A small version fits into a square this large: twice the tile in the window.
pub(crate) const SMALL: u32 = 256;
/// More pixels than any camera makes. A small file can say it has more.
const MOST_PIXELS: u64 = 250_000_000;
/// A picture of 4096 × 4096 as PNG stays below this.
const MOST_BYTES: u64 = 128 << 20;

/// What the process says about the picture it made, in one line before it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct About {
    /// image/jpeg or image/png.
    pub mime: String,
    pub width: u32,
    pub height: u32,
    /// How many pictures the original holds; more than one move.
    pub frames: usize,
    size: usize,
    /// The small one is a JPEG or a PNG like the other.
    small: usize,
}

pub struct Made {
    pub about: About,
    pub bytes: Vec<u8>,
    pub small: Vec<u8>,
}

/// The picture anew, no side longer than `longest`. As a PNG if the chat takes
/// one (`png`) and the original is one or has see-through parts; else as a JPEG,
/// with white where it is see-through. `program` is this one or `inbox`.
pub fn made_ready(program: &Path, picture: &[u8], png: bool, longest: u32) -> Result<Made> {
    let kind = if png { "png" } else { "jpeg" };
    let mut answer = ocr::ask(ocr::in_sandbox(program)?, &["picture-ready", kind, &longest.to_string()], picture, MOST_BYTES)?;
    let line = answer.iter().position(|b| *b == b'\n').context("no answer about the picture")?;
    let about: About = serde_json::from_slice(&answer[..line])?;
    let mut bytes = answer.split_off(line + 1);
    ensure!(about.size > 0 && about.small > 0 && bytes.len() == about.size.saturating_add(about.small), "the picture is not complete");
    let small = bytes.split_off(about.size);
    Ok(Made { about, bytes, small })
}

/// `inbox picture-ready png|jpeg LONGEST`: the picture on stdin, made ready, on
/// stdout. The window's own program answers to it too.
pub fn answer(args: &[String]) -> Result<()> {
    let [kind, longest] = args else { anyhow::bail!("picture-ready png|jpeg LONGEST") };
    let picture = ocr::given_in_sandbox()?;
    let made = draw(&picture, kind == "png", longest.parse()?)?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}", serde_json::to_string(&made.about)?)?;
    out.write_all(&made.bytes)?;
    out.write_all(&made.small)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn draw(picture: &[u8], png: bool, longest: u32) -> Result<Made> {
    use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFString, CFType};
    use objc2_core_graphics::CGImage;
    use objc2_image_io::*;

    let source = unsafe { CGImageSource::with_data(&CFData::from_bytes(picture), None) }.context("not a picture")?;
    let (at, frames) = unsafe { (source.primary_image_index(), source.count()) };
    let says = unsafe { source.properties_at_index(at, None) }.context("the picture is broken")?;
    let says: &CFDictionary<CFString, CFType> = unsafe { says.cast_unchecked() };
    let number = |key: &CFString| says.get(key).and_then(|n| n.downcast_ref::<CFNumber>()?.as_i64()).unwrap_or(0).max(0) as u64;
    let (width, height) = unsafe { (number(kCGImagePropertyPixelWidth), number(kCGImagePropertyPixelHeight)) };
    ensure!(width > 0 && height > 0, "the picture is broken");
    ensure!(width.saturating_mul(height) <= MOST_PIXELS, "the picture is too large");

    // As a "thumbnail" ImageIO turns it upright and makes it smaller in one go;
    // it never makes one larger.
    let longest = CFNumber::new_i64(longest.into());
    let yes = CFBoolean::new(true);
    let (always, upright, most) = unsafe {
        (kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize)
    };
    let how = CFDictionary::<CFString, CFType>::from_slices(&[always, upright, most], &[yes, yes, &longest]);
    let image = unsafe { source.thumbnail_at_index(at, Some(how.as_opaque())) }.context("the picture is broken")?;
    // Asked here, because a picture made smaller always says yes.
    let see_through = says.get(unsafe { kCGImagePropertyHasAlpha }).and_then(|a| Some(a.downcast_ref::<CFBoolean>()?.as_bool())).unwrap_or(false);
    let png = png && (see_through || picture.starts_with(b"\x89PNG"));
    let (width, height) = (CGImage::width(Some(&image)) as u32, CGImage::height(Some(&image)) as u32);
    let whole = painted(&image, width, height, png && see_through)?;
    let bytes = written(&whole, png)?;
    let part = f64::from(SMALL) / f64::from(width.max(height)).max(SMALL.into());
    let side = |n: u32| ((f64::from(n) * part).round() as u32).max(1);
    let little = painted(&whole, side(width), side(height), png && see_through)?;
    let small = written(&little, png)?;
    let about = About {
        mime: if png { "image/png" } else { "image/jpeg" }.into(),
        width,
        height,
        frames,
        size: bytes.len(),
        small: small.len(),
    };
    Ok(Made { about, bytes, small })
}

/// `image` in `width` × `height`, in the colours every phone and browser shows
/// alike; on white, or see-through.
#[cfg(target_os = "macos")]
fn painted(
    image: &objc2_core_graphics::CGImage,
    width: u32,
    height: u32,
    see_through: bool,
) -> Result<objc2_core_foundation::CFRetained<objc2_core_graphics::CGImage>> {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::*;

    let colours = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).context("no colours")?;
    let alpha = if see_through { CGImageAlphaInfo::PremultipliedLast } else { CGImageAlphaInfo::NoneSkipLast };
    // Core Graphics brings the memory along itself, and clears it.
    let paper =
        unsafe { CGBitmapContextCreate(std::ptr::null_mut(), width as usize, height as usize, 8, 0, Some(&colours), alpha.0) };
    let paper = Some(&**paper.as_ref().context("the picture is too large")?);
    let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width.into(), height.into()));
    if !see_through {
        CGContext::set_rgb_fill_color(paper, 1.0, 1.0, 1.0, 1.0);
        CGContext::fill_rect(paper, all);
    }
    CGContext::set_interpolation_quality(paper, CGInterpolationQuality::High);
    CGContext::draw_image(paper, all, Some(image));
    CGBitmapContextCreateImage(paper).context("the picture can't be drawn")
}

#[cfg(target_os = "macos")]
fn written(image: &objc2_core_graphics::CGImage, png: bool) -> Result<Vec<u8>> {
    use objc2_core_foundation::{CFDictionary, CFMutableData, CFNumber, CFString, CFType};
    use objc2_image_io::*;

    let out = CFMutableData::new(None, 0).context("no memory")?;
    let kind = CFString::from_static_str(if png { "public.png" } else { "public.jpeg" });
    let to = unsafe { CGImageDestination::with_data(&out, &kind, 1, None) }.context("the picture can't be written")?;
    // No difference to be seen, and a third of the size of 1.0.
    let quality = CFNumber::new_f64(0.9);
    let how = CFDictionary::<CFString, CFType>::from_slices(&[unsafe { kCGImageDestinationLossyCompressionQuality }], &[&quality]);
    unsafe { to.add_image(image, Some(how.as_opaque())) };
    ensure!(unsafe { to.finalize() }, "the picture can't be written");
    Ok(out.to_vec())
}

#[cfg(not(target_os = "macos"))]
fn draw(_picture: &[u8], _png: bool, _longest: u32) -> Result<Made> {
    anyhow::bail!("making pictures ready needs macOS")
}
