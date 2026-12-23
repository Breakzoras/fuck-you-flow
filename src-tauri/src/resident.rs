//! How much RAM a process holds right now, and whether the speech engine has
//! been put to sleep by Windows.
//!
//! When RAM runs short, Windows moves the memory of quiet programs to the
//! page file, down to about 1 MB for the speech engine. The next dictation
//! then waits until it is read back: on 23 December 2026, with the page file
//! on a busy hard disk, the first piece took 4 to 11 s where 1 s is normal.
//! Asking for a minimum working set did not help (256 MB asked and granted,
//! 9 MB left two minutes later), so the engine is woken at the key press
//! instead, while the user still speaks.

/// An engine in use holds 54 to 135 MB (the model itself is on the card).
const ASLEEP_UNDER_MB: u64 = 40;

pub fn engine_is_asleep(ram_mb: Option<u64>) -> bool {
    ram_mb.is_some_and(|m| m < ASLEEP_UNDER_MB)
}

/// RAM the process holds right now, in MB.
#[cfg(windows)]
pub fn ram_now_mb(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut m = PROCESS_MEMORY_COUNTERS::default();
        let read = GetProcessMemoryInfo(p, &mut m, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        let _ = CloseHandle(p);
        read.ok()?;
        Some(m.WorkingSetSize as u64 / (1024 * 1024))
    }
}

#[cfg(not(windows))]
pub fn ram_now_mb(_pid: u32) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_swapped_out_engine_is_asleep() {
        assert!(engine_is_asleep(Some(1)));
        assert!(!engine_is_asleep(Some(54)));
        // Unknown (cloud engine, Linux, no engine): leave it alone.
        assert!(!engine_is_asleep(None));
    }

    #[cfg(windows)]
    #[test]
    fn this_process_holds_some_ram() {
        assert!(ram_now_mb(std::process::id()).unwrap() > 0);
    }
}
