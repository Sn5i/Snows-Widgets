//! RAM Optimizer: free memory the same way dedicated memory optimizers do.
//!
//! * **Optimize** (no admin needed): ask every process we may touch to trim its working set
//!   (`EmptyWorkingSet`). Pages that are not in active use move to the standby list, so they
//!   count as available again; Windows pages them back in on demand.
//! * **Deep clean** (needs administrator): additionally purge the standby list, so cached
//!   pages are returned as free memory (`NtSetSystemInformation` + `MemoryPurgeStandbyList`).
//!
//! Both are safe to run at any time, but trimming can make apps briefly slower while they page
//! data back in, which is why automatic optimizing is opt-in and rate-limited.

use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, LUID},
    Security::{
        AdjustTokenPrivileges, GetTokenInformation, LookupPrivilegeValueW, TokenElevation,
        LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION,
        TOKEN_PRIVILEGES, TOKEN_QUERY,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::EmptyWorkingSet,
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SET_QUOTA,
        },
    },
};

#[link(name = "ntdll")]
extern "system" {
    fn NtSetSystemInformation(class: i32, info: *mut core::ffi::c_void, length: u32) -> i32;
}

/// SYSTEM_INFORMATION_CLASS::SystemMemoryListInformation
const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
/// SYSTEM_MEMORY_LIST_COMMAND::MemoryPurgeStandbyList
const MEMORY_PURGE_STANDBY_LIST: i32 = 4;

/// What one optimize run achieved.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OptimizeResult {
    /// Bytes of available memory gained (never negative).
    pub freed_bytes: u64,
    /// Processes whose working set was trimmed.
    pub trimmed_processes: u32,
    /// Whether the standby list was purged as well.
    pub deep_cleaned: bool,
    /// RAM in use before and after, in percent.
    pub used_before: f64,
    pub used_after: f64,
}

/// Available physical memory and load percentage.
fn memory_status() -> (u64, f64) {
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return (0, 0.0);
    }
    let used = if status.ullTotalPhys > 0 {
        100.0 * (status.ullTotalPhys - status.ullAvailPhys) as f64 / status.ullTotalPhys as f64
    } else {
        0.0
    };
    (status.ullAvailPhys, used)
}

/// True when Snow's Widgets is running as administrator.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Enable a privilege (e.g. "SeProfileSingleProcessPrivilege") on our own token.
fn enable_privilege(name: &str) -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return false;
        }
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut luid = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        let mut ok = LookupPrivilegeValueW(std::ptr::null(), wide.as_ptr(), &mut luid) != 0;
        if ok {
            let privileges = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            ok = AdjustTokenPrivileges(
                token,
                0,
                &privileges,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) != 0
                && windows_sys::Win32::Foundation::GetLastError() == 0;
        }
        CloseHandle(token);
        ok
    }
}

/// Trim the working set of every process we are allowed to open. Returns how many were trimmed.
fn trim_all_working_sets() -> u32 {
    let mut trimmed = 0;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot as isize == -1 {
            return 0;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            // Skip the idle and System processes.
            if entry.th32ProcessID > 4 {
                let process = OpenProcess(
                    PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                    0,
                    entry.th32ProcessID,
                );
                if !process.is_null() {
                    if EmptyWorkingSet(process) != 0 {
                        trimmed += 1;
                    }
                    CloseHandle(process);
                }
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    trimmed
}

/// Purge the standby list. Needs administrator rights; returns false otherwise.
fn purge_standby_list() -> bool {
    if !is_elevated() || !enable_privilege("SeProfileSingleProcessPrivilege") {
        return false;
    }
    let mut command = MEMORY_PURGE_STANDBY_LIST;
    let status = unsafe {
        NtSetSystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&mut command as *mut i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    status >= 0
}

/// Last run, used to rate-limit automatic optimizing.
static LAST_RUN: Mutex<Option<Instant>> = Mutex::new(None);

/// Free memory now. `deep` also purges the standby list when running as administrator.
pub fn optimize(deep: bool) -> OptimizeResult {
    let (available_before, used_before) = memory_status();
    let trimmed_processes = trim_all_working_sets();
    let deep_cleaned = deep && purge_standby_list();
    // Give the memory manager a moment to move the trimmed pages.
    std::thread::sleep(Duration::from_millis(400));
    let (available_after, used_after) = memory_status();
    *LAST_RUN.lock().unwrap() = Some(Instant::now());
    OptimizeResult {
        freed_bytes: available_after.saturating_sub(available_before),
        trimmed_processes,
        deep_cleaned,
        used_before,
        used_after,
    }
}

/// Optimize automatically when RAM use is above `threshold` percent, at most every 10 minutes.
pub fn auto_optimize_if_needed(threshold: f64, deep: bool) -> Option<OptimizeResult> {
    let (_, used) = memory_status();
    if used < threshold {
        return None;
    }
    let recently = LAST_RUN
        .lock()
        .unwrap()
        .map(|t| t.elapsed() < Duration::from_secs(600))
        .unwrap_or(false);
    if recently {
        return None;
    }
    Some(optimize(deep))
}

/// Background check (once a minute): if a RAM Optimizer widget has automatic optimizing on and
/// RAM use is above its threshold, optimize and tell the widgets what was freed.
pub fn start_auto(app: tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        let rule = {
            let store = app.state::<crate::state::Store>();
            let state = store.state.lock().unwrap();
            state
                .widgets
                .iter()
                .filter(|w| w.enabled && w.kind == "ram")
                .filter(|w| w.config.get("autoOptimize").and_then(|v| v.as_bool()) == Some(true))
                .map(|w| {
                    let threshold = w
                        .config
                        .get("autoOptimizeAt")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(85.0);
                    let deep = w.config.get("deepClean").and_then(|v| v.as_bool()) == Some(true);
                    (threshold, deep)
                })
                .next()
        };
        if let Some((threshold, deep)) = rule {
            if let Some(result) = auto_optimize_if_needed(threshold, deep) {
                let _ = app.emit("ram-optimized", result);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    /// Runs a real optimize on this PC (no admin). `cargo test --lib memory -- --ignored`
    #[test]
    #[ignore]
    fn optimize_runs() {
        let result = super::optimize(false);
        println!("{result:?}");
        assert!(result.trimmed_processes > 0);
        assert!(!result.deep_cleaned);
    }
}
