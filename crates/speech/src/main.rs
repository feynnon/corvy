//! Writes down what is said in a sound, with a speech model on this Mac.
//!
//!   corvy-speech transcribe FILE --model MODEL.gguf    `-` as FILE: from stdin
//!
//! Prints the text, and an empty line for a sound without words. It fails (exit
//! code) only if it can't do its work, as `crates/inbox/src/sokki.rs` wants it.
//!
//! It is a program of its own because it opens what strangers sent: `inbox` runs
//! it in a sandbox where it can read the model and nothing else
//! (`crates/inbox/src/speech.rs`), and it is gone when the text is there, with
//! all the memory it took.

mod ogg;
mod sound;

use anyhow::{bail, ensure, Context, Result};
use std::io::Read;
use std::path::Path;

/// Samples a second, as the model wants them.
const RATE: usize = 16_000;

/// Two hours, for which 460 MB are needed. What comes after them isn't written down.
const LONGEST: usize = 2 * 3600;

/// More than any network lets through.
const LARGEST: u64 = 512 << 20;

/// Longer sounds go to the model in pieces: it would take them whole, but needs more
/// memory the longer they are, and doesn't hear better.
const PIECE: usize = 30 * RATE;

fn main() {
    if let Err(e) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e:#}");
        std::process::exit(1);
    }
}

fn run(args: &[String]) -> Result<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["transcribe", file, "--model", model] => {
            let samples = sound::samples(&bytes(file)?, RATE, LONGEST)?;
            println!("{}", written(Path::new(model), &samples)?);
            Ok(())
        }
        ["help" | "--help" | "-h"] => {
            println!("corvy-speech transcribe FILE --model MODEL.gguf   what is said in a sound; - as FILE: from stdin");
            Ok(())
        }
        _ => bail!("usage: corvy-speech transcribe FILE --model MODEL.gguf"),
    }
}

fn bytes(file: &str) -> Result<Vec<u8>> {
    let from: Box<dyn Read> = if file == "-" { Box::new(std::io::stdin()) } else { Box::new(std::fs::File::open(file).context("opening the sound")?) };
    let mut all = Vec::new();
    from.take(LARGEST + 1).read_to_end(&mut all).context("reading the sound")?;
    ensure!(all.len() as u64 <= LARGEST, "the sound is too large");
    Ok(all)
}

fn written(model: &Path, samples: &[f32]) -> Result<String> {
    use transcribe_cpp::{Model, ModelOptions, RunOptions, SessionOptions};
    transcribe_cpp::disable_logging();
    transcribe_cpp::init_backends_default().context("starting the recogniser")?;
    let model = Model::load_with(model, &ModelOptions::default()).context("loading the speech model")?;
    // At most half of the Mac: somebody is working on it.
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let calm = SessionOptions { n_threads: (cores / 2).clamp(1, 4) as i32, ..Default::default() };
    let mut session = model.session_with(&calm).context("loading the speech model")?;
    let mut text = Vec::new();
    for piece in pieces(samples) {
        let heard = session.run(piece, &RunOptions::default()).context("recognising speech")?;
        text.push(heard.text.trim().to_string());
    }
    text.retain(|t| !t.is_empty());
    Ok(text.join(" "))
}

/// The sound in such pieces. Each ends where it is quietest in its last five seconds:
/// most likely between two words.
fn pieces(mut rest: &[f32]) -> Vec<&[f32]> {
    const LOOK: usize = 5 * RATE;
    const STEP: usize = RATE / 50;
    let mut out = Vec::new();
    while rest.len() > PIECE {
        let loud = |at: usize| rest[at..at + STEP].iter().map(|s| s * s).sum::<f32>();
        let quietest = (PIECE - LOOK..=PIECE - STEP).step_by(STEP).min_by(|&a, &b| loud(a).total_cmp(&loud(b)));
        let (piece, more) = rest.split_at(quietest.map_or(PIECE, |at| at + STEP / 2));
        out.push(piece);
        rest = more;
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_sound_is_cut_where_it_is_quiet() {
        let mut all: Vec<f32> = (0..70 * RATE).map(|i| (i as f32 * 0.1).sin()).collect();
        all[27 * RATE..27 * RATE + RATE / 5].fill(0.0);
        let cut = pieces(&all);
        assert!((27 * RATE..27 * RATE + RATE / 5).contains(&cut[0].len()));
        assert!(cut.iter().all(|p| !p.is_empty() && p.len() <= PIECE));
        assert_eq!(cut.concat(), all);
        assert_eq!(pieces(&all[..PIECE]).len(), 1);
        assert!(pieces(&[]).is_empty());
    }
}
