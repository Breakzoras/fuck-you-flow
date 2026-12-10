//! Two short soft tones: one when the recording starts, one when it stops.
//!
//! The setting `play_sounds` existed since the early versions, on by default,
//! but nothing played a sound. With push-to-talk and the eyes elsewhere, the
//! ear is the only way to know the app heard the key.
//!
//! The tones are made here, once, as small WAV files in memory and handed to
//! Windows with `PlaySound` (asynchronous: the dictation never waits for them).
//! They are quiet and short so the microphone, which is already open, takes in
//! as little of them as possible.

use std::sync::OnceLock;

const RATE: u32 = 22_050;
/// Peak loudness, out of 1.0. Soft on purpose.
const VOLUME: f32 = 0.18;

/// A tone made of notes played one after the other: (frequency Hz, ms).
fn tone(notes: &[(f32, u32)]) -> Vec<u8> {
    let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut w = hound::WavWriter::new(&mut cursor, spec).expect("wav writer");
        for &(freq, ms) in notes {
            let n = (RATE * ms / 1000) as usize;
            // 8 ms fade in and out per note: no click at the edges.
            let fade = (RATE as usize * 8 / 1000).min(n / 2).max(1);
            for i in 0..n {
                let env = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
                let v = (2.0 * std::f32::consts::PI * freq * i as f32 / RATE as f32).sin() * VOLUME * env;
                w.write_sample((v * 32767.0) as i16).expect("wav sample");
            }
        }
        w.finalize().expect("wav finalize");
    }
    cursor.into_inner()
}

fn start_tone() -> &'static [u8] {
    static T: OnceLock<Vec<u8>> = OnceLock::new();
    // Going up: "listening".
    T.get_or_init(|| tone(&[(660.0, 55), (880.0, 70)]))
}

fn stop_tone() -> &'static [u8] {
    static T: OnceLock<Vec<u8>> = OnceLock::new();
    // Going down: "done".
    T.get_or_init(|| tone(&[(880.0, 55), (660.0, 70)]))
}

pub fn play_start(enabled: bool) {
    if enabled {
        play(start_tone());
    }
}

pub fn play_stop(enabled: bool) {
    if enabled {
        play(stop_tone());
    }
}

#[cfg(windows)]
fn play(wav: &'static [u8]) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SND_MEMORY reads the bytes while it plays, so they must outlive the
    // call: they are static.
    let ok = unsafe { PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    if !ok.as_bool() {
        tracing::debug!("the start/stop tone did not play");
    }
}

#[cfg(not(windows))]
fn play(_wav: &'static [u8]) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_are_short_soft_wavs() {
        for t in [start_tone(), stop_tone()] {
            let r = hound::WavReader::new(std::io::Cursor::new(t.to_vec())).unwrap();
            let secs = r.duration() as f32 / r.spec().sample_rate as f32;
            assert!(secs > 0.1 && secs < 0.2, "{secs}");
            let peak = r.into_samples::<i16>().map(|s| s.unwrap().unsigned_abs()).max().unwrap();
            assert!(peak as f32 <= VOLUME * 32767.0 + 1.0);
            assert!(peak > 1000);
        }
    }

    #[test]
    fn the_two_tones_differ() {
        assert_ne!(start_tone(), stop_tone());
    }
}
