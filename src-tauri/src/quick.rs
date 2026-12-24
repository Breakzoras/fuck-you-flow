//! Quick history: the recent dictations in a small window, over whatever the
//! user is working in.
//!
//! A sentence said an hour ago was two windows away: open the dashboard, find
//! the row, copy, go back, paste. One shortcut now brings the list up where
//! the user is; they type a word of it, press Enter, and it is written into
//! the window they came from.
//!
//! The window is made the first time it is asked for. A hidden one from the
//! start would hold its memory on every computer, also where nobody uses it.

use std::sync::atomic::{AtomicU32, Ordering};

use parking_lot::Mutex;
use tauri::{Emitter, Manager, PhysicalPosition};

use crate::insertion::{self, Target};

const LABEL: &str = "quick";

/// The window the user was in when the list came up: where the text goes.
static TARGET: Mutex<Option<Target>> = Mutex::new(None);
/// How many times the list came up, so a wait that began for an earlier time
/// does not close a later one.
static SHOWN: AtomicU32 = AtomicU32::new(0);

fn window(app: &tauri::AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window(LABEL)
}

pub fn is_open(app: &tauri::AppHandle) -> bool {
    window(app).is_some_and(|w| w.is_visible().unwrap_or(false))
}

/// Whether the list has the keyboard.
fn in_front(w: &tauri::WebviewWindow) -> bool {
    #[cfg(windows)]
    return w.hwnd().is_ok_and(|h| h.0 as isize == insertion::foreground_hwnd());
    #[cfg(not(windows))]
    w.is_focused().unwrap_or(true)
}

/// The shortcut: brings the list up, or takes it away when it is up already.
pub async fn toggle(app: &tauri::AppHandle) {
    if is_open(app) {
        dismiss(app).await;
        return;
    }
    // Before anything of ours takes the focus.
    let target = tokio::task::spawn_blocking(insertion::capture_target).await.unwrap_or_default();
    let w = match window(app) {
        Some(w) => w,
        None => {
            let built = tauri::WebviewWindowBuilder::new(app, LABEL, tauri::WebviewUrl::App("quick.html".into()))
                .title("Fuck You Flow history")
                .inner_size(760.0, 560.0)
                .min_inner_size(420.0, 320.0)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .build();
            match built {
                Ok(w) => w,
                Err(e) => {
                    tracing::error!("quick history: the window could not be made: {e}");
                    return;
                }
            }
        }
    };
    if let (Some((left, top, right, bottom)), Ok(size)) = (crate::overlay::work_area_for(target.hwnd), w.outer_size()) {
        let _ = w.set_position(PhysicalPosition::new((left + right - size.width as i32) / 2, (top + bottom - size.height as i32) / 2));
    }
    SHOWN.fetch_add(1, Ordering::SeqCst);
    *TARGET.lock() = Some(target);
    let _ = w.show();
    focus(&w).await;
    let _ = app.emit_to(LABEL, "lalia://quick", ());
}

/// Gives the list the keyboard. Tauri's own way taps Alt to earn the right,
/// and a bare Alt opens the menu of the program behind (see `restore_focus`).
#[cfg(windows)]
async fn focus(w: &tauri::WebviewWindow) {
    let Ok(h) = w.hwnd() else { return };
    let own = Target { hwnd: h.0 as isize, ..Default::default() };
    if !tokio::task::spawn_blocking(move || insertion::restore_focus(&own)).await.unwrap_or(false) {
        let _ = w.set_focus();
    }
}

#[cfg(not(windows))]
async fn focus(w: &tauri::WebviewWindow) {
    let _ = w.set_focus();
}

/// Takes the list away and hands over the window the text belongs to.
pub fn take_target(app: &tauri::AppHandle) -> Option<Target> {
    if let Some(w) = window(app) {
        let _ = w.hide();
    }
    TARGET.lock().take()
}

/// Closes the list and puts the user back where they were. A dictation that
/// starts while the list is up calls this first: its words belong to the
/// window behind, never to the search box. A user who already clicked into
/// another window stays there.
pub async fn dismiss(app: &tauri::AppHandle) {
    let ours = window(app).is_some_and(|w| in_front(&w));
    if let Some(t) = take_target(app).filter(|_| ours) {
        let _ = tokio::task::spawn_blocking(move || insertion::restore_focus(&t)).await;
    }
}

/// The list lost the keyboard. When another window really is in front the user
/// has moved on, so it goes away without touching what they are doing now. The
/// short wait is for the web page inside, which takes the focus from its own
/// frame.
pub fn focus_lost(app: &tauri::AppHandle) {
    let app = app.clone();
    let shown = SHOWN.load(Ordering::SeqCst);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let Some(w) = window(&app) else { return };
        if SHOWN.load(Ordering::SeqCst) == shown && !in_front(&w) && is_open(&app) {
            take_target(&app);
        }
    });
}
