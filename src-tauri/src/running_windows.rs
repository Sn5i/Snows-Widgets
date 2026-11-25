//! Enumerate individual top-level app windows, without touching the recording backend.
use serde::Serialize;
use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, OnceLock},
};
use tauri::AppHandle;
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
    pub active: bool,
    pub minimized: bool,
}
fn icon_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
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
        || (GetWindow(h, GW_OWNER) != std::ptr::null_mut() && ex & WS_EX_APPWINDOW == 0)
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
        active: GetForegroundWindow() == h,
        minimized: IsIconic(h) != 0,
    });
    1
}
pub fn list(app: &AppHandle) -> Vec<AppWindow> {
    let mut rows: Vec<AppWindow> = Vec::new();
    unsafe {
        EnumWindows(Some(collect), (&mut rows as *mut Vec<AppWindow>) as LPARAM);
    }
    let mut paths = HashMap::new();
    for row in &mut rows {
        row.path = paths
            .entry(row.pid)
            .or_insert_with(|| unsafe { path(row.pid) })
            .clone();
        row.name = Path::new(&row.path)
            .file_stem()
            .and_then(|x| x.to_str())
            .filter(|x| !x.is_empty())
            .unwrap_or("Application")
            .to_string();
        if !row.path.is_empty() {
            let cached = icon_cache().lock().unwrap().get(&row.path).cloned();
            row.icon_path = match cached {
                Some(v) => v,
                None => {
                    let v = crate::icons::inspect(app, &row.path).icon_path;
                    let mut c = icon_cache().lock().unwrap();
                    if c.len() >= 256 {
                        c.clear();
                    }
                    c.insert(row.path.clone(), v.clone());
                    v
                }
            };
        }
    }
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
