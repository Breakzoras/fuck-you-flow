//! The recording, on disk while it is being made.
//!
//! A dictation lives in memory until the key is let go. If the app is closed
//! or crashes in the middle of a long one, everything said so far used to be
//! gone: the recovery copy (`last.wav`) is written only after the recording
//! stops. Now every part of a dictation is also written to a WAV file in the
//! recovery folder every two seconds, and the header is brought up to date each
//! time, so the file can be played or transcribed whatever moment the app dies.
//!
//! A dictation that ends normally (written, cancelled, dropped) removes its
//! files. Files still there when the app starts belong to a dictation that was
//! cut short: they move to `recovery/interrupted`, and the home page offers to
//! turn them into text with the same code as "Sound file to text".

use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;

/// How often the level task writes what was heard since the last time.
pub const FLUSH_EVERY_TICKS: u32 = 60; // 60 x 33 ms, about two seconds

/// Shorter than this is not worth offering back: a key tapped by mistake.
const MIN_SECONDS: f32 = 2.0;

/// Interrupted recordings nobody turned into text are removed after a week.
const KEEP_FOR: Duration = Duration::from_secs(7 * 24 * 3600);

fn spool_dir() -> PathBuf {
    crate::paths::recovery_dir()
}

pub fn interrupted_dir() -> PathBuf {
    crate::paths::recovery_dir().join("interrupted")
}

fn file_name(gen: u64, part_ms: u64) -> String {
    format!("spool-{gen}-{part_ms}.wav")
}

fn is_spool(name: &str, gen: Option<u64>) -> bool {
    match gen {
        Some(g) => name.starts_with(&format!("spool-{g}-")) && name.ends_with(".wav"),
        None => name.starts_with("spool-") && name.ends_with(".wav"),
    }
}

/// One part of one dictation, being written.
pub struct Spool {
    writer: Option<hound::WavWriter<BufWriter<fs::File>>>,
    /// Samples of the recording already in the file.
    pub written: usize,
}

impl Spool {
    /// Opens the file for part `part_ms` (where the part starts, in ms) of
    /// dictation `gen`. A disk that refuses gives a spool that writes nothing:
    /// the dictation itself never depends on it.
    pub fn create(gen: u64, part_ms: u64) -> Spool {
        Self::create_in(&spool_dir(), gen, part_ms)
    }

    fn create_in(dir: &Path, gen: u64, part_ms: u64) -> Spool {
        let spec = hound::WavSpec { channels: 1, sample_rate: crate::audio::TARGET_RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let writer = fs::create_dir_all(dir)
            .map_err(|e| e.to_string())
            .and_then(|_| hound::WavWriter::create(dir.join(file_name(gen, part_ms)), spec).map_err(|e| e.to_string()));
        match writer {
            Ok(w) => Spool { writer: Some(w), written: 0 },
            Err(e) => {
                tracing::warn!("the recording is not written to disk as it goes: {e}");
                Spool { writer: None, written: 0 }
            }
        }
    }

    /// Adds samples and brings the header up to date, so the file is a
    /// complete WAV after every call.
    pub fn append(&mut self, samples: &[f32]) {
        self.written += samples.len();
        let Some(w) = self.writer.as_mut() else { return };
        let mut failed = false;
        for &s in samples {
            if w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16).is_err() {
                failed = true;
                break;
            }
        }
        if failed || w.flush().is_err() {
            tracing::warn!("writing the recording to disk failed; it goes on in memory only");
            self.writer = None;
        }
    }
}

/// Removes the files of dictation `gen`: it ended, one way or another, with
/// the app still running.
pub fn remove(gen: u64) {
    remove_in(&spool_dir(), gen);
}

fn remove_in(dir: &Path, gen: u64) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if is_spool(&e.file_name().to_string_lossy(), Some(gen)) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// At start-up, before any dictation: moves the files of a dictation that was
/// cut short to the interrupted folder, drops tiny ones and old ones. Returns
/// how many were kept.
pub fn rescue_leftovers() -> usize {
    rescue_in(&spool_dir(), &interrupted_dir(), SystemTime::now())
}

fn seconds_in(path: &Path) -> f32 {
    hound::WavReader::open(path).map(|r| r.duration() as f32 / r.spec().sample_rate.max(1) as f32).unwrap_or(0.0)
}

fn rescue_in(dir: &Path, into: &Path, now: SystemTime) -> usize {
    let mut kept = 0;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !is_spool(&name, None) {
                continue;
            }
            let path = e.path();
            if seconds_in(&path) < MIN_SECONDS {
                let _ = fs::remove_file(&path);
                continue;
            }
            let when = e.metadata().and_then(|m| m.modified()).unwrap_or(now);
            let stamp = chrono::DateTime::<chrono::Local>::from(when).format("%Y-%m-%d_%H-%M-%S");
            let target = into.join(format!("interrupted-{stamp}-{name}"));
            if fs::create_dir_all(into).is_ok() && fs::rename(&path, &target).is_ok() {
                tracing::warn!("a dictation was cut short; its recording is kept as {}", target.display());
                crate::journal::warn("record.interrupted_kept", serde_json::json!({ "seconds": seconds_in(&target) }));
                kept += 1;
            }
        }
    }
    // A week is enough to notice; after that the sound only takes room.
    if let Ok(rd) = fs::read_dir(into) {
        for e in rd.flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| now.duration_since(m).ok()).map(|age| age > KEEP_FOR).unwrap_or(false);
            if old {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    kept
}

#[derive(Debug, Clone, Serialize)]
pub struct Interrupted {
    pub path: String,
    pub seconds: f32,
    /// When it was last written, RFC 3339.
    pub at: String,
}

/// The interrupted recordings waiting, newest first.
pub fn list() -> Vec<Interrupted> {
    list_in(&interrupted_dir())
}

fn list_in(dir: &Path) -> Vec<Interrupted> {
    let mut out: Vec<(SystemTime, Interrupted)> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("wav") {
                continue;
            }
            let when = e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((when, Interrupted { path: path.to_string_lossy().to_string(), seconds: seconds_in(&path), at: chrono::DateTime::<chrono::Utc>::from(when).to_rfc3339() }));
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, i)| i).collect()
}

/// Deletes one interrupted recording. Only a file inside the interrupted
/// folder: the path comes from the page.
pub fn discard(path: &str) -> Result<(), String> {
    discard_in(&interrupted_dir(), path)
}

fn discard_in(dir: &Path, path: &str) -> Result<(), String> {
    let p = Path::new(path);
    let inside = p.parent().and_then(|d| d.canonicalize().ok()) == dir.canonicalize().ok() && p.extension().and_then(|x| x.to_str()) == Some("wav");
    if !inside {
        return Err("not an interrupted recording".into());
    }
    fs::remove_file(p).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fyf-spool-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn tone(secs: f32) -> Vec<f32> {
        (0..(secs * 16_000.0) as usize).map(|i| ((i as f32) * 0.05).sin() * 0.3).collect()
    }

    #[test]
    fn the_file_is_a_whole_wav_after_every_append() {
        let d = tmp("whole");
        let mut s = Spool::create_in(&d, 7, 0);
        s.append(&tone(1.0));
        // read while the writer is still open, as after a crash
        let path = d.join(file_name(7, 0));
        assert!((seconds_in(&path) - 1.0).abs() < 0.01);
        s.append(&tone(1.5));
        assert!((seconds_in(&path) - 2.5).abs() < 0.01);
        assert_eq!(s.written, 40_000);
        drop(s);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_ended_dictation_removes_only_its_own_files() {
        let d = tmp("remove");
        let mut a = Spool::create_in(&d, 1, 0);
        let mut b = Spool::create_in(&d, 1, 1_200_000);
        let mut other = Spool::create_in(&d, 2, 0);
        for s in [&mut a, &mut b, &mut other] {
            s.append(&tone(0.5));
        }
        drop((a, b, other));
        remove_in(&d, 1);
        let left: Vec<String> = fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(left, vec![file_name(2, 0)]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn leftovers_are_kept_unless_tiny_and_listed_newest_first() {
        let d = tmp("rescue");
        let into = d.join("interrupted");
        let mut long = Spool::create_in(&d, 3, 0);
        long.append(&tone(3.0));
        let mut tiny = Spool::create_in(&d, 4, 0);
        tiny.append(&tone(0.5));
        drop((long, tiny));
        fs::write(d.join("last.wav"), b"not ours").unwrap();
        assert_eq!(rescue_in(&d, &into, SystemTime::now()), 1);
        assert!(d.join("last.wav").exists(), "the retry copy is not touched");
        let listed = list_in(&into);
        assert_eq!(listed.len(), 1);
        assert!((listed[0].seconds - 3.0).abs() < 0.01);
        assert!(listed[0].path.contains("spool-3-0"));
        // nothing of dictation 4 is left anywhere
        assert!(!d.join(file_name(4, 0)).exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn old_interrupted_recordings_go_after_a_week() {
        let d = tmp("old");
        let into = d.join("interrupted");
        let mut s = Spool::create_in(&d, 5, 0);
        s.append(&tone(3.0));
        drop(s);
        rescue_in(&d, &into, SystemTime::now());
        assert_eq!(list_in(&into).len(), 1);
        rescue_in(&d, &into, SystemTime::now() + Duration::from_secs(8 * 24 * 3600));
        assert!(list_in(&into).is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn discard_refuses_a_file_outside_the_folder() {
        let d = tmp("discard");
        let into = d.join("interrupted");
        fs::create_dir_all(&into).unwrap();
        let outside = d.join("keep.wav");
        fs::write(&outside, b"x").unwrap();
        assert!(discard_in(&into, &outside.to_string_lossy()).is_err());
        assert!(outside.exists());
        let inside = into.join("interrupted-a.wav");
        fs::write(&inside, b"x").unwrap();
        assert!(discard_in(&into, &inside.to_string_lossy()).is_ok());
        assert!(!inside.exists());
        let _ = fs::remove_dir_all(&d);
    }
}
