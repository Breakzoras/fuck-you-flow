//! Turns down what is playing while the user speaks, and brings it back up
//! slowly after (0.9.25).
//!
//! It goes through the per-app volume of Windows, the same sliders the Volume
//! Mixer shows: Spotify, a browser with a YouTube tab, a video player. Each
//! app that plays sound at that moment drops to `DUCK_LEVEL` of its own volume
//! in a short fade, and fades back to where it was once the recording ends.
//! The user still hears the music, and the microphone hears it a lot less.
//! This app's own sounds (the start and stop tones) are left alone, and so
//! are Windows' system sounds.
//!
//! An app whose volume the user moved during the recording is left where they
//! put it: the fade back only touches a volume that is still what this app set.
//!
//! All of it runs on one thread of its own, which keeps the volume handles and
//! owns the fades: the system can take a moment to answer, and the recording
//! must not wait for it. A new recording that starts during the fade back
//! stops it there and turns the music down again from where it is, keeping the
//! volume from before the first recording as the one to return to.

/// The share of its own volume an app keeps while the user speaks.
pub const DUCK_LEVEL: f32 = 0.15;
/// How long the music takes to go down when a recording starts.
const FADE_OUT_MS: u64 = 250;
/// How long the music takes to come back up after the recording.
const FADE_IN_MS: u64 = 1200;
/// One step of a fade.
const STEP_MS: u64 = 40;

/// The volume an app has at a point of the fade back, 0.0 to 1.0. It rises
/// slowly at first and faster at the end, which the ear hears as an even rise.
pub fn fade_in_value(from: f32, to: f32, progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    from + (to - from) * t * t
}

/// Whether the user moved an app's volume while it was turned down: then it
/// is theirs, and the fade back leaves it alone.
pub fn moved_by_user(now: f32, set_by_us: f32) -> bool {
    (now - set_by_us).abs() > 0.02
}

#[cfg(windows)]
mod win {
    use super::{fade_in_value, moved_by_user, DUCK_LEVEL, FADE_IN_MS, FADE_OUT_MS, STEP_MS};
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
    use std::sync::OnceLock;
    use std::time::Duration;
    use windows::core::Interface;
    use windows::Win32::Foundation::S_OK;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};

    enum Cmd {
        Down,
        Up,
        UpNow(Sender<()>),
    }

    /// An app turned down by this one.
    struct Ducked {
        /// The session's instance id: the same app playing on keeps it.
        key: String,
        app: u32,
        vol: ISimpleAudioVolume,
        /// Its volume before the first recording turned it down.
        original: f32,
        /// What this app last set it to.
        set: f32,
        /// Where the current fade started.
        from: f32,
    }

    fn sender() -> &'static Sender<Cmd> {
        static TX: OnceLock<Sender<Cmd>> = OnceLock::new();
        TX.get_or_init(|| {
            let (tx, rx) = channel();
            if let Err(e) = std::thread::Builder::new().name("media-duck".into()).spawn(move || run(rx)) {
                tracing::warn!("media: could not start the volume thread: {e}");
            }
            tx
        })
    }

    fn run(rx: Receiver<Cmd>) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut ducked: Vec<Ducked> = Vec::new();
        let mut next: Option<Cmd> = None;
        loop {
            let cmd = match next.take() {
                Some(c) => c,
                None => match rx.recv() {
                    Ok(c) => c,
                    Err(_) => return,
                },
            };
            match cmd {
                Cmd::Down => turn_down(&mut ducked),
                Cmd::Up => next = fade_back(&mut ducked, &rx),
                Cmd::UpNow(done) => {
                    for d in ducked.drain(..) {
                        if volume(&d).is_some_and(|now| !moved_by_user(now, d.set)) {
                            put(&d, d.original);
                        }
                    }
                    let _ = done.send(());
                }
            }
        }
    }

    /// The sessions that play sound right now, on every active output, other
    /// than this app's and the system sounds: (instance id, process id, volume).
    pub(super) fn playing() -> Vec<(String, u32, ISimpleAudioVolume)> {
        let mut out = Vec::new();
        let me = std::process::id();
        unsafe {
            let Ok(devices) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return out };
            let Ok(list) = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return out };
            for d in 0..list.GetCount().unwrap_or(0) {
                let Ok(device) = list.Item(d) else { continue };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
                for i in 0..sessions.GetCount().unwrap_or(0) {
                    let Ok(s) = sessions.GetSession(i) else { continue };
                    if s.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let Ok(s2) = s.cast::<IAudioSessionControl2>() else { continue };
                    let app = s2.GetProcessId().unwrap_or(0);
                    if app == me || s2.IsSystemSoundsSession() == S_OK {
                        continue;
                    }
                    let key = match s2.GetSessionInstanceIdentifier() {
                        Ok(p) if !p.is_null() => {
                            let k = p.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(p.0 as *const _));
                            k
                        }
                        _ => continue,
                    };
                    let Ok(vol) = s.cast::<ISimpleAudioVolume>() else { continue };
                    if vol.GetMute().map(|m| m.as_bool()).unwrap_or(false) {
                        continue;
                    }
                    out.push((key, app, vol));
                }
            }
        }
        out
    }

    fn volume(d: &Ducked) -> Option<f32> {
        unsafe { d.vol.GetMasterVolume().ok() }
    }

    fn put(d: &Ducked, v: f32) -> bool {
        unsafe { d.vol.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null()).is_ok() }
    }

    fn turn_down(ducked: &mut Vec<Ducked>) {
        let mut moving: Vec<usize> = Vec::new();
        for (key, app, vol) in playing() {
            let now = unsafe { vol.GetMasterVolume().unwrap_or(1.0) };
            match ducked.iter().position(|d| d.key == key) {
                // Still coming back from the last recording: the volume to
                // return to stays the one from before it, unless the user
                // moved it meanwhile.
                Some(i) => {
                    let d = &mut ducked[i];
                    if moved_by_user(now, d.set) {
                        d.original = now;
                    }
                    d.vol = vol;
                    d.from = now;
                    moving.push(i);
                }
                None if now > 0.0 => {
                    ducked.push(Ducked { key, app, vol, original: now, set: now, from: now });
                    moving.push(ducked.len() - 1);
                }
                None => {}
            }
        }
        if moving.is_empty() {
            return;
        }
        let steps = (FADE_OUT_MS / STEP_MS).max(1);
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            for &i in &moving {
                let d = &mut ducked[i];
                let v = d.from + (d.original * DUCK_LEVEL - d.from) * t;
                if put(d, v) {
                    d.set = v;
                }
            }
            std::thread::sleep(Duration::from_millis(STEP_MS));
        }
        let apps: Vec<u32> = moving.iter().map(|&i| ducked[i].app).collect();
        tracing::info!("media: {} app(s) down to {}% while the user speaks (pids {apps:?})", apps.len(), (DUCK_LEVEL * 100.0).round() as u32);
    }

    /// Brings every turned-down app back up. Returns a command that arrived
    /// meanwhile (a new recording), which stops the fade where it is.
    fn fade_back(ducked: &mut Vec<Ducked>, rx: &Receiver<Cmd>) -> Option<Cmd> {
        for d in ducked.iter_mut() {
            d.from = d.set;
        }
        let steps = (FADE_IN_MS / STEP_MS).max(1);
        for s in 1..=steps {
            if ducked.is_empty() {
                return None;
            }
            // An app the user moved is theirs now, and one that went away
            // cannot be set.
            ducked.retain(|d| volume(d).is_some_and(|now| !moved_by_user(now, d.set)));
            let t = s as f32 / steps as f32;
            for d in ducked.iter_mut() {
                let v = fade_in_value(d.from, d.original, t);
                if put(d, v) {
                    d.set = v;
                }
            }
            match rx.recv_timeout(Duration::from_millis(STEP_MS)) {
                Ok(cmd) => return Some(cmd),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if !ducked.is_empty() {
            tracing::info!("media: {} app(s) back to their volume", ducked.len());
        }
        ducked.clear();
        None
    }

    pub fn begin() {
        let _ = sender().send(Cmd::Down);
    }

    pub fn end() {
        let _ = sender().send(Cmd::Up);
    }

    pub fn end_now() {
        let (tx, rx) = channel();
        if sender().send(Cmd::UpNow(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(3));
        }
    }
}

/// The recording started: turn down whatever plays, when the setting asks for it.
pub fn begin(enabled: bool) {
    #[cfg(windows)]
    if enabled {
        win::begin();
    }
    #[cfg(not(windows))]
    let _ = enabled;
}

/// The recording ended, kept or thrown away: bring back up what `begin`
/// turned down. Safe to call when nothing was turned down, and more than once.
pub fn end() {
    #[cfg(windows)]
    win::end();
}

/// The app is closing: put every volume back at once, and wait for it.
pub fn end_now() {
    #[cfg(windows)]
    win::end_now();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fade_back_starts_slow_and_ends_where_it_was() {
        let from = 0.8 * DUCK_LEVEL;
        assert_eq!(fade_in_value(from, 0.8, 0.0), from);
        assert!((fade_in_value(from, 0.8, 1.0) - 0.8).abs() < 1e-6);
        let half = fade_in_value(from, 0.8, 0.5);
        assert!(half > from && half < (from + 0.8) / 2.0, "{half}");
        assert!((fade_in_value(from, 0.8, 7.0) - 0.8).abs() < 1e-6);
    }

    #[test]
    fn a_volume_the_user_moved_is_left_alone() {
        assert!(!moved_by_user(0.12, 0.12));
        assert!(!moved_by_user(0.125, 0.12));
        assert!(moved_by_user(0.5, 0.12));
        assert!(moved_by_user(0.0, 0.12));
    }

    /// Lists the apps that play sound now with their volume, changing
    /// nothing. Run by hand with `--ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn lists_what_plays() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let t = std::time::Instant::now();
        let list = super::win::playing();
        for (key, app, vol) in &list {
            let v = unsafe { vol.GetMasterVolume().unwrap_or(-1.0) };
            println!("pid {app} volume {v:.2} {}", key.split('|').last().unwrap_or(""));
        }
        println!("{} playing in {} ms", list.len(), t.elapsed().as_millis());
    }

    /// Turns what plays down for two seconds and back up, printing the volume
    /// along the way. Changes the volume for real: run by hand only, with
    /// `--ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn turns_down_and_back_up_live() {
        let read = || {
            super::win::playing().iter().map(|(_, app, v)| (*app, unsafe { v.GetMasterVolume().unwrap_or(-1.0) })).collect::<Vec<_>>()
        };
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let before = read();
        println!("before {before:?}");
        begin(true);
        std::thread::sleep(std::time::Duration::from_millis(600));
        println!("down {:?}", read());
        std::thread::sleep(std::time::Duration::from_millis(1400));
        end();
        std::thread::sleep(std::time::Duration::from_millis(600));
        println!("half way up {:?}", read());
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let after = read();
        println!("after {after:?}");
        for ((a, v0), (b, v1)) in before.iter().zip(after.iter()) {
            assert_eq!(a, b);
            assert!((v0 - v1).abs() < 0.01, "{a}: {v0} -> {v1}");
        }
    }
}
