//! Enumerate individual top-level app windows, without touching the recording backend.
use serde::Serialize;
use std::{collections::HashMap, path::Path};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    Foundation::{CloseHandle, BOOL, HWND, LPARAM},
    Graphics::Dwm::DwmGetWindowAttribute,
    System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::WindowsAndMessaging::*,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppWindow {
    pub hwnd: String,
    pub pid: u32,
    pub title: String,
    pub path: String,
    pub name: String,
    pub icon_path: Option<String>,
    /// The app id Windows groups the window under ("" if none).
    pub aumid: String,
    pub active: bool,
    pub minimized: bool,
}
unsafe fn title(h: HWND) -> String {
    let mut buf = [0u16; 1024];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
unsafe fn path(pid: u32) -> String {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p.is_null() {
        return String::new();
    }
    let mut buf = vec![0u16; 32768];
    let mut n = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n);
    CloseHandle(p);
    if ok == 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..n as usize])
    }
}
unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    if IsWindowVisible(h) == 0 {
        return 1;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW != 0
        || (!GetWindow(h, GW_OWNER).is_null() && ex & WS_EX_APPWINDOW == 0)
    {
        return 1;
    }
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(h, 14, (&mut cloaked as *mut u32).cast(), 4) == 0 && cloaked != 0 {
        return 1;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == 0 || pid == std::process::id() {
        return 1;
    }
    let t = title(h);
    if t.trim().is_empty() {
        return 1;
    }
    let mut class = [0u16; 128];
    let n = GetClassNameW(h, class.as_mut_ptr(), class.len() as i32);
    let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
    if matches!(
        class.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "ForegroundStaging"
    ) {
        return 1;
    }
    let rows = &mut *(l as *mut Vec<AppWindow>);
    rows.push(AppWindow {
        hwnd: format!("{}", h as usize),
        pid,
        title: t,
        path: String::new(),
        name: String::new(),
        icon_path: None,
        aumid: String::new(),
        active: GetForegroundWindow() == h,
        minimized: IsIconic(h) != 0,
    });
    1
}
/// The exe behind a Store app's frame window, or None (e.g. while it's minimized).
unsafe fn store_app_path(hwnd: &str) -> Option<String> {
    let frame = hwnd.parse::<usize>().ok()? as HWND;
    let class: Vec<u16> = "Windows.UI.Core.CoreWindow\0".encode_utf16().collect();
    let core = FindWindowExW(frame, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
    if core.is_null() {
        return None;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(core, &mut pid);
    let p = path(pid);
    (!p.is_empty()).then_some(p)
}

pub fn list(app: &AppHandle) -> Vec<AppWindow> {
    let mut rows: Vec<AppWindow> = Vec::new();
    unsafe {
        EnumWindows(Some(collect), (&mut rows as *mut Vec<AppWindow>) as LPARAM);
    }
    let data_dir = app.path().app_data_dir().ok();
    let mut paths = HashMap::new();
    for row in &mut rows {
        row.path = paths
            .entry(row.pid)
            .or_insert_with(|| unsafe { path(row.pid) })
            .clone();
        // Store apps (Settings, Calculator...) run inside ApplicationFrameHost; the real app is
        // the process behind its CoreWindow child. Use that for the name and icon.
        if row.path.to_lowercase().ends_with("\\applicationframehost.exe") {
            if let Some(real) = unsafe { store_app_path(&row.hwnd) } {
                row.path = real;
            }
        }
        row.name = Path::new(&row.path)
            .file_stem()
            .and_then(|x| x.to_str())
            .filter(|x| !x.is_empty())
            .unwrap_or("Application")
            .to_string();
        // The icon the taskbar would show: a Store app's logo, the window's own icon for apps
        // run by a host program (Java...), else the program's icon.
        let h = row.hwnd.parse::<usize>().unwrap_or(0) as isize;
        row.aumid = crate::glass_apps::window_aumid(h);
        if row.aumid.is_empty() {
            row.aumid = crate::glass_apps::process_aumid(row.pid);
        }
        let src = if row.aumid.contains('!') {
            Some(crate::glass_apps::IconSrc::Shell(format!("shell:AppsFolder\\{}", row.aumid)))
        } else if crate::glass_apps::is_host(&row.path) {
            Some(crate::glass_apps::IconSrc::Window(h, row.path.clone()))
        } else if !row.path.is_empty() {
            Some(crate::glass_apps::IconSrc::Shell(row.path.clone()))
        } else {
            None
        };
        if let (Some(src), Some(dir)) = (src, data_dir.as_ref()) {
            row.icon_path = crate::glass_apps::icon_for(dir, src);
        }
    }
    crate::glass_apps::set_known(rows.iter().map(|r| r.hwnd.parse::<usize>().unwrap_or(0) as isize));
    rows.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    rows
}
pub fn act(hwnd: &str, pid: u32, action: &str) -> Result<(), String> {
    let h = hwnd.parse::<usize>().map_err(|_| "Invalid window handle")? as HWND;
    unsafe {
        let mut actual = 0;
        GetWindowThreadProcessId(h, &mut actual);
        if h.is_null()
            || actual != pid
            || pid == 0
            || pid == std::process::id()
            || IsWindow(h) == 0
            || IsWindowVisible(h) == 0
            || title(h).trim().is_empty()
        {
            return Err("Window is no longer available".into());
        }
        match action {
            "close" => {
                if PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
                    return Err("Windows rejected the close request".into());
                }
            }
            "minimize" => {
                if ShowWindowAsync(h, SW_SHOWMINNOACTIVE) == 0 {
                    return Err("Windows rejected minimize".into());
                }
            }
            "activate" => {
                if IsIconic(h) != 0 {
                    if ShowWindowAsync(h, SW_RESTORE) == 0 {
                        return Err("Windows rejected restore".into());
                    }
                    for _ in 0..30 {
                        if IsIconic(h) == 0 {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    if IsIconic(h) != 0 {
                        return Err("Window did not restore in time".into());
                    }
                }
                let mut current = 0;
                GetWindowThreadProcessId(h, &mut current);
                if current != pid || IsWindow(h) == 0 {
                    return Err("Window is no longer available".into());
                }
                if GetForegroundWindow() != h && SetForegroundWindow(h) == 0 {
                    return Err(
                        "Window restored, but Windows did not permit focus switching; click again"
                            .into(),
                    );
                }
            }
            _ => return Err("Unknown window action".into()),
        }
    }
    Ok(())
}
