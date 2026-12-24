//! Putting text where the cursor is, in whatever application had focus.
//!
//! Layers:
//! 1. Clipboard paste with a delayed-render promise. We publish an empty promise
//!    for CF_UNICODETEXT, press Ctrl+V, and only when the target actually asks
//!    for the data (WM_RENDERFORMAT) do we hand it over. Then we restore the
//!    previous clipboard text. That removes the timing race that plagues
//!    fixed-delay implementations.
//! 2. Unicode typing through SendInput for apps that refuse paste (or when the
//!    user chose "type").
//! 3. Copy only: leave the text on the clipboard and tell the user.
//!
//! All Win32 calls live on one dedicated thread that owns a hidden window.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

/// Windows that accept Ctrl+V without holding text. The desktop treats it as
/// "paste a file" and the taskbar ignores it, and both read the clipboard while
/// doing so, which is the only signal the paste path has. Sending a transcript
/// there looks like a success in every measurement and shows the user nothing.
///
/// Returns a name for the place, for the message the user reads.
///
/// A class is listed here only when it certainly cannot hold text. Absence of a
/// caret is NOT such a signal: Chromium never reports one, and refusing on that
/// basis would break the browsers, editors and chat apps that work today.
pub fn unusable_class(class: &str) -> Option<&'static str> {
    match class {
        "Progman" | "WorkerW" => Some("the desktop"),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => Some("the taskbar"),
        // The hidden window behind our own tray icon. It holds the focus after
        // a click on the icon; measured 9 September 2026, a 52-word dictation
        // was pasted into it and reported as "the app did not accept it".
        "tray_icon_app" => Some("the tray icon"),
        "" => Some("no window"),
        _ => None,
    }
}

#[cfg(test)]
mod target_tests {
    use super::unusable_class;

    #[test]
    fn the_desktop_and_the_taskbar_are_refused() {
        assert_eq!(unusable_class("Progman"), Some("the desktop"));
        assert_eq!(unusable_class("WorkerW"), Some("the desktop"));
        assert_eq!(unusable_class("Shell_TrayWnd"), Some("the taskbar"));
        assert_eq!(unusable_class("Shell_SecondaryTrayWnd"), Some("the taskbar"));
        assert_eq!(unusable_class("tray_icon_app"), Some("the tray icon"));
        assert_eq!(unusable_class(""), Some("no window"));
    }

    /// The regression this guard must never cause: everything the user actually
    /// dictates into keeps working. Chromium reports no caret, Windows Terminal
    /// is not a normal edit control, and both paste fine today.
    #[test]
    fn real_targets_are_left_alone() {
        for class in [
            "Chrome_WidgetWin_1", // Chrome, Electron, VS Code, Slack, Claude
            "MozillaWindowClass",
            "OpusApp",            // Word
            "CASCADIA_HOSTING_WINDOW_CLASS", // Windows Terminal
            "ConsoleWindowClass",
            "Notepad",
            "Tauri Window",       // our own window
            "SunAwtFrame",        // JetBrains
        ] {
            assert_eq!(unusable_class(class), None, "{class} must still receive pastes");
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InsertOutcome {
    /// Text was pasted and the previous clipboard restored.
    Pasted,
    /// Text was pasted; the previous clipboard could not be restored (still ours).
    PastedNoRestore,
    /// Text was typed key by key.
    Typed,
    /// Text is on the clipboard, nothing was sent to the app.
    CopiedOnly,
    /// The paste keystroke was sent but the app never read the clipboard.
    PasteNotConsumed,
    /// Ctrl+V reached the same window, but another program (a Remote Desktop
    /// or WSL clipboard sync, Viber) read the words first, so whether the
    /// target took them cannot be told. Almost always it did. The words stay on
    /// the clipboard and the old clipboard is not put back.
    PasteUnconfirmed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsertReport {
    pub outcome: InsertOutcome,
    pub method: String,
    pub message: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone)]
pub struct InsertOptions {
    pub restore_clipboard: bool,
    pub settle_ms: u64,
    /// Use Ctrl+Shift+V (terminals) instead of Ctrl+V.
    pub shift_paste: bool,
}

/// Snapshot of the window that should receive the text.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Target {
    pub hwnd: isize,
    pub thread_id: u32,
    pub process_id: u32,
    pub process_name: String,
    pub title: String,
    pub elevated: bool,
    pub is_password_field: bool,
}

#[cfg(windows)]
pub mod win {
    use super::*;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WIN32_ERROR, WPARAM};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner, GetOpenClipboardWindow,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RMENU, VK_RSHIFT,
        VK_RWIN, VK_SHIFT, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsWindow, PostMessageW, RegisterClassW, SetForegroundWindow,
        TranslateMessage, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_DESTROYCLIPBOARD,
        WM_RENDERALLFORMATS, WM_RENDERFORMAT, WNDCLASSW,
    };

    const WM_LALIA_PUBLISH: u32 = WM_APP + 1;
    const WM_LALIA_RESTORE: u32 = WM_APP + 2;
    const WM_LALIA_SETTEXT: u32 = WM_APP + 3;

    struct Shared {
        /// Text promised to the clipboard (rendered on demand).
        pending_text: Option<Vec<u16>>,
        /// Everything that was on the clipboard, to put back afterwards.
        saved_formats: Vec<(u32, Vec<u8>)>,
        /// When we pressed Ctrl+V. Renders before that are clipboard managers, not the target.
        keystroke_at: Option<Instant>,
        rendered_after_keystroke: u32,
        /// The process that had focus when Ctrl+V was sent. Only a read by this
        /// process proves the target took the text.
        target_pid: u32,
        /// Reads by that process, after the key. This is the one that decides.
        rendered_by_target: u32,
        /// Everyone else who read the clipboard, by name, for the log. Windows
        /// gives no way to ask "did that application paste", so the only honest
        /// answer comes from watching who asked for the data.
        other_readers: Vec<String>,
        /// Who asked for the words before Ctrl+V went out. Once somebody has,
        /// the promise is spent and the target's own read leaves no trace.
        early_readers: Vec<String>,
        last_render: Option<Instant>,
        publish_result: Option<Result<(), String>>,
    }

    struct State {
        shared: Mutex<Shared>,
        render_tx: Sender<()>,
        done_tx: Sender<Result<(), String>>,
        hwnd: AtomicU32,
        hwnd_hi: AtomicU32,
        ready: AtomicBool,
    }

    static STATE: once_cell::sync::OnceCell<Arc<State>> = once_cell::sync::OnceCell::new();
    static RENDER_RX: once_cell::sync::OnceCell<Mutex<Receiver<()>>> = once_cell::sync::OnceCell::new();
    static DONE_RX: once_cell::sync::OnceCell<Mutex<Receiver<Result<(), String>>>> = once_cell::sync::OnceCell::new();

    fn hwnd() -> HWND {
        let st = STATE.get().expect("clipboard thread");
        let lo = st.hwnd.load(Ordering::SeqCst) as usize;
        let hi = st.hwnd_hi.load(Ordering::SeqCst) as usize;
        HWND(((hi << 32) | lo) as *mut core::ffi::c_void)
    }

    fn to_wide(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    fn from_wide(v: &[u16]) -> String {
        let end = v.iter().position(|&c| c == 0).unwrap_or(v.len());
        String::from_utf16_lossy(&v[..end])
    }

    unsafe fn hglobal_from_wide(text: &[u16]) -> Option<HGLOBAL> {
        let bytes = text.len() * 2;
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes).ok()?;
        let p = GlobalLock(h) as *mut u16;
        if p.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
        let _ = GlobalUnlock(h);
        Some(h)
    }

    unsafe fn hglobal_dword(value: u32) -> Option<HGLOBAL> {
        let h = GlobalAlloc(GMEM_MOVEABLE, 4).ok()?;
        let p = GlobalLock(h) as *mut u32;
        if p.is_null() {
            return None;
        }
        *p = value;
        let _ = GlobalUnlock(h);
        Some(h)
    }

    unsafe fn open_clipboard_retry(owner: HWND) -> bool {
        for _ in 0..12 {
            if OpenClipboard(Some(owner)).is_ok() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        false
    }

    unsafe fn read_clipboard_text() -> Option<Vec<u16>> {
        if !IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let hg = HGLOBAL(h.0);
        let p = GlobalLock(hg) as *const u16;
        if p.is_null() {
            return None;
        }
        // Read no further than the block Windows actually handed us. The old
        // loop walked forward looking for a zero and gave up only after 50
        // million characters, so a program that puts text on the clipboard
        // without the closing zero (which is allowed, and some do) sent this
        // read straight past the end of the memory. That is an access
        // violation: the process dies on the spot, with no panic to catch, no
        // line in the log and nothing in the Windows event log. Two such
        // deaths happened on 7 September 2026 and left nothing behind.
        let chars = GlobalSize(hg) / 2;
        let mut len = 0usize;
        while len < chars && *p.add(len) != 0 {
            len += 1;
        }
        let mut v = std::slice::from_raw_parts(p, len).to_vec();
        // The callers expect the closing zero, and it may be the one thing the
        // other program left out.
        v.push(0);
        let _ = GlobalUnlock(hg);
        Some(v)
    }

    /// Clipboard formats whose handle is not a memory block. Copying one the
    /// way a memory block is copied reads a bitmap or a palette handle as if it
    /// were a pointer, so they are left out of the snapshot and are the only
    /// things a dictation can still cost the user.
    fn is_handle_format(fmt: u32) -> bool {
        matches!(fmt, 2 | 3 | 9 | 14 | 0x80 | 0x82 | 0x83 | 0x8E)
    }

    /// Everything on the clipboard right now, format by format, as raw bytes.
    ///
    /// Why this exists: the app has to own the clipboard to publish its promise,
    /// and owning it means calling `EmptyClipboard`, which destroys every format
    /// on it. Until 10 September 2026 only the plain text was saved and put
    /// back, so a copied picture, a copied file or copied formatted text was
    /// destroyed by every single dictation, with nothing said and no way back.
    ///
    /// The clipboard must already be open. Asking for a format whose owner
    /// promised it makes that owner render it now, which is exactly what a
    /// clipboard manager does and the only way to hold a real copy.
    unsafe fn snapshot_clipboard() -> Vec<(u32, Vec<u8>)> {
        // A guard against a huge picture: 32 MB is far more than any text or
        // file list and still small enough to hold twice for a moment.
        //
        // Time matters more than size here. Asking for a format its owner only
        // promised makes that owner render it now, and a spreadsheet or a
        // remote desktop can take seconds over it. The caller's wait allows for
        // that, and the duration is logged so a slow one can be seen.
        const BUDGET: usize = 32 * 1024 * 1024;
        let started = Instant::now();
        let mut out: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut used = 0usize;
        let mut fmt = EnumClipboardFormats(0);
        let mut skipped = 0u32;
        while fmt != 0 {
            if !is_handle_format(fmt) {
                if let Ok(h) = GetClipboardData(fmt) {
                    let hg = HGLOBAL(h.0);
                    if !hg.0.is_null() {
                        let size = GlobalSize(hg);
                        if size > 0 && size <= BUDGET && used + size <= BUDGET {
                            let p = GlobalLock(hg) as *const u8;
                            if !p.is_null() {
                                out.push((fmt, std::slice::from_raw_parts(p, size).to_vec()));
                                used += size;
                                let _ = GlobalUnlock(hg);
                            }
                        } else if size > 0 {
                            skipped += 1;
                        }
                    }
                }
            } else {
                skipped += 1;
            }
            fmt = EnumClipboardFormats(fmt);
        }
        let ms = started.elapsed().as_millis();
        if skipped > 0 || ms > 200 {
            tracing::debug!("clipboard snapshot: {} formats kept, {skipped} skipped, {ms} ms", out.len(), );
        }
        out
    }

    /// Puts a snapshot back. The clipboard must be open and already emptied.
    unsafe fn restore_snapshot(saved: &[(u32, Vec<u8>)]) {
        for (fmt, bytes) in saved {
            if let Some(hg) = hglobal_from_bytes(bytes) {
                if SetClipboardData(*fmt, Some(HANDLE(hg.0))).is_err() {
                    // Ownership did not transfer, so this block stays allocated.
                    // It is one failed format on one dictation, and freeing it
                    // needs a Win32 function this build does not expose; a leak
                    // here is cheaper than a double free on a handle Windows may
                    // in fact have taken.
                    tracing::debug!("clipboard restore: format {fmt} refused");
                }
            }
        }
    }

    unsafe fn hglobal_from_bytes(bytes: &[u8]) -> Option<HGLOBAL> {
        let hg = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let p = GlobalLock(hg) as *mut u8;
        if p.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(hg);
        Some(hg)
    }

    /// Tell Windows what may be done with what we just put on the clipboard.
    ///
    /// `recoverable` is for the last-resort copy, the one the user is asked to
    /// paste by hand. Refusing the local clipboard history there means that if
    /// they copy anything else first, the dictation is gone from every place
    /// they would think to look. The cloud is refused either way: a transcript
    /// of someone's voice has no business on another company's servers.
    unsafe fn set_optout_formats_ex(recoverable: bool) {
        let mut names: Vec<PCWSTR> = vec![w!("CanUploadToCloudClipboard")];
        if !recoverable {
            names.push(w!("ExcludeClipboardContentFromMonitorProcessing"));
            names.push(w!("CanIncludeInClipboardHistory"));
        }
        for name in names {
            let fmt = RegisterClipboardFormatW(name);
            if fmt != 0 {
                if let Some(h) = hglobal_dword(0) {
                    let _ = SetClipboardData(fmt, Some(HANDLE(h.0)));
                }
            }
        }
    }

    unsafe fn set_optout_formats() {
        set_optout_formats_ex(false);
    }

    unsafe fn render_pending(st: &State) {
        let text = st.shared.lock().pending_text.clone();
        if let Some(t) = text {
            if let Some(h) = hglobal_from_wide(&t) {
                let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(h.0)));
            }
        }
        // Who is asking. GetOpenClipboardWindow names the window that holds the
        // clipboard open, which is the one calling GetClipboardData right now.
        // Without this the app counted any read as proof the target had pasted,
        // and on 10 September 2026 that made eight dictations in a row report
        // success while the words never reached the window.
        let mut reader_pid = 0u32;
        if let Ok(owner) = GetOpenClipboardWindow() {
            if !owner.is_invalid() {
                GetWindowThreadProcessId(owner, Some(&mut reader_pid));
            }
        }

        let mut sh = st.shared.lock();
        let now = Instant::now();
        if let Some(k) = sh.keystroke_at {
            if now >= k {
                sh.rendered_after_keystroke += 1;
                // An unknown reader counts as the target. Guessing the other way
                // would turn every paste the app cannot see into a failure.
                if reader_pid == 0 {
                    // OpenClipboard(NULL) leaves no window to name. Counting it
                    // as the target avoids inventing a failure, and saying so in
                    // the log keeps it from passing as proof. Without this line
                    // "one read by the target, other readers: none" would look
                    // the same whether the window really read it or not.
                    sh.rendered_by_target += 1;
                    let unknown = "unknown".to_string();
                    if !sh.other_readers.contains(&unknown) {
                        sh.other_readers.push(unknown);
                    }
                } else if reader_pid == sh.target_pid {
                    sh.rendered_by_target += 1;
                } else {
                    let name = process_name(reader_pid);
                    if !sh.other_readers.contains(&name) {
                        sh.other_readers.push(name);
                    }
                }
            }
        } else {
            let name = if reader_pid == 0 { "unknown".to_string() } else { process_name(reader_pid) };
            if !sh.early_readers.contains(&name) {
                sh.early_readers.push(name);
            }
        }
        sh.last_render = Some(now);
        drop(sh);
        let _ = st.render_tx.try_send(());
    }

    unsafe extern "system" fn wndproc(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let Some(st) = STATE.get() else { return DefWindowProcW(h, msg, wparam, lparam) };
        match msg {
            WM_RENDERFORMAT => {
                if wparam.0 as u32 == CF_UNICODETEXT.0 as u32 {
                    render_pending(st);
                }
                LRESULT(0)
            }
            WM_RENDERALLFORMATS => {
                if OpenClipboard(Some(h)).is_ok() {
                    render_pending(st);
                    let _ = CloseClipboard();
                }
                LRESULT(0)
            }
            WM_DESTROYCLIPBOARD => LRESULT(0),
            WM_LALIA_PUBLISH => {
                // Save current text, publish the promise plus opt-out formats.
                let result: Result<(), String> = (|| {
                    if !open_clipboard_retry(h) {
                        return Err("clipboard is locked by another application".into());
                    }
                    let saved = snapshot_clipboard();
                    let ok = EmptyClipboard().is_ok();
                    if !ok {
                        let _ = CloseClipboard();
                        return Err("EmptyClipboard failed".into());
                    }
                    // A promise, not the words.
                    //
                    // 0.9.5 switched to real data so that nothing could go wrong
                    // between the publish and the key press, and paid for it with
                    // the only proof that a paste landed: a read of real data
                    // leaves no trace. What replaced that proof, a clock sampling
                    // who holds the clipboard, missed the target's read in 14 of
                    // 15 pastes that did land (measured 23 September 2026), so the
                    // old clipboard was never put back and every dictation was
                    // announced as possibly lost.
                    //
                    // With a promise the target has to ask, the asking arrives
                    // here as WM_RENDERFORMAT while the reader holds the clipboard
                    // open, and `render_pending` names it. The two hazards that
                    // drove the switch are handled where they belong: a reader
                    // that asks before the key (msrdc.exe) makes the result
                    // "cannot tell" and never "failed", and this thread does
                    // nothing else, so it answers within the millisecond.
                    //
                    // SetClipboardData(format, NULL) returns NULL on success as
                    // well, so the thread error code decides.
                    SetLastError(WIN32_ERROR(0));
                    let published = match SetClipboardData(CF_UNICODETEXT.0 as u32, None) {
                        Ok(_) => true,
                        Err(_) => GetLastError() == WIN32_ERROR(0),
                    };
                    // Keep the Windows clipboard history away until the paste is
                    // over. This is the opposite of what stood here, and the
                    // reversal is measured.
                    //
                    // Letting the words into the history was deliberate: with real
                    // data on the clipboard nothing could prove the target had read
                    // it, so Win+V was kept as the rescue copy. The cost was
                    // invisible until 12 September 2026, when the new watch named
                    // the reader: `paste: nobody from the target process opened the
                    // clipboard within 240 ms of Ctrl+V ... other readers:
                    // explorer.exe`. The history lives in explorer.exe and opens
                    // the clipboard the instant an entry appears. Windows lets one
                    // process hold it at a time, so Chromium's own OpenClipboard
                    // came back busy and it dropped the paste without a word. The
                    // same mechanism was written up for msrdc.exe on 10 September
                    // and then reintroduced from the other side.
                    //
                    // 0.9.3 set all three opt-out formats and pasted in 75 ms with
                    // one counted read 3 ms after the key. 0.9.6 set only the cloud
                    // one and lost ten dictations in a row into claude.exe.
                    //
                    // The rescue copy is not lost: when the watch sees nobody take
                    // the words, `paste` republishes them with the history allowed,
                    // once the paste is over and nothing is racing to read them.
                    set_optout_formats_ex(false);
                    let _ = CloseClipboard();
                    if !published {
                        return Err(format!("SetClipboardData failed (error {})", GetLastError().0));
                    }
                    let mut sh = st.shared.lock();
                    sh.saved_formats = saved;
                    sh.rendered_after_keystroke = 0;
                    sh.last_render = None;
                    Ok(())
                })();
                let _ = st.done_tx.try_send(result);
                LRESULT(0)
            }
            WM_LALIA_SETTEXT => {
                // Plain copy: put real data on the clipboard immediately (copy-only mode).
                let result: Result<(), String> = (|| {
                    if !open_clipboard_retry(h) {
                        return Err("clipboard is locked by another application".into());
                    }
                    let _ = EmptyClipboard();
                    let text = st.shared.lock().pending_text.clone().unwrap_or_default();
                    let ok = hglobal_from_wide(&text).map(|hg| SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hg.0))).is_ok()).unwrap_or(false);
                    set_optout_formats_ex(true);
                    let _ = CloseClipboard();
                    if ok {
                        Ok(())
                    } else {
                        Err("SetClipboardData failed".into())
                    }
                })();
                let _ = st.done_tx.try_send(result);
                LRESULT(0)
            }
            WM_LALIA_RESTORE => {
                let result: Result<(), String> = (|| {
                    let saved = std::mem::take(&mut st.shared.lock().saved_formats);
                    if !open_clipboard_retry(h) {
                        return Err("clipboard is locked by another application".into());
                    }
                    let _ = EmptyClipboard();
                    restore_snapshot(&saved);
                    let _ = CloseClipboard();
                    st.shared.lock().pending_text = None;
                    Ok(())
                })();
                let _ = st.done_tx.try_send(result);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, wparam, lparam),
        }
    }

    fn thread_main() {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("FuckYouFlowClipboardOwner");
            let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: class_name, ..Default::default() };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("Fuck You Flow clipboard"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinst.into()),
                None,
            );
            let Ok(hwnd) = hwnd else {
                tracing::error!("clipboard owner window creation failed");
                return;
            };
            let st = STATE.get().unwrap();
            let raw = hwnd.0 as usize;
            st.hwnd.store((raw & 0xFFFF_FFFF) as u32, Ordering::SeqCst);
            st.hwnd_hi.store((raw >> 32) as u32, Ordering::SeqCst);
            st.ready.store(true, Ordering::SeqCst);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub fn ensure_started() {
        if STATE.get().is_some() {
            return;
        }
        let (render_tx, render_rx) = crossbeam_channel::bounded::<()>(64);
        let (done_tx, done_rx) = crossbeam_channel::bounded::<Result<(), String>>(8);
        let st = Arc::new(State {
            shared: Mutex::new(Shared { pending_text: None, saved_formats: Vec::new(), keystroke_at: None, rendered_after_keystroke: 0, target_pid: 0, rendered_by_target: 0, other_readers: Vec::new(), early_readers: Vec::new(), last_render: None, publish_result: None }),
            render_tx,
            done_tx,
            hwnd: AtomicU32::new(0),
            hwnd_hi: AtomicU32::new(0),
            ready: AtomicBool::new(false),
        });
        let _ = STATE.set(st);
        let _ = RENDER_RX.set(Mutex::new(render_rx));
        let _ = DONE_RX.set(Mutex::new(done_rx));
        std::thread::Builder::new().name("lalia-clipboard".into()).spawn(thread_main).expect("clipboard thread");
        let start = Instant::now();
        while !STATE.get().unwrap().ready.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Throws away an answer left behind by a call that gave up waiting. The
    /// channel holds eight, so without this the reply to a timed-out request
    /// would be handed to the next request as if it were its own, and a
    /// clipboard step that failed would be reported as done.
    fn drain_done() {
        if let Some(rx) = DONE_RX.get() {
            let rx = rx.lock();
            while rx.try_recv().is_ok() {}
        }
    }

    fn wait_done(timeout: Duration) -> Result<(), String> {
        let rx = DONE_RX.get().unwrap().lock();
        rx.recv_timeout(timeout).map_err(|_| "clipboard thread timeout".to_string())?
    }

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: crate::hotkey::LALIA_INJECT_SIG },
            },
        }
    }

    /// Release every modifier the user may still be holding, so the synthesized
    /// paste is a clean Ctrl+V and not AltGr+V or Win+V.
    /// The keys that must be up before Ctrl+V means "paste". Left and right
    /// variants separately: a generic key-up does not clear the right-hand key.
    const MODIFIERS: [(windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY, &str); 8] = [
        (VK_LSHIFT, "LShift"), (VK_RSHIFT, "RShift"), (VK_LMENU, "LAlt"), (VK_RMENU, "RAlt"),
        (VK_LWIN, "LWin"), (VK_RWIN, "RWin"),
        (windows::Win32::UI::Input::KeyboardAndMouse::VK_LCONTROL, "LCtrl"),
        (windows::Win32::UI::Input::KeyboardAndMouse::VK_RCONTROL, "RCtrl"),
    ];

    /// Tick count of the last keyboard or mouse input on the desktop (our own
    /// injected keys count too, so compare against the tick right after sending).
    fn last_input_tick() -> u32 {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        unsafe {
            let _ = GetLastInputInfo(&mut info);
        }
        info.dwTime
    }

    fn held_modifiers() -> Vec<&'static str> {
        unsafe { MODIFIERS.iter().filter(|(vk, _)| (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0).map(|(_, n)| *n).collect() }
    }

    /// Waits until no modifier key is physically held, up to `timeout`. Returns
    /// the keys still down when the wait gave up.
    pub fn wait_for_modifier_release(timeout: Duration) -> Vec<&'static str> {
        let start = Instant::now();
        loop {
            let held = held_modifiers();
            if held.is_empty() || start.elapsed() >= timeout {
                return held;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The class name of a window, empty when it has none.
    /// Chromium and Electron top-level windows (Chrome, Edge, Claude, Slack).
    /// Their read of the clipboard after Ctrl+V does not prove the words landed
    /// in a text field.
    pub(crate) fn is_weak_receipt_class(class: &str) -> bool {
        class.starts_with("Chrome_WidgetWin")
    }

    fn window_class(h: HWND) -> String {
        use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
        unsafe {
            let mut b = [0u16; 128];
            let n = GetClassNameW(h, &mut b).max(0) as usize;
            String::from_utf16_lossy(&b[..n])
        }
    }

    /// Some windows swallow Ctrl+V without complaining and without showing
    /// anything: the desktop treats it as "paste a file", the taskbar ignores
    /// it. A paste sent there looks like a success in every measurement we have,
    /// while the user sees nothing. Name those cases so the caller can refuse.
    ///
    /// Only classes that are certainly not text targets belong here. A window
    /// that merely does not report a caret (Chromium does not) must NOT be
    /// listed: that would refuse pastes that work today.
    fn unusable_target(h: HWND) -> Option<&'static str> {
        super::unusable_class(&window_class(h))
    }

    /// Which window has the keyboard focus right now, for the log when a paste
    /// went nowhere.
    fn focus_diagnostics() -> String {
        use windows::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, GUITHREADINFO};
        unsafe {
            let fg = GetForegroundWindow();
            let tid = GetWindowThreadProcessId(fg, None);
            let mut gti = GUITHREADINFO::default();
            gti.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            let _ = GetGUIThreadInfo(tid, &mut gti);
            let class = window_class;
            format!(
                "foreground {:?} '{}', focused control {:?} '{}', caret window {:?}",
                fg, class(fg), gti.hwndFocus, class(gti.hwndFocus), gti.hwndCaret
            )
        }
    }

    pub fn release_modifiers() {
        let mods = [VK_LSHIFT, VK_RSHIFT, VK_SHIFT, VK_LMENU, VK_RMENU, VK_MENU, VK_LWIN, VK_RWIN, VK_CONTROL,
            windows::Win32::UI::Input::KeyboardAndMouse::VK_LCONTROL, windows::Win32::UI::Input::KeyboardAndMouse::VK_RCONTROL];
        let mut inputs = Vec::new();
        unsafe {
            for m in mods {
                if (GetAsyncKeyState(m.0 as i32) as u16 & 0x8000) != 0 {
                    inputs.push(key(m, true));
                }
            }
            if !inputs.is_empty() {
                SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    }

    /// "the same window" or "a different one", for the line logged just before
    /// the chord. The captured handle lives in the pipeline, so this compares
    /// against what the clipboard state recorded at publish time.
    fn opts_target_note(fg: HWND) -> &'static str {
        let recorded = STATE.get().map(|st| st.shared.lock().target_pid).unwrap_or(0);
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)); }
        if recorded == 0 {
            "not recorded"
        } else if pid == recorded {
            "the same process"
        } else {
            "A DIFFERENT PROCESS"
        }
    }

    fn send_paste_chord(shift: bool) {
        unsafe {
            let mut inputs = vec![key(VK_CONTROL, false)];
            if shift {
                inputs.push(key(VK_SHIFT, false));
            }
            inputs.push(key(VK_V, false));
            inputs.push(key(VK_V, true));
            if shift {
                inputs.push(key(VK_SHIFT, true));
            }
            inputs.push(key(VK_CONTROL, true));
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// Puts whatever was on the clipboard back, for the paths that give up
    /// after the app has already taken ownership. Does nothing when there is
    /// nothing saved, so it is safe to call twice.
    fn restore_clipboard_now() {
        let has = STATE.get().map(|st| !st.shared.lock().saved_formats.is_empty()).unwrap_or(false);
        if !has {
            return;
        }
        unsafe {
            drain_done();
            let _ = PostMessageW(Some(hwnd()), WM_LALIA_RESTORE, WPARAM(0), LPARAM(0));
        }
        let _ = wait_done(Duration::from_secs(5));
    }

    /// Layer 1: clipboard paste with delayed render and restore.
    pub fn paste(text: &str, opts: &InsertOptions) -> InsertReport {
        ensure_started();
        let started = Instant::now();
        let st = STATE.get().unwrap();
        {
            let mut sh = st.shared.lock();
            sh.pending_text = Some(to_wide(text));
            sh.keystroke_at = None;
            sh.rendered_after_keystroke = 0;
            sh.rendered_by_target = 0;
            sh.other_readers.clear();
            sh.early_readers.clear();
            sh.last_render = None;
        }
        unsafe {
            drain_done();
            let _ = PostMessageW(Some(hwnd()), WM_LALIA_PUBLISH, WPARAM(0), LPARAM(0));
        }
        // Ten seconds, not two. Taking a copy of the clipboard can make another
        // application render a format it had only promised, and a spreadsheet
        // with a large selection takes its time. Giving up early here used to
        // leave the clipboard emptied with nothing put back, which destroys
        // exactly the data this snapshot exists to protect.
        if let Err(e) = wait_done(Duration::from_secs(10)) {
            restore_clipboard_now();
            return InsertReport { outcome: InsertOutcome::Failed, method: "paste".into(), message: Some(e), elapsed_ms: started.elapsed().as_millis() as u64 };
        }
        // The stop key is often still physically held here: a toggle press lasts
        // about 100 ms and a short tail transcribes faster than that. AltGr held
        // down turns Ctrl+V into Ctrl+Alt+V, which no editor treats as paste, so
        // wait for the key to come up before synthesising releases.
        let held = wait_for_modifier_release(Duration::from_millis(400));
        if !held.is_empty() {
            tracing::debug!("paste: modifiers still held after 400 ms: {held:?}; releasing them");
        }
        release_modifiers();

        // Refuse to paste into a window that cannot hold text. Ctrl+V there is
        // accepted silently, so every signal we have would report success while
        // the user sees nothing arrive. Leave the text on the clipboard and say
        // so out loud instead.
        let fg_now = unsafe { GetForegroundWindow() };
        if let Some(what) = unusable_target(fg_now) {
            tracing::warn!("paste refused: the target is {what}; {}", focus_diagnostics());
            crate::journal::warn(
                "insert.refused",
                serde_json::json!({
                    "reason": "target cannot hold text",
                    "target": what,
                    "class": window_class(fg_now),
                    "chars": text.chars().count(),
                }),
            );
            unsafe {
                drain_done();
            let _ = PostMessageW(Some(hwnd()), WM_LALIA_SETTEXT, WPARAM(0), LPARAM(0));
            }
            // Same rule as below: only promise the clipboard when it took them.
            let message = match wait_done(Duration::from_secs(2)) {
                // A key, not a sentence. The window that shows this to the user
                // is the only place that knows which language they read, and
                // until 10 September 2026 every one of these came out in English
                // in an otherwise Greek program.
                Ok(()) => "msg_cannot_hold".to_string(),
                Err(e) => {
                    tracing::error!("{what} cannot hold text and the rescue copy failed too, the words are only in History: {e}");
                    "msg_cannot_hold_no_clipboard".to_string()
                }
            };
            return InsertReport {
                outcome: InsertOutcome::PasteNotConsumed,
                method: "paste".into(),
                message: Some(message),
                elapsed_ms: started.elapsed().as_millis() as u64,
            };
        }

        // Empty the notice channel before pressing anything. A notice left over
        // from an earlier read would answer the wait below at once, for a read
        // that happened before the key.
        {
            let rx = RENDER_RX.get().unwrap().lock();
            while rx.try_recv().is_ok() {}
        }
        let mut fg_pid = 0u32;
        let fg_at_send = unsafe { GetForegroundWindow() };
        unsafe {
            if !fg_at_send.is_invalid() {
                GetWindowThreadProcessId(fg_at_send, Some(&mut fg_pid));
            }
        }
        {
            let mut sh = st.shared.lock();
            sh.target_pid = fg_pid;
        }
        // Do not press the key while somebody else holds the clipboard open.
        //
        // Measured 10 September 2026: msrdc.exe, the Remote Desktop client,
        // opens the clipboard 1 to 3 ms after every change. A quarter of a
        // second is far more than a read takes; past it the key goes out anyway
        // and the log says so.
        //
        // One free moment is not enough. msrdc.exe opens it three times in a row
        // with a millisecond in between, and a key sent in that gap finds the
        // clipboard locked: Notepad then pastes nothing and says nothing
        // (24 December 2026: 3 of 16 pastes lost that way, about half in another
        // run). So the key waits until it has stayed free for `CLIPBOARD_QUIET`.
        let wait_started = Instant::now();
        let free_by = wait_started + Duration::from_millis(250);
        let mut held_by: Option<String> = None;
        let mut quiet_since = wait_started;
        let mut last_read = st.shared.lock().last_render;
        loop {
            let holder = unsafe { GetOpenClipboardWindow().ok().filter(|h| !h.is_invalid()) };
            // A read can begin and end between two looks; it still leaves its mark.
            let read = st.shared.lock().last_render;
            if holder.is_some() || read != last_read {
                quiet_since = Instant::now();
                last_read = read;
            }
            if let Some(h) = holder.filter(|_| held_by.is_none()) {
                let mut pid = 0u32;
                unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); }
                held_by = Some(process_name(pid));
            }
            if holder.is_none() && quiet_since.elapsed() >= CLIPBOARD_QUIET {
                break;
            }
            if Instant::now() >= free_by {
                tracing::warn!("clipboard still busy ({}) 250 ms after publishing; pressing Ctrl+V anyway", held_by.as_deref().unwrap_or("?"));
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if let Some(who) = held_by {
            tracing::info!("waited {} ms for {} to let go of the clipboard before Ctrl+V", wait_started.elapsed().as_millis(), who);
        }
        // Look before pressing: the promise must still be ours. If somebody put
        // something else on the clipboard in between, Ctrl+V would paste their
        // content into the user's document, which is worse than pasting nothing.
        // Asking the owner costs nothing and, unlike reading the text back,
        // does not use up the promise.
        if unsafe { GetClipboardOwner().ok() } != Some(hwnd()) {
            tracing::warn!("the clipboard was replaced between publishing and the key press; not pressing Ctrl+V");
            unsafe {
                drain_done();
                let _ = PostMessageW(Some(hwnd()), WM_LALIA_SETTEXT, WPARAM(0), LPARAM(0));
            }
            let message = match wait_done(Duration::from_secs(2)) {
                Ok(()) => "msg_not_taken".to_string(),
                Err(e) => {
                    tracing::error!("the clipboard was replaced before the paste and the rescue copy failed too, the words are only in History: {e}");
                    "msg_not_taken_no_clipboard".to_string()
                }
            };
            return InsertReport { outcome: InsertOutcome::PasteNotConsumed, method: "paste".into(), message: Some(message), elapsed_ms: started.elapsed().as_millis() as u64 };
        }
        let early: Vec<String> = st.shared.lock().early_readers.clone();
        if !early.is_empty() {
            tracing::info!("paste: read before Ctrl+V by {}, so the target's own read will leave no trace", early.join(", "));
        }

        // Name the window that is about to receive the chord, on every paste.
        // On 12 September 2026 ten dictations were lost with no way to tell a
        // paste delivered to the overlay from one delivered to the target.
        {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(fg_at_send, Some(&mut pid)); }
            tracing::info!(
                "paste: sending Ctrl+V to {:?} '{}' ({}), captured target was {:?}",
                fg_at_send, window_class(fg_at_send), process_name(pid), opts_target_note(fg_at_send)
            );
        }

        let target_pid = fg_pid;
        let target_is_us = target_pid == std::process::id();
        let press = |st: &State| {
            {
                let mut sh = st.shared.lock();
                sh.keystroke_at = Some(Instant::now());
            }
            send_paste_chord(opts.shift_paste);
        };

        // The receipt. The words are a promise until somebody asks for them, and
        // the asking reaches this program as WM_RENDERFORMAT with the reader
        // holding the clipboard open, so `render_pending` can name it for
        // certain. A clock that samples who holds the clipboard every millisecond
        // could not: on 23 September 2026 it reported "nobody" for 14 of 15
        // pastes that had in fact landed in Edge and Firefox.
        press(st);
        let first = wait_for_receipt(st, early.is_empty(), target_is_us, Duration::from_millis(FIRST_WAIT_MS));
        let mut verdict = first;
        let mut pressed_twice = false;
        // Nothing asked for the words, so nothing has pasted them: pressing once
        // more cannot double them. This is the only case where a second press is
        // safe, and why it was never done before the receipt existed (six copies
        // of one dictation on 5 September 2026 came from a blind retry).
        // Chromium and Electron windows are the exception: they can take the
        // words without asking (see `second_press_is_safe`).
        let mut silent_weak = false;
        if first == Receipt::NotRead && !second_press_is_safe(first, is_weak_receipt_class(&window_class(fg_at_send))) {
            tracing::warn!("paste: nothing asked for the words {FIRST_WAIT_MS} ms after Ctrl+V, but a Chromium window can take them without asking; no second press, the words stay on the clipboard");
            silent_weak = true;
            verdict = Receipt::Unknown;
        } else if first == Receipt::NotRead {
            let still_there = unsafe { GetForegroundWindow() } == fg_at_send;
            let still_ours = unsafe { GetClipboardOwner().ok() } == Some(hwnd());
            if still_there && still_ours {
                tracing::warn!("paste: nothing asked for the words {FIRST_WAIT_MS} ms after Ctrl+V; pressing it once more");
                pressed_twice = true;
                press(st);
                verdict = wait_for_receipt(st, true, target_is_us, Duration::from_millis(SECOND_WAIT_MS));
            } else {
                tracing::warn!("paste: nothing asked for the words and the target is gone (foreground same: {still_there}, clipboard still ours: {still_ours})");
            }
        }

        let (others, read_ms) = {
            let sh = st.shared.lock();
            let others = if sh.other_readers.is_empty() { "none".to_string() } else { sh.other_readers.join(", ") };
            (others, sh.keystroke_at.zip(sh.last_render).map(|(k, r)| r.saturating_duration_since(k).as_millis()))
        };
        match verdict {
            Receipt::Taken => tracing::info!(
                "paste: the target asked for the words {} ms after Ctrl+V{}, other readers: {others}",
                read_ms.unwrap_or(0),
                if pressed_twice { " (second press)" } else { "" }
            ),
            Receipt::NotRead => tracing::warn!("paste: nothing asked for the words after two presses of Ctrl+V; they stay on the clipboard"),
            Receipt::Unknown if silent_weak => {}
            Receipt::Unknown => tracing::info!("paste: somebody else read the words first (before Ctrl+V: {}; after: {others}), so whether the target took them cannot be told", if early.is_empty() { "none".to_string() } else { early.join(", ") }),
        }

        if verdict != Receipt::Taken {
            // Put the words back as real data with the history allowed, so they
            // are one Ctrl+V or one Win+V away. Safe now: the chord is over.
            unsafe {
                drain_done();
                let _ = PostMessageW(Some(hwnd()), WM_LALIA_SETTEXT, WPARAM(0), LPARAM(0));
            }
            if let Err(e) = wait_done(Duration::from_secs(2)) {
                tracing::warn!("the words could not be republished for the clipboard history: {e}");
            }
            // Unknown, and the window that got Ctrl+V still has the focus: the
            // usual case behind a clipboard syncer (29 October 2026: 92% of all
            // dictations were saved as "copied" for this reason alone, which
            // read like a failure). Unknown with the window gone stays "copied".
            if verdict == Receipt::Unknown && unsafe { GetForegroundWindow() } == fg_at_send {
                return InsertReport {
                    outcome: InsertOutcome::PasteUnconfirmed,
                    method: "paste".into(),
                    message: None,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                };
            }
            // Not taken is now known, so it is said plainly; unknown still only asks.
            let message = if verdict == Receipt::NotRead { "msg_not_taken" } else { "msg_also_on_clipboard" };
            return InsertReport {
                outcome: InsertOutcome::PasteNotConsumed,
                method: "paste".into(),
                message: Some(message.to_string()),
                elapsed_ms: started.elapsed().as_millis() as u64,
            };
        }

        // Taken. A short settle lets the reader finish copying before the old
        // clipboard goes back; the restore itself retries while the clipboard
        // is still open.
        std::thread::sleep(Duration::from_millis(opts.settle_ms.clamp(30, 400)));

        // In Chromium and Electron windows the receipt is weak. On 25 September
        // 2026 Chrome asked for 273 dictated words 1 ms after Ctrl+V, yet they
        // appeared nowhere; the restore then put the old clipboard back and the
        // words survived only in History. So there the words stay on the
        // clipboard as real data, one Ctrl+V away, and the old content is not
        // put back.
        if is_weak_receipt_class(&window_class(fg_at_send)) {
            unsafe {
                drain_done();
                let _ = PostMessageW(Some(hwnd()), WM_LALIA_SETTEXT, WPARAM(0), LPARAM(0));
            }
            if let Err(e) = wait_done(Duration::from_secs(2)) {
                tracing::warn!("paste: the words could not be kept on the clipboard after a Chromium paste: {e}");
            } else {
                tracing::info!("paste: Chromium window, so the words stay on the clipboard and the previous clipboard is not restored");
            }
            return InsertReport { outcome: InsertOutcome::Pasted, method: "paste".into(), message: None, elapsed_ms: started.elapsed().as_millis() as u64 };
        }

        if opts.restore_clipboard {
            unsafe {
                drain_done();
                let _ = PostMessageW(Some(hwnd()), WM_LALIA_RESTORE, WPARAM(0), LPARAM(0));
            }
            match wait_done(Duration::from_secs(2)) {
                Ok(()) => InsertReport { outcome: InsertOutcome::Pasted, method: "paste".into(), message: None, elapsed_ms: started.elapsed().as_millis() as u64 },
                Err(e) => InsertReport { outcome: InsertOutcome::PastedNoRestore, method: "paste".into(), message: Some(e), elapsed_ms: started.elapsed().as_millis() as u64 },
            }
        } else {
            InsertReport { outcome: InsertOutcome::PastedNoRestore, method: "paste".into(), message: None, elapsed_ms: started.elapsed().as_millis() as u64 }
        }
    }

    /// How long the clipboard must stay free before Ctrl+V goes out. The gaps
    /// between the reads of a clipboard syncer were 0 to 2 ms (24 December 2026).
    const CLIPBOARD_QUIET: Duration = Duration::from_millis(12);

    /// How long to wait for the target to ask for the words before pressing
    /// Ctrl+V a second time, and after it. Chromium and Electron ask 1 to 8 ms
    /// after the key (measured 23 September 2026); a full second leaves room for
    /// a busy window without risking that the first press is still on its way.
    const FIRST_WAIT_MS: u64 = 1_000;
    const SECOND_WAIT_MS: u64 = 1_000;

    /// Waits until the target asks for the words or `budget` runs out.
    fn wait_for_receipt(st: &State, promise_intact: bool, target_is_us: bool, budget: Duration) -> Receipt {
        let started = Instant::now();
        let rx = RENDER_RX.get().unwrap().lock();
        loop {
            let (by_target, after_key) = {
                let sh = st.shared.lock();
                (sh.rendered_by_target, sh.rendered_after_keystroke)
            };
            let v = receipt_verdict(by_target, after_key, promise_intact, target_is_us);
            match receipt_wait(v, by_target, after_key, promise_intact, started.elapsed(), budget) {
                None => return v,
                Some(d) => {
                    let _ = rx.recv_timeout(d);
                }
            }
        }
    }

    /// Layer 3: only copy to the clipboard.
    pub fn copy_only(text: &str) -> InsertReport {
        ensure_started();
        let started = Instant::now();
        let st = STATE.get().unwrap();
        st.shared.lock().pending_text = Some(to_wide(text));
        unsafe {
            drain_done();
            let _ = PostMessageW(Some(hwnd()), WM_LALIA_SETTEXT, WPARAM(0), LPARAM(0));
        }
        match wait_done(Duration::from_secs(2)) {
            Ok(()) => InsertReport { outcome: InsertOutcome::CopiedOnly, method: "copy".into(), message: None, elapsed_ms: started.elapsed().as_millis() as u64 },
            Err(e) => InsertReport { outcome: InsertOutcome::Failed, method: "copy".into(), message: Some(e), elapsed_ms: started.elapsed().as_millis() as u64 },
        }
    }

    /// Layer 2: type the text as Unicode key events.
    pub fn type_text(text: &str) -> InsertReport {
        let started = Instant::now();
        release_modifiers();
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut inputs: Vec<INPUT> = Vec::with_capacity(units.len() * 2);
        for u in units {
            if u == b'\n' as u16 {
                // Enter as a real key so editors treat it as a newline
                inputs.push(key(windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN, false));
                inputs.push(key(windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN, true));
                continue;
            }
            if u == b'\r' as u16 {
                continue;
            }
            for up in [false, true] {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: u, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, time: 0, dwExtraInfo: crate::hotkey::LALIA_INJECT_SIG },
                    },
                });
            }
        }
        let mut sent = 0u32;
        unsafe {
            for chunk in inputs.chunks(64) {
                sent += SendInput(chunk, std::mem::size_of::<INPUT>() as i32);
                std::thread::sleep(Duration::from_millis(4));
            }
        }
        if sent as usize == inputs.len() {
            InsertReport { outcome: InsertOutcome::Typed, method: "type".into(), message: None, elapsed_ms: started.elapsed().as_millis() as u64 }
        } else {
            InsertReport { outcome: InsertOutcome::Failed, method: "type".into(), message: Some(format!("SendInput sent {sent} of {}", inputs.len())), elapsed_ms: started.elapsed().as_millis() as u64 }
        }
    }

    pub fn read_clipboard_string() -> Option<String> {
        ensure_started();
        unsafe {
            if !open_clipboard_retry(hwnd()) {
                return None;
            }
            let t = read_clipboard_text();
            let _ = CloseClipboard();
            t.map(|v| from_wide(&v))
        }
    }

    // ----- focus -----

    pub fn is_process_elevated(pid: u32) -> bool {
        unsafe {
            let Ok(proc_) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
            let mut token = HANDLE::default();
            let elevated = if OpenProcessToken(proc_, TOKEN_QUERY, &mut token).is_ok() {
                let mut info = TOKEN_ELEVATION::default();
                let mut ret = 0u32;
                let ok = GetTokenInformation(token, TokenElevation, Some(&mut info as *mut _ as *mut core::ffi::c_void), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut ret).is_ok();
                let _ = CloseHandle(token);
                ok && info.TokenIsElevated != 0
            } else {
                false
            };
            let _ = CloseHandle(proc_);
            elevated
        }
    }

    pub fn self_elevated() -> bool {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut info = TOKEN_ELEVATION::default();
            let mut ret = 0u32;
            let ok = GetTokenInformation(token, TokenElevation, Some(&mut info as *mut _ as *mut core::ffi::c_void), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut ret).is_ok();
            let _ = CloseHandle(token);
            ok && info.TokenIsElevated != 0
        }
    }

    pub fn process_name(pid: u32) -> String {
        unsafe {
            let Ok(proc_) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
            let mut buf = vec![0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(proc_, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(proc_);
            if !ok {
                return String::new();
            }
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
        }
    }

    pub fn capture_target() -> Target {
        unsafe {
            let h = GetForegroundWindow();
            if h.0.is_null() {
                return Target::default();
            }
            let mut pid = 0u32;
            let tid = GetWindowThreadProcessId(h, Some(&mut pid));
            let len = GetWindowTextLengthW(h);
            let mut title = String::new();
            if len > 0 {
                let mut buf = vec![0u16; len as usize + 1];
                let n = GetWindowTextW(h, &mut buf);
                title = String::from_utf16_lossy(&buf[..n as usize]);
            }
            let elevated = is_process_elevated(pid) && !self_elevated();
            Target { hwnd: h.0 as isize, thread_id: tid, process_id: pid, process_name: process_name(pid), title, elevated, is_password_field: false }
        }
    }

    pub fn foreground_hwnd() -> isize {
        unsafe { GetForegroundWindow().0 as isize }
    }

    pub fn window_alive(hwnd: isize) -> bool {
        unsafe { IsWindow(Some(HWND(hwnd as *mut core::ffi::c_void))).as_bool() }
    }

    /// Bring the target back to the front if focus drifted (for example to our
    /// own overlay). When a plain SetForegroundWindow is refused, a key press
    /// from this program first earns the right to change the foreground.
    ///
    /// That key used to be Alt, the classic trick, but a bare Alt press and
    /// release is also the menu key: Chrome, Firefox and Electron programs move
    /// the focus to their menu, and the Ctrl+V that follows lands there. The
    /// neutral mask key earns the same right and means nothing to any program
    /// (23 September 2026: a test script that pressed it before
    /// SetForegroundWindow brought Notepad, Edge and Claude to the front every
    /// time; this function itself has not been measured yet).
    pub fn restore_focus(target: &Target) -> bool {
        unsafe {
            let h = HWND(target.hwnd as *mut core::ffi::c_void);
            if !IsWindow(Some(h)).as_bool() {
                return false;
            }
            if GetForegroundWindow() == h {
                return true;
            }
            if SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h {
                return true;
            }
            let mask = VIRTUAL_KEY(crate::hotkey::VK_MASK);
            let inputs = [key(mask, false), key(mask, true)];
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            std::thread::sleep(Duration::from_millis(20));
            let _ = SetForegroundWindow(h);
            std::thread::sleep(Duration::from_millis(30));
            GetForegroundWindow() == h
        }
    }

    #[allow(dead_code)]
    fn _unused(_: PCWSTR) {}

    /// What the requests for the words say about one paste.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Receipt {
        /// The target asked for the words: they are in.
        Taken,
        /// Nobody asked at all: nothing was pasted, and pressing again is safe,
        /// except in Chromium and Electron windows (`second_press_is_safe`).
        NotRead,
        /// Somebody else asked first, which spends the promise, so the
        /// target's own read, if any, left no trace.
        Unknown,
    }

    /// How long the target gets to read the words after somebody else did.
    /// A confirmed paste took a median of 66 ms on the development machine (8 to 14
    /// October 2026), so a quarter of a second covers a target reading at the
    /// same moment as the other program.
    const UNKNOWN_GRACE_MS: u64 = 250;

    /// Somebody else already read the words and the target has not: the
    /// promise is spent, so waiting longer cannot turn the answer into Taken.
    /// That holds both when the other reader came after Ctrl+V and when it
    /// came before it (`promise_intact` false): the words are real data from
    /// then on, and no later read reaches `render_pending`. With the Remote
    /// Desktop client or Viber syncing the clipboard, that was 97% of the
    /// dictations measured, each one waiting the full second.
    pub(crate) fn unknown_is_spent(v: Receipt, by_target: u32, after_key: u32, promise_intact: bool) -> bool {
        v == Receipt::Unknown && by_target == 0 && (after_key > 0 || !promise_intact)
    }

    /// How long to wait for the next notice, or `None` to stop now. A spent
    /// promise still gets `UNKNOWN_GRACE_MS` after the key, so the target can
    /// finish its own read before the words are put back on the clipboard,
    /// but never more: no notice can come after it. Until 29 October 2026 the
    /// grace was checked only when a notice arrived, and the wait in between
    /// ran to the end of the budget, so 129 of 130 such pastes took a second.
    pub(crate) fn receipt_wait(v: Receipt, by_target: u32, after_key: u32, promise_intact: bool, waited: Duration, budget: Duration) -> Option<Duration> {
        if v == Receipt::Taken || waited >= budget {
            return None;
        }
        let left = budget - waited;
        if unknown_is_spent(v, by_target, after_key, promise_intact) {
            let grace = Duration::from_millis(UNKNOWN_GRACE_MS);
            if waited >= grace {
                return None;
            }
            return Some(left.min(grace - waited));
        }
        Some(left)
    }

    /// `by_target`: requests from the process that had the focus when Ctrl+V
    /// went out (a reader with no window counts, see `render_pending`).
    /// `after_key`: requests from anyone after the key. `promise_intact`: nobody
    /// asked before the key. `target_is_us`: the target is this program's own
    /// notes window, whose web view reads under another process id.
    pub(crate) fn receipt_verdict(by_target: u32, after_key: u32, promise_intact: bool, target_is_us: bool) -> Receipt {
        if by_target > 0 || (target_is_us && after_key > 0) {
            Receipt::Taken
        } else if !promise_intact || after_key > 0 {
            Receipt::Unknown
        } else {
            Receipt::NotRead
        }
    }

    /// Whether Ctrl+V may be pressed once more after the first press. Only
    /// when nobody asked for the words, and only outside Chromium and
    /// Electron. On 27 September 2026 Claude took both presses of one
    /// dictation without asking for the words either time, and the text came
    /// out twice: there silence proves nothing. The words stay on the
    /// clipboard, one Ctrl+V away.
    pub(crate) fn second_press_is_safe(first: Receipt, weak_target: bool) -> bool {
        first == Receipt::NotRead && !weak_target
    }

    #[cfg(test)]
    mod receipt_tests {
        use super::*;

        #[test]
        fn a_chromium_window_that_did_not_ask_gets_no_second_press() {
            assert!(!second_press_is_safe(Receipt::NotRead, true));
            assert!(second_press_is_safe(Receipt::NotRead, false));
            assert!(!second_press_is_safe(Receipt::Unknown, false));
            assert!(!second_press_is_safe(Receipt::Taken, false));
        }

        #[test]
        fn the_target_asking_is_proof() {
            assert_eq!(receipt_verdict(1, 1, true, false), Receipt::Taken);
            assert_eq!(receipt_verdict(1, 3, true, false), Receipt::Taken);
        }

        /// The one case where a second Ctrl+V cannot double the words.
        #[test]
        fn nobody_asking_means_nothing_was_pasted() {
            assert_eq!(receipt_verdict(0, 0, true, false), Receipt::NotRead);
        }

        #[test]
        fn an_unknown_receipt_stops_waiting_once_settled() {
            let ms = Duration::from_millis;
            let budget = ms(1_000);
            // somebody else read after the key, the target did not: the wait
            // ends at the grace, not at the end of the budget
            assert_eq!(receipt_wait(Receipt::Unknown, 0, 1, true, ms(10), budget), Some(ms(240)));
            assert_eq!(receipt_wait(Receipt::Unknown, 0, 1, true, ms(100), budget), Some(ms(150)));
            assert_eq!(receipt_wait(Receipt::Unknown, 0, 1, true, ms(250), budget), None);
            // somebody read before the key: the promise was already spent, so
            // the same grace and no more (this used to wait the full second)
            assert_eq!(receipt_wait(Receipt::Unknown, 0, 0, false, ms(0), budget), Some(ms(250)));
            assert_eq!(receipt_wait(Receipt::Unknown, 0, 0, false, ms(900), budget), None);
            // nobody asked yet: the whole budget stays open for the target
            assert_eq!(receipt_wait(Receipt::NotRead, 0, 0, true, ms(10), budget), Some(ms(990)));
            assert_eq!(receipt_wait(Receipt::NotRead, 0, 0, true, ms(1_000), budget), None);
            // the target asked: done
            assert_eq!(receipt_wait(Receipt::Taken, 1, 1, true, ms(5), budget), None);
            // a grace never stretches past a smaller budget
            assert_eq!(receipt_wait(Receipt::Unknown, 0, 1, true, ms(10), ms(100)), Some(ms(90)));
        }

        /// A clipboard monitor asking first spends the promise (Handy #502
        /// counted such a read as the target's and restored too early).
        #[test]
        fn another_reader_first_is_never_called_a_failure_or_a_success() {
            assert_eq!(receipt_verdict(0, 0, false, false), Receipt::Unknown);
            assert_eq!(receipt_verdict(0, 1, true, false), Receipt::Unknown);
        }

        /// Chrome, Edge, Claude and Slack keep the words on the clipboard after
        /// a paste; Notepad, Word and Firefox keep the restore.
        #[test]
        fn chromium_windows_keep_the_words_on_the_clipboard() {
            assert!(is_weak_receipt_class("Chrome_WidgetWin_1"));
            assert!(is_weak_receipt_class("Chrome_WidgetWin_0"));
            assert!(!is_weak_receipt_class("Notepad"));
            assert!(!is_weak_receipt_class("OpusApp"));
            assert!(!is_weak_receipt_class("MozillaWindowClass"));
            assert!(!is_weak_receipt_class(""));
        }

        #[test]
        fn our_own_notes_window_reads_through_its_web_view() {
            assert_eq!(receipt_verdict(0, 1, true, true), Receipt::Taken);
            assert_eq!(receipt_verdict(0, 0, true, true), Receipt::NotRead);
        }

        /// The promise is answered on this program's own clipboard thread, so a
        /// read from here must arrive as a render request and be counted.
        #[test]
        fn a_read_of_the_promise_is_counted() {
            ensure_started();
            let st = STATE.get().unwrap();
            let mut h = hwnd();
            let waited = Instant::now();
            while h.is_invalid() && waited.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(10));
                h = hwnd();
            }
            // Borrow the clipboard only when nobody else is using it, and give
            // it back exactly as it was.
            if unsafe { OpenClipboard(Some(h)).is_err() } {
                eprintln!("skipped: the clipboard was held by another process");
                return;
            }
            unsafe { let _ = CloseClipboard(); }
            {
                let mut sh = st.shared.lock();
                sh.pending_text = Some(to_wide("receipt test"));
                sh.keystroke_at = None;
                sh.rendered_after_keystroke = 0;
                sh.rendered_by_target = 0;
                sh.other_readers.clear();
                sh.early_readers.clear();
                sh.last_render = None;
            }
            drain_done();
            unsafe { let _ = PostMessageW(Some(h), WM_LALIA_PUBLISH, WPARAM(0), LPARAM(0)); }
            assert!(wait_done(Duration::from_secs(5)).is_ok(), "publish failed");
            {
                let mut sh = st.shared.lock();
                sh.target_pid = std::process::id();
                sh.keystroke_at = Some(Instant::now());
            }
            let got = read_clipboard_string();
            drain_done();
            unsafe { let _ = PostMessageW(Some(h), WM_LALIA_RESTORE, WPARAM(0), LPARAM(0)); }
            let _ = wait_done(Duration::from_secs(5));
            assert_eq!(got.as_deref(), Some("receipt test"));
            let sh = st.shared.lock();
            assert!(sh.rendered_after_keystroke >= 1, "the read left no receipt");
        }
    }
}

#[cfg(windows)]
pub use win::{capture_target, copy_only, ensure_started, foreground_hwnd, paste, read_clipboard_string, restore_focus, type_text, window_alive};

/// Linux. The paste chord is typed through a virtual keyboard (uinput), which
/// sits below X11 and Wayland, so it reaches whatever window has focus on
/// either. The words go on the X11 clipboard; on a Wayland desktop the app runs
/// under XWayland and the desktop hands the clipboard across.
///
/// Linux gives no sign that a program took the words, so they always stay on
/// the clipboard after pasting, one Ctrl+V away, exactly as 0.9.11 does for
/// Chromium windows on Windows.
#[cfg(target_os = "linux")]
pub mod linux {
    use super::*;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    fn clipboard() -> &'static Mutex<Option<arboard::Clipboard>> {
        static CB: OnceLock<Mutex<Option<arboard::Clipboard>>> = OnceLock::new();
        CB.get_or_init(|| Mutex::new(None))
    }

    fn set_clipboard(text: &str) -> Result<(), String> {
        let mut g = clipboard().lock().map_err(|_| "clipboard lock poisoned".to_string())?;
        if g.is_none() {
            *g = Some(arboard::Clipboard::new().map_err(|e| format!("clipboard: {e}"))?);
        }
        g.as_mut().unwrap().set_text(text.to_string()).map_err(|e| format!("clipboard: {e}"))
    }

    pub fn read_clipboard_string() -> Option<String> {
        let mut g = clipboard().lock().ok()?;
        if g.is_none() {
            *g = arboard::Clipboard::new().ok();
        }
        g.as_mut()?.get_text().ok()
    }

    // ------------------------------------------------------------ keyboard
    /// The virtual keyboard exists, so the paste chord can be typed.
    pub fn virtual_keyboard_ready() -> bool {
        keyboard().lock().map(|g| g.is_some()).unwrap_or(false)
    }

    fn keyboard() -> &'static Mutex<Option<evdev::uinput::VirtualDevice>> {
        static KB: OnceLock<Mutex<Option<evdev::uinput::VirtualDevice>>> = OnceLock::new();
        KB.get_or_init(|| Mutex::new(None))
    }

    fn make_keyboard() -> std::io::Result<evdev::uinput::VirtualDevice> {
        let mut keys = evdev::AttributeSet::<evdev::KeyCode>::new();
        for k in [evdev::KeyCode::KEY_LEFTCTRL, evdev::KeyCode::KEY_LEFTSHIFT, evdev::KeyCode::KEY_V, evdev::KeyCode::KEY_INSERT] {
            keys.insert(k);
        }
        evdev::uinput::VirtualDevice::builder()?
            .name(crate::hotkey::linux::OWN_DEVICE)
            .with_keys(&keys)?
            .build()
    }

    /// Creates the virtual keyboard once. The desktop needs a moment to adopt a
    /// new device, so it is made at start-up, long before the first paste.
    pub fn ensure_started() {
        let mut g = match keyboard().lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if g.is_some() {
            return;
        }
        match make_keyboard() {
            Ok(d) => {
                tracing::info!("insertion: virtual keyboard ready");
                *g = Some(d);
            }
            Err(e) => {
                // Asked again every few seconds by the permission banner; said once.
                static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    tracing::warn!("insertion: no virtual keyboard ({e}); the words will stay on the clipboard for Ctrl+V. /dev/uinput needs the installer's udev rule");
                    crate::journal::warn("insertion.no_uinput", serde_json::json!({ "error": e.to_string() }));
                }
            }
        }
    }

    fn send_chord(shift: bool) -> Result<(), String> {
        use evdev::{EventType, InputEvent, KeyCode};
        let mut g = keyboard().lock().map_err(|_| "keyboard lock poisoned".to_string())?;
        if g.is_none() {
            *g = Some(make_keyboard().map_err(|e| format!("no virtual keyboard: {e}"))?);
            std::thread::sleep(Duration::from_millis(250));
        }
        let dev = g.as_mut().unwrap();
        let key = |k: KeyCode, v: i32| InputEvent::new(EventType::KEY.0, k.code(), v);
        let mut down = vec![key(KeyCode::KEY_LEFTCTRL, 1)];
        if shift {
            down.push(key(KeyCode::KEY_LEFTSHIFT, 1));
        }
        down.push(key(KeyCode::KEY_V, 1));
        dev.emit(&down).map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(20));
        let mut up = vec![key(KeyCode::KEY_V, 0)];
        if shift {
            up.push(key(KeyCode::KEY_LEFTSHIFT, 0));
        }
        up.push(key(KeyCode::KEY_LEFTCTRL, 0));
        dev.emit(&up).map_err(|e| e.to_string())
    }

    fn report(outcome: InsertOutcome, method: &str, message: Option<&str>, started: Instant) -> InsertReport {
        InsertReport { outcome, method: method.into(), message: message.map(|m| m.to_string()), elapsed_ms: started.elapsed().as_millis() as u64 }
    }

    pub fn copy_only(text: &str) -> InsertReport {
        let started = Instant::now();
        match set_clipboard(text) {
            Ok(()) => report(InsertOutcome::CopiedOnly, "copy", None, started),
            Err(e) => {
                tracing::error!("insertion: {e}");
                report(InsertOutcome::Failed, "copy", Some(&e), started)
            }
        }
    }

    pub fn paste(text: &str, opts: &InsertOptions) -> InsertReport {
        let started = Instant::now();
        if let Err(e) = set_clipboard(text) {
            tracing::error!("insertion: {e}");
            return report(InsertOutcome::Failed, "paste", Some(&e), started);
        }
        // Let the clipboard settle and the hotkey's own release pass through.
        std::thread::sleep(Duration::from_millis(opts.settle_ms.clamp(60, 400)));
        match send_chord(opts.shift_paste) {
            Ok(()) => {
                tracing::info!(
                    "paste: Ctrl+{}V typed through the virtual keyboard; the words stay on the clipboard",
                    if opts.shift_paste { "Shift+" } else { "" }
                );
                std::thread::sleep(Duration::from_millis(80));
                report(InsertOutcome::PastedNoRestore, "paste", None, started)
            }
            Err(e) => {
                tracing::warn!("paste: could not type the chord ({e}); the words are on the clipboard");
                report(InsertOutcome::CopiedOnly, "copy", Some("msg_not_taken"), started)
            }
        }
    }

    /// Typing key by key needs a keymap per layout; the paste path covers it.
    pub fn type_text(text: &str) -> InsertReport {
        paste(text, &InsertOptions { restore_clipboard: false, settle_ms: 80, shift_paste: false })
    }

    // ------------------------------------------------------------ windows
    /// A Wayland session hides every native window from an X11 client, so
    /// there the target is unknown and the chord goes to whatever has focus.
    fn wayland_session() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").map(|v| v.eq_ignore_ascii_case("wayland")).unwrap_or(false)
    }

    fn x11() -> Option<(x11rb::rust_connection::RustConnection, u32)> {
        use x11rb::connection::Connection;
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        Some((conn, root))
    }

    fn atom(conn: &impl x11rb::connection::Connection, name: &str) -> Option<u32> {
        use x11rb::protocol::xproto::ConnectionExt;
        Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
    }

    fn prop(conn: &impl x11rb::connection::Connection, win: u32, name: &str, ty: u32) -> Option<Vec<u8>> {
        use x11rb::protocol::xproto::ConnectionExt;
        let a = atom(conn, name)?;
        let r = conn.get_property(false, win, a, ty, 0, 4096).ok()?.reply().ok()?;
        if r.value.is_empty() {
            None
        } else {
            Some(r.value)
        }
    }

    fn active_window(conn: &impl x11rb::connection::Connection, root: u32) -> Option<u32> {
        let v = prop(conn, root, "_NET_ACTIVE_WINDOW", u32::from(x11rb::protocol::xproto::AtomEnum::WINDOW))?;
        let w = u32::from_ne_bytes(v.get(0..4)?.try_into().ok()?);
        if w == 0 {
            None
        } else {
            Some(w)
        }
    }

    /// The executable's own file name. /proc/<pid>/comm is cut at 15 bytes,
    /// so "gnome-terminal-server" came back as "gnome-terminal-", the terminal
    /// went unrecognised and got Ctrl+V, which a terminal ignores (26 September
    /// 2026, first Linux test). The link to the executable has the whole name.
    pub fn process_name(pid: u32) -> String {
        if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) {
            if let Some(n) = exe.file_name().and_then(|n| n.to_str()) {
                return n.to_string();
            }
        }
        std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|s| s.trim().to_string()).unwrap_or_default()
    }

    pub fn capture_target() -> Target {
        if wayland_session() {
            return Target::default();
        }
        let Some((conn, root)) = x11() else { return Target::default() };
        let Some(w) = active_window(&conn, root) else { return Target::default() };
        let cardinal = u32::from(x11rb::protocol::xproto::AtomEnum::CARDINAL);
        let pid = prop(&conn, w, "_NET_WM_PID", cardinal)
            .and_then(|v| v.get(0..4).and_then(|b| b.try_into().ok()).map(u32::from_ne_bytes))
            .unwrap_or(0);
        let utf8 = atom(&conn, "UTF8_STRING").unwrap_or(0);
        let title = prop(&conn, w, "_NET_WM_NAME", utf8).map(|v| String::from_utf8_lossy(&v).to_string()).unwrap_or_default();
        Target {
            hwnd: w as isize,
            thread_id: 0,
            process_id: pid,
            process_name: if pid > 0 { process_name(pid) } else { String::new() },
            title,
            elevated: false,
            is_password_field: false,
        }
    }

    pub fn foreground_hwnd() -> isize {
        if wayland_session() {
            return 0;
        }
        x11().and_then(|(c, r)| active_window(&c, r)).map(|w| w as isize).unwrap_or(0)
    }

    pub fn window_alive(hwnd: isize) -> bool {
        if hwnd == 0 {
            return true;
        }
        use x11rb::protocol::xproto::ConnectionExt;
        match x11() {
            Some((c, _)) => c.get_window_attributes(hwnd as u32).ok().and_then(|r| r.reply().ok()).is_some(),
            None => true,
        }
    }

    /// Asks the window manager to bring the target back, then checks.
    pub fn restore_focus(target: &Target) -> bool {
        if target.hwnd == 0 {
            return true;
        }
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};
        let Some((conn, root)) = x11() else { return false };
        let Some(a) = atom(&conn, "_NET_ACTIVE_WINDOW") else { return false };
        let ev = ClientMessageEvent::new(32, target.hwnd as u32, a, [2u32, 0, 0, 0, 0]);
        let _ = conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev);
        let _ = conn.flush();
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(30));
            if active_window(&conn, root) == Some(target.hwnd as u32) {
                return true;
            }
        }
        false
    }
}

#[cfg(target_os = "linux")]
pub use linux::{capture_target, copy_only, ensure_started, foreground_hwnd, paste, read_clipboard_string, restore_focus, type_text, window_alive};

/// Presses Enter once, for "press enter" said at the end of a dictation
/// (`cleanup::voice_enter`). Called only after the words went in, so a chat
/// box sends the message the user just spoke. Returns whether the key went out.
#[cfg(windows)]
pub fn press_enter() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_RETURN};
    let key = |up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_RETURN, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: crate::hotkey::LALIA_INJECT_SIG } },
    };
    // As before a paste: the stop chord may still be held, and Ctrl+Win+Enter
    // turns Narrator on instead of sending anything.
    let held = win::wait_for_modifier_release(Duration::from_millis(400));
    if !held.is_empty() {
        tracing::debug!("enter: modifiers still held after 400 ms: {held:?}; releasing them");
    }
    win::release_modifiers();
    let inputs = [key(false), key(true)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == 2 }
}

#[cfg(not(windows))]
pub fn press_enter() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn capture_target() -> Target {
    Target::default()
}
