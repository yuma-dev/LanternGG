//! Cheap process lookups (Windows).
//!
//! PERF: these replace `sysinfo::System::refresh_processes(All, true)`, which opens EVERY process
//! on the machine and reads its exe path, command line, memory and CPU stats, fanned out over a
//! rayon pool with one thread per logical core. Lantern ran that from the overlay tracker (twice
//! every 2 s), from every augment auto-scan (every 350 ms, 90 ms with chips up) and from each
//! LCU discovery loop; profiled at up to ~70% of a core spread over 18 threads, all in
//! NtQuerySystemInformation / NtOpenProcess / NtQueryInformationProcess. Every caller only needed
//! "which pids have this exe name" (plus one exe path), which a single Toolhelp snapshot answers.

use std::collections::HashSet;
use std::path::PathBuf;

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Visit (pid, exe file name) for every running process. One snapshot, no per-process open.
#[cfg(windows)]
fn for_each_process(mut f: impl FnMut(u32, &str)) {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                f(entry.th32ProcessID, &name);
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
}

/// PIDs of running processes whose exe name contains any of `names` (same matching rule the
/// sysinfo-based code used: substring of the process name).
pub fn pids_named(names: &[&str]) -> HashSet<u32> {
    let mut out = HashSet::new();
    for_each_process(|pid, name| {
        if names.iter().any(|want| name.contains(want)) {
            out.insert(pid);
        }
    });
    out
}

/// (pid, exe name) of every running process whose name contains any of `names` - one snapshot
/// for several lookups (the tracker needs the client AND the game pid sets every refresh).
pub fn matching(names: &[&str]) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for_each_process(|pid, name| {
        if names.iter().any(|want| name.contains(want)) {
            out.push((pid, name.to_string()));
        }
    });
    out
}

/// Exe file name of `pid`, if it is running.
pub fn name_of(pid: u32) -> Option<String> {
    let mut found = None;
    for_each_process(|p, name| {
        if p == pid && found.is_none() {
            found = Some(name.to_string());
        }
    });
    found
}

#[cfg(windows)]
/// Full exe path of `pid` (PROCESS_QUERY_LIMITED_INFORMATION - works for most non-protected
/// processes without elevation; None for an elevated process when we are not).
pub fn exe_path(pid: u32) -> Option<PathBuf> {
    use windows::core::PWSTR;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// Non-Windows: no League client to find (the desktop app is Windows-only); keeps lcu.rs compiling.
#[cfg(not(windows))]
fn for_each_process(_f: impl FnMut(u32, &str)) {}

#[cfg(not(windows))]
pub fn exe_path(_pid: u32) -> Option<PathBuf> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn finds_own_process_by_name_and_path() {
        let me = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let file = exe.file_name().unwrap().to_string_lossy().into_owned();
        assert!(pids_named(&[&file]).contains(&me), "own pid not found by exe name {file}");
        assert_eq!(name_of(me).as_deref(), Some(file.as_str()));
        assert!(matching(&[&file]).iter().any(|(p, n)| *p == me && *n == file));
        let path = exe_path(me).expect("exe_path for own pid");
        assert_eq!(
            path.canonicalize().unwrap(),
            exe.canonicalize().unwrap(),
            "exe_path must return the full image path"
        );
    }

    #[test]
    fn unknown_name_and_pid() {
        assert!(pids_named(&["definitely-not-a-running-process-xyz"]).is_empty());
        assert_eq!(name_of(u32::MAX - 1), None);
    }
}
