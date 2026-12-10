//! Windows can keep the microphone from desktop apps (Settings, Privacy,
//! Microphone). Then the stream still opens but only silence comes in, and a
//! dictation ends in "nothing heard" with no hint why (0.9.25). The three
//! switches live in the registry as "Allow" or "Deny":
//! - this device (HKLM ...\ConsentStore\microphone),
//! - all apps for this user (HKCU ...\ConsentStore\microphone),
//! - desktop apps for this user (HKCU ...\ConsentStore\microphone\NonPackaged).
//! Only a "Deny" counts: a missing value or an unreadable key is "allowed",
//! so a Windows that does things differently never loses its dictation.

use std::sync::atomic::{AtomicBool, Ordering};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

/// Which switch keeps the microphone away, from the three values as read.
pub fn blocked_by(device: Option<&str>, all_apps: Option<&str>, desktop_apps: Option<&str>) -> Option<&'static str> {
    let deny = |v: Option<&str>| v.is_some_and(|v| v.trim().eq_ignore_ascii_case("deny"));
    if deny(device) {
        Some("device")
    } else if deny(all_apps) {
        Some("all_apps")
    } else if deny(desktop_apps) {
        Some("desktop_apps")
    } else {
        None
    }
}

/// Whether a switch surely keeps the microphone from a desktop app like this
/// one: the device switch or the desktop apps switch. The "all apps" switch
/// alone is not proof on every Windows version, so it only explains a silent
/// recording afterwards and never stops one from starting.
pub fn surely_blocked(which: Option<&'static str>) -> bool {
    matches!(which, Some("device") | Some("desktop_apps"))
}

/// The switch that keeps the microphone from this app right now, if any.
pub fn blocked() -> Option<&'static str> {
    #[cfg(windows)]
    {
        let device = win::read(true, KEY);
        let all_apps = win::read(false, KEY);
        let desktop_apps = win::read(false, &format!(r"{KEY}\NonPackaged"));
        blocked_by(device.as_deref(), all_apps.as_deref(), desktop_apps.as_deref())
    }
    #[cfg(not(windows))]
    {
        None
    }
}

static SETTINGS_OPENED: AtomicBool = AtomicBool::new(false);

/// Opens the microphone page of Windows Settings, once a run: a second
/// blocked dictation only says so on the pill.
pub fn open_settings_once() {
    if SETTINGS_OPENED.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Err(e) = std::process::Command::new("explorer").arg("ms-settings:privacy-microphone").creation_flags(CREATE_NO_WINDOW).spawn() {
            tracing::warn!("could not open the microphone privacy settings: {e}");
        }
    }
}

#[cfg(windows)]
mod win {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    /// The "Value" string under the key, or None.
    pub(super) fn read(machine: bool, key: &str) -> Option<String> {
        let root = if machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
        let key = HSTRING::from(key);
        let name = HSTRING::from("Value");
        let mut buf = [0u16; 64];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: the buffer and its size in bytes are passed together and
        // live for the call; RRF_RT_REG_SZ makes Windows end the text with 0.
        let rc = unsafe {
            RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_deny_keeps_the_microphone_away() {
        assert_eq!(blocked_by(Some("Allow"), Some("Allow"), Some("Allow")), None);
        assert_eq!(blocked_by(None, None, None), None);
        assert_eq!(blocked_by(Some("Allow"), Some("Allow"), Some("Deny")), Some("desktop_apps"));
        assert_eq!(blocked_by(Some("Allow"), Some("deny"), None), Some("all_apps"));
        assert_eq!(blocked_by(Some("Deny"), Some("Deny"), Some("Deny")), Some("device"));
        assert_eq!(blocked_by(Some("Prompt"), None, None), None);
        assert!(surely_blocked(Some("desktop_apps")) && surely_blocked(Some("device")));
        assert!(!surely_blocked(Some("all_apps")) && !surely_blocked(None));
    }

    /// The switches on this PC, for a look by hand.
    #[test]
    #[ignore]
    fn reads_this_pc() {
        #[cfg(windows)]
        println!("device {:?}, all apps {:?}, desktop apps {:?}, blocked {:?}", win::read(true, KEY), win::read(false, KEY), win::read(false, &format!(r"{KEY}\NonPackaged")), blocked());
    }
}
