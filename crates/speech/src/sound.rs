//! Any sound macOS can read, as samples: one channel, `rate` of them a second.
//! It is read from memory, so that the sandbox needs no files. `inbox` reads the
//! voice messages that are passed on with the same code (`heard` in its lib.rs).

use anyhow::{ensure, Result};

/// What comes after `longest` seconds is left out: a small file can say that it
/// lasts for days.
pub fn samples(file: &[u8], rate: usize, longest: usize) -> Result<Vec<f32>> {
    ensure!(!file.is_empty(), "an empty file");
    let caf = super::ogg::as_caf(file)?;
    os::read(caf.as_deref().unwrap_or(file), rate, longest * rate)
}

#[cfg(target_os = "macos")]
mod os {
    use anyhow::{bail, ensure, Result};
    use objc2_audio_toolbox as at;
    use objc2_core_audio_types::{
        kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM, AudioBuffer, AudioBufferList, AudioStreamBasicDescription,
    };
    use std::ffi::c_void;
    use std::ptr::{null_mut, NonNull};

    /// Samples a second: a telephone has 8000. With fewer, a small file would become a
    /// very large sound.
    const RATES: std::ops::RangeInclusive<f64> = 4_000.0..=400_000.0;

    fn check(status: i32, what: &str) -> Result<()> {
        match status {
            0 => Ok(()),
            s => bail!("{what} failed ({s})"),
        }
    }

    unsafe extern "C-unwind" fn give(file: NonNull<c_void>, at: i64, want: u32, to: NonNull<c_void>, given: NonNull<u32>) -> i32 {
        // SAFETY: `file` is the slice `read` lent for as long as the sound is open.
        let file: &[u8] = unsafe { file.cast::<&[u8]>().as_ref() };
        let rest = usize::try_from(at).ok().and_then(|at| file.get(at..)).unwrap_or_default();
        let n = rest.len().min(want as usize);
        // SAFETY: there is room for `want` bytes, and `n` is no more than that.
        unsafe {
            std::ptr::copy_nonoverlapping(rest.as_ptr(), to.cast().as_ptr(), n);
            given.write(n as u32);
        }
        0
    }

    unsafe extern "C-unwind" fn size(file: NonNull<c_void>) -> i64 {
        // SAFETY: as in `give`.
        unsafe { file.cast::<&[u8]>().as_ref() }.len() as i64
    }

    struct Bytes(at::AudioFileID);
    impl Drop for Bytes {
        fn drop(&mut self) {
            // SAFETY: open since it was made, closed only here.
            unsafe { at::AudioFileClose(self.0) };
        }
    }

    struct Sound(at::ExtAudioFileRef);
    impl Drop for Sound {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe { at::ExtAudioFileDispose(self.0) };
        }
    }

    pub fn read(file: &[u8], rate: usize, most: usize) -> Result<Vec<f32>> {
        let mut lent = file;
        let mut raw: at::AudioFileID = null_mut();
        // SAFETY: `lent` outlives `bytes` and `sound`, which are dropped before it.
        check(unsafe { at::AudioFileOpenWithCallbacks(NonNull::from(&mut lent).cast(), Some(give), None, Some(size), None, 0, NonNull::from(&mut raw)) }, "opening the sound")?;
        let bytes = Bytes(raw);
        let mut raw: at::ExtAudioFileRef = null_mut();
        // SAFETY: `bytes` is open and outlives `sound`.
        check(unsafe { at::ExtAudioFileWrapAudioFileID(bytes.0, false, NonNull::from(&mut raw)) }, "opening the sound")?;
        let sound = Sound(raw);

        // SAFETY: plain numbers, for which zeros are fine.
        let mut is: AudioStreamBasicDescription = unsafe { std::mem::zeroed() };
        let mut room = size_of_val(&is) as u32;
        // SAFETY: `is` has room for `room` bytes.
        check(unsafe { at::ExtAudioFileGetProperty(sound.0, at::kExtAudioFileProperty_FileDataFormat, NonNull::from(&mut room), NonNull::from(&mut is).cast()) }, "reading the sound")?;
        // All channels, or macOS would leave out all but the first.
        let channels = is.mChannelsPerFrame as usize;
        ensure!((1..=8).contains(&channels), "a sound with {channels} channels");
        ensure!(RATES.contains(&is.mSampleRate), "a sound with {} samples a second", is.mSampleRate);
        let frame = 4 * channels as u32;
        let want = AudioStreamBasicDescription {
            mSampleRate: rate as f64,
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
            mBytesPerPacket: frame,
            mFramesPerPacket: 1,
            mBytesPerFrame: frame,
            mChannelsPerFrame: channels as u32,
            mBitsPerChannel: 32,
            mReserved: 0,
        };
        // SAFETY: the size is that of `want`, which is only read.
        check(unsafe { at::ExtAudioFileSetProperty(sound.0, at::kExtAudioFileProperty_ClientDataFormat, size_of_val(&want) as u32, NonNull::from(&want).cast()) }, "reading the sound")?;

        let mut some = vec![0f32; rate * channels];
        let mut all = Vec::new();
        while all.len() < most {
            let mut n = rate as u32;
            let mut list = AudioBufferList {
                mNumberBuffers: 1,
                mBuffers: [AudioBuffer { mNumberChannels: channels as u32, mDataByteSize: size_of_val(&some[..]) as u32, mData: some.as_mut_ptr().cast() }],
            };
            // SAFETY: `list` points into `some`, which has room for `n` frames.
            let status = unsafe { at::ExtAudioFileRead(sound.0, NonNull::from(&mut n), NonNull::from(&mut list)) };
            // Broken in the middle: what came before it is worth writing down.
            if status != 0 && !all.is_empty() {
                break;
            }
            check(status, "reading the sound")?;
            if n == 0 {
                break;
            }
            all.extend(some[..n as usize * channels].chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
        }
        Ok(all)
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    pub fn read(_: &[u8], _: usize, _: usize) -> anyhow::Result<Vec<f32>> {
        anyhow::bail!("reading sounds needs macOS")
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    const RATE: usize = 16_000;
    const LONGEST: usize = 2 * 3600;

    const TONE: &[u8] = include_bytes!("../../inbox/tests/tone.ogg");

    #[test]
    fn a_voice_message_becomes_samples() {
        let all = samples(TONE, RATE, LONGEST).unwrap();
        assert!((RATE..RATE + RATE / 10).contains(&all.len()), "{}", all.len());
        let middle = &all[RATE / 4..RATE / 2];
        let power = (middle.iter().map(|s| s * s).sum::<f32>() / middle.len() as f32).sqrt();
        assert!((0.01..1.0).contains(&power), "{power}");
    }

    /// `bytes`: a sample has one or two.
    fn wav(rate: u32, channels: u16, bytes: u16, data: &[u8]) -> Vec<u8> {
        let mut wav = b"RIFF".to_vec();
        wav.extend((data.len() as u32 + 36).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        wav.extend(channels.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * u32::from(channels * bytes)).to_le_bytes());
        wav.extend((channels * bytes).to_le_bytes());
        wav.extend((bytes * 8).to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        wav
    }

    // Silence on the left, sound on the right: it must be heard.
    #[test]
    fn both_channels_count() {
        let data: Vec<u8> = (0..RATE).flat_map(|i| [0, ((i as f32 * 0.2).sin() * 16000.0) as i16]).flat_map(i16::to_le_bytes).collect();
        let all = samples(&wav(RATE as u32, 2, 2, &data), RATE, LONGEST).unwrap();
        assert_eq!(all.len(), RATE);
        assert!(all.iter().any(|s| s.abs() > 0.2));
    }

    /// With 8 samples a second, 29 KB would be an hour of sound, and 5 GB on the way there.
    #[test]
    fn a_small_file_cannot_become_a_huge_sound() {
        let why = samples(&wav(8, 1, 1, &[128; 29_000]), RATE, LONGEST).unwrap_err().to_string();
        assert!(why.contains("8 samples a second"), "{why}");
        assert_eq!(samples(&wav(8_000, 1, 1, &[128; 8_000]), RATE, LONGEST).unwrap().len().div_ceil(RATE), 1, "a telephone has so many");
        // Three hours: the first two are written down.
        let long = samples(&wav(4_000, 1, 1, &vec![128; 3 * 3600 * 4_000]), RATE, LONGEST).unwrap();
        assert!((LONGEST * RATE..=(LONGEST + 1) * RATE).contains(&long.len()), "{}", long.len());
    }

    #[test]
    fn what_is_no_sound_is_an_error() {
        for file in [&b""[..], b"hello", b"OggS and nothing", &[0; 4096]] {
            assert!(samples(file, RATE, LONGEST).is_err());
        }
        let half = samples(&TONE[..TONE.len() / 2], RATE, LONGEST).unwrap();
        assert!(half.len() < RATE);
    }
}
