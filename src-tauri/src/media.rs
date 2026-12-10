//! Pauses what is playing while the user speaks, and plays it again after
//! (0.9.25).
//!
//! It goes through the media sessions of Windows, the same ones the volume
//! flyout shows: Spotify, a YouTube tab, a video player. Only sessions that
//! were playing are paused, and only those are started again, and only if they
//! are still paused then: a song the user had stopped on purpose stays stopped,
//! and one they started again by hand is left alone. Muting the speakers
//! instead would also silence the start and stop tones, and a mute left behind
//! by a crash outlives the app; a pause left behind is one click.
//!
//! Both calls happen off the recording path, on threads of their own: the
//! system can take a moment to answer, and the recording must not wait for it.

#[cfg(windows)]
mod win {
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    /// A recording is going on and wants quiet. Set and cleared on the
    /// recording path itself, so a pause that comes late can see that the
    /// recording already ended.
    static WANTED: AtomicBool = AtomicBool::new(false);
    /// What this app paused, waiting to be played again.
    static PAUSED: Mutex<Vec<Session>> = Mutex::new(Vec::new());

    fn status(s: &Session) -> Option<Status> {
        s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()
    }

    fn pause_playing() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut paused = PAUSED.lock();
        if !WANTED.load(Ordering::SeqCst) {
            return;
        }
        let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) else {
            tracing::debug!("media: the session manager did not answer");
            return;
        };
        let Ok(sessions) = manager.GetSessions() else { return };
        let n = sessions.Size().unwrap_or(0);
        for i in 0..n {
            if !WANTED.load(Ordering::SeqCst) {
                break;
            }
            let Ok(s) = sessions.GetAt(i) else { continue };
            if status(&s) != Some(Status::Playing) {
                continue;
            }
            let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            if s.TryPauseAsync().and_then(|op| op.join()).unwrap_or(false) {
                tracing::info!("media: paused {app} while the user speaks");
                paused.push(s);
            }
        }
        // The recording ended while this ran, and the resume may have given up
        // waiting for it: play back here what was paused too late.
        if !WANTED.load(Ordering::SeqCst) {
            play_list(&mut paused);
        }
    }

    fn play_paused(wait: Duration) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // A pause that hangs in the system must not keep this thread forever;
        // whatever it pauses after this is played back by the pause itself.
        let Some(mut paused) = PAUSED.try_lock_for(wait) else {
            tracing::warn!("media: the pause did not finish in time; it plays back what it paused itself");
            return;
        };
        // A new recording already started: the music stays off for it, and its
        // end plays it again.
        if WANTED.load(Ordering::SeqCst) {
            return;
        }
        play_list(&mut paused);
    }

    fn play_list(paused: &mut Vec<Session>) {
        for s in paused.drain(..) {
            let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            if status(&s) != Some(Status::Paused) {
                tracing::info!("media: {app} is no longer paused, left as it is");
                continue;
            }
            let played = s.TryPlayAsync().and_then(|op| op.join()).unwrap_or(false);
            tracing::info!("media: {app} {}", if played { "playing again" } else { "did not start again" });
        }
    }

    pub fn begin() {
        WANTED.store(true, Ordering::SeqCst);
        std::thread::spawn(pause_playing);
    }

    pub fn end() {
        // Cleared first: a pause still on its way sees it and stops, and
        // whatever it already paused waits in the list for the line below.
        if WANTED.swap(false, Ordering::SeqCst) {
            std::thread::spawn(|| play_paused(Duration::from_secs(5)));
        }
    }

    /// For the app closing: no thread to outlive it, the music plays again
    /// before the process ends.
    pub fn end_now() {
        WANTED.store(false, Ordering::SeqCst);
        // On its own thread: the caller is the window thread, whose COM mode
        // does not suit these calls. Waited for, up to three seconds.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            play_paused(Duration::from_secs(2));
            let _ = tx.send(());
        });
        let _ = rx.recv_timeout(Duration::from_secs(3));
    }
}

/// The recording started: pause whatever plays, when the setting asks for it.
pub fn begin(enabled: bool) {
    #[cfg(windows)]
    if enabled {
        win::begin();
    }
    #[cfg(not(windows))]
    let _ = enabled;
}

/// The recording ended, kept or thrown away: play again what `begin` paused.
/// Safe to call when nothing was paused, and more than once.
pub fn end() {
    #[cfg(windows)]
    win::end();
}

/// The app is closing: play again what `begin` paused, and wait for it.
pub fn end_now() {
    #[cfg(windows)]
    win::end_now();
}

#[cfg(all(test, windows))]
mod tests {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;

    /// Asks Windows for the media sessions and changes nothing. Shows that the
    /// call answers on this machine; run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn the_session_manager_answers() {
        let t = std::time::Instant::now();
        let manager = Manager::RequestAsync().and_then(|op| op.join()).expect("manager");
        let sessions = manager.GetSessions().expect("sessions");
        let n = sessions.Size().unwrap();
        for i in 0..n {
            let s = sessions.GetAt(i).unwrap();
            let status = s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).map(|x| x.0).unwrap_or(-1);
            println!("session {i}: {} status {status}", s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default());
        }
        println!("{n} sessions in {} ms", t.elapsed().as_millis());
    }
}
