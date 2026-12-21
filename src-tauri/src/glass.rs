//! v1.0 Glass bar: a picture of what's behind the bar, so the frontend can draw it blurred.
//!
//! Windows only blurs app windows when "Transparency effects" is on, so we draw the glass
//! ourselves from a picture of what's behind the bar:
//! - Taskbar always shown: maximized windows never cover the taskbar's strip, so what's behind
//!   is the desktop. We ask Windows to draw the desktop layer (PrintWindow on Progman).
//! - Auto-hide: while the dock is hidden we copy the real screen at the bottom (a maximized
//!   window, a video, a live wallpaper) every ~0.6 s, so the dock matches it when it slides in.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Extra picture around the bar (screen pixels), so the blur has no faded edges.
const PAD: i32 = 60;

/// Set by the bar: Windows auto-hide is on in Glass mode.
pub static AUTOHIDE: AtomicBool = AtomicBool::new(false);
/// Set by the bar: the dock is hidden right now, so the screen at the bottom shows what's behind.
pub static BEHIND_VISIBLE: AtomicBool = AtomicBool::new(false);
/// The newest screen picture taken while the dock was hidden.
static LAST_SCREEN: Mutex<Option<GlassBackdrop>> = Mutex::new(None);
static WATCHING: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GlassBackdrop {
    /// A JPEG inside the app's data folder (the only place the webview may load files from).
    pub path: String,
    /// The picture covers the bar's rectangle grown by `pad` screen pixels on every side.
    pub pad: i32,
    pub bar: [i32; 4],
}

/// The primary taskbar, its monitor, and the bar's rectangle: the taskbar's spot when it's up
/// (with auto-hide the taskbar itself may be slid down below the screen).
fn tray() -> Option<(windows_sys::Win32::Foundation::HWND, [i32; 4])> {
    use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    unsafe {
        let tray = FindWindowW(class.as_ptr(), std::ptr::null());
        if tray.is_null() {
            return None;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(tray, &mut r) == 0 {
            return None;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(tray, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return None;
        }
        let m = mi.rcMonitor;
        let th = (r.bottom - r.top).max(24);
        Some((tray, [m.left, m.bottom - th, m.right, m.bottom]))
    }
}
/// The desktop strip behind `bar` (grown by PAD), as tightly packed RGB rows. Pixels outside
/// the bar's monitor repeat the nearest edge, so other screens never bleed in.
/// `screen`: copy the real screen (auto-hide, dock hidden) instead of the desktop layer.
fn capture_behind(
    bar: [i32; 4],
    screen_copy: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let progman_class: Vec<u16> = "Progman\0".encode_utf16().collect();
        let desk = FindWindowW(progman_class.as_ptr(), std::ptr::null());
        if desk.is_null() {
            return None;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let centre = windows_sys::Win32::Foundation::POINT {
            x: (bar[0] + bar[2]) / 2,
            y: (bar[1] + bar[3]) / 2,
        };
        if GetMonitorInfoW(MonitorFromPoint(centre, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return None;
        }
        let m = mi.rcMonitor;
        // The part of the grown bar that lies on its monitor.
        let cx0 = (bar[0] - PAD).max(m.left);
        let cy0 = (bar[1] - PAD).max(m.top);
        let cx1 = (bar[2] + PAD).min(m.right);
        let cy1 = (bar[3] + PAD).min(m.bottom);
        let (cw, ch) = (cx1 - cx0, cy1 - cy0);
        if cw <= 0 || ch <= 0 {
            return None;
        }
        // Progman spans the whole virtual screen; PrintWindow draws it at (0, 0).
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let screen = GetDC(std::ptr::null_mut());
        let full_dc = CreateCompatibleDC(screen);
        // The desktop layer is drawn whole; a screen copy needs no big bitmap.
        let (fw, fh) = if screen_copy { (1, 1) } else { (vw, vh) };
        let full = CreateCompatibleBitmap(screen, fw, fh);
        let crop_dc = CreateCompatibleDC(screen);
        let crop = CreateCompatibleBitmap(screen, cw, ch);
        let old_full = SelectObject(full_dc, full);
        let old_crop = SelectObject(crop_dc, crop);
        let ok = if screen_copy {
            BitBlt(crop_dc, 0, 0, cw, ch, screen, cx0, cy0, SRCCOPY) != 0
        } else {
            PrintWindow(desk, full_dc, 2) != 0 // PW_RENDERFULLCONTENT
                && BitBlt(crop_dc, 0, 0, cw, ch, full_dc, cx0 - vx, cy0 - vy, SRCCOPY) != 0
        };
        SelectObject(full_dc, old_full);
        DeleteObject(full);
        DeleteDC(full_dc);
        let mut bgra = vec![0u8; (cw * ch * 4) as usize];
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = cw;
        info.bmiHeader.biHeight = -ch; // top-down rows
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        SelectObject(crop_dc, old_crop);
        let got = ok
            && GetDIBits(crop_dc, crop, 0, ch as u32, bgra.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) == ch;
        DeleteObject(crop);
        DeleteDC(crop_dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        if !got {
            return None;
        }
        // Lay the crop into the full grown rectangle, repeating edge pixels where it was cut.
        let ow = (bar[2] - bar[0] + 2 * PAD) as u32;
        let oh = (bar[3] - bar[1] + 2 * PAD) as u32;
        let mut rgb = Vec::with_capacity((ow * oh * 3) as usize);
        for oy in 0..oh as i32 {
            let sy = (bar[1] - PAD + oy).clamp(cy0, cy1 - 1) - cy0;
            for ox in 0..ow as i32 {
                let sx = (bar[0] - PAD + ox).clamp(cx0, cx1 - 1) - cx0;
                let i = ((sy * cw + sx) * 4) as usize;
                rgb.extend_from_slice(&[bgra[i + 2], bgra[i + 1], bgra[i]]);
            }
        }
        Some((ow, oh, rgb))
    }
}

/// Take a picture behind the bar and save it as a JPEG (unless an identical one exists).
fn take(app: &AppHandle, screen_copy: bool) -> Option<GlassBackdrop> {
    let (_, bar) = tray()?;
    let (w, h, rgb) = capture_behind(bar, screen_copy)?;
    // A tiny fingerprint of the picture names the file, so a new picture gets a new name
    // (the webview won't show a stale cached one) and an unchanged one isn't rewritten.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in rgb.iter().step_by(7) {
        hash = (hash ^ *b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let dir = app.path().app_data_dir().ok()?.join("glass");
    let dest = dir.join(format!("behind-{hash:016x}-{w}x{h}.jpg"));
    if !dest.is_file() {
        std::fs::create_dir_all(&dir).ok()?;
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80)
            .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
            .ok()?;
        std::fs::write(&dest, bytes).ok()?;
        // Keep the newest two pictures (the webview may still be loading the previous one).
        if let Ok(old) = std::fs::read_dir(&dir) {
            let mut files: Vec<_> = old
                .flatten()
                .filter(|e| e.path() != dest)
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                .collect();
            files.sort();
            files.pop();
            for (_, p) in files {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    Some(GlassBackdrop {
        path: dest.to_string_lossy().into_owned(),
        pad: PAD,
        bar,
    })
}

/// While auto-hide keeps the dock hidden, copy the screen at the bottom every ~0.6 s and tell
/// the bar when it changed, so the dock already matches when it slides in.
fn watch(app: AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(600));
        if !(AUTOHIDE.load(Ordering::Relaxed) && BEHIND_VISIBLE.load(Ordering::Relaxed)) {
            continue;
        }
        let Some(b) = take(&app, true) else { continue };
        // The dock may have appeared while we copied: then the copy shows the dock; drop it.
        if !BEHIND_VISIBLE.load(Ordering::Relaxed) {
            continue;
        }
        let mut last = LAST_SCREEN.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref().map(|l| &l.path) != Some(&b.path) {
            *last = Some(b.clone());
            drop(last);
            let _ = app.emit("glass-backdrop", b);
        }
    });
}

/// None when Windows won't draw the desktop; the bar then uses a plain dark glass tint.
pub fn backdrop(app: &AppHandle) -> Option<GlassBackdrop> {
    watch(app.clone());
    if AUTOHIDE.load(Ordering::Relaxed) {
        if let Some(b) = LAST_SCREEN.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Some(b);
        }
    }
    take(app, false)
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarPin {
    /// The shortcut file; launching it opens the app with the shortcut's arguments.
    pub lnk: String,
    /// The program the shortcut points at (matches open windows to the pin). Empty if unknown.
    pub target: String,
    pub name: String,
    pub icon_path: Option<String>,
    /// A Store app's id (its pin has no shortcut; `lnk` is then `shell:AppsFolder\<id>`).
    pub aumid: String,
}

/// The program a shortcut points at, via the Windows shell.
fn shortcut_target(lnk: &Path) -> Option<String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(lnk.as_os_str()), STGM_READ)
            .ok()?;
        let mut buf = [0u16; 1024];
        let mut fd = WIN32_FIND_DATAW::default();
        link.GetPath(&mut buf, &mut fd, 0).ok()?;
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]);
        (!s.is_empty()).then_some(s)
    }
}

/// The apps pinned to the Windows taskbar, in the taskbar's order (Store-app pins included).
pub fn taskbar_pins(app: &AppHandle) -> Vec<TaskbarPin> {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    let dir = Path::new(&appdata).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut lnks: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .collect();
    // Windows keeps the order in the Taskband "Favorites" record, which holds each shortcut's
    // file name; sort by where each name appears in it (unknown ones go last, by name).
    let order = favorites_blob();
    // The bar asks every few seconds (to follow pins and unpins): reuse the last answer while
    // the shortcuts and their order are unchanged.
    let mut sig: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for b in bytes {
            sig = (sig ^ *b as u64).wrapping_mul(0x100_0000_01b3);
        }
    };
    mix(&order);
    let mut sorted = lnks.clone();
    sorted.sort();
    for p in &sorted {
        mix(p.to_string_lossy().as_bytes());
        let modified = std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis());
        mix(&modified.to_le_bytes());
    }
    if let Some((s, pins)) = PINS_CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if *s == sig {
            return pins.clone();
        }
    }
    let Ok(data_dir) = app.path().app_data_dir() else {
        return Vec::new();
    };
    let lnk_pin = |lnk: &Path, icon_path: Option<String>| TaskbarPin {
        lnk: lnk.to_string_lossy().into_owned(),
        target: shortcut_target(lnk).unwrap_or_default(),
        name: lnk.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        icon_path,
        aumid: String::new(),
    };
    // The taskbar's own list, in its order: shortcut pins and Store-app pins (no shortcut).
    let mut pins: Vec<TaskbarPin> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for f in crate::glass_apps::favorites(&order, &data_dir) {
        if let Some(l) = f.lnk {
            seen.insert(l.to_lowercase());
            pins.push(lnk_pin(Path::new(&l), f.icon));
        } else if let Some(a) = f.aumid {
            pins.push(TaskbarPin {
                lnk: format!("shell:AppsFolder\\{a}"),
                target: String::new(),
                name: f.name,
                icon_path: f.icon,
                aumid: a,
            });
        }
    }
    // Shortcuts the list doesn't name yet (just pinned): after the rest, by name.
    lnks.sort();
    for l in lnks {
        if seen.insert(l.to_string_lossy().to_lowercase()) {
            let icon = crate::glass_apps::icon_for(&data_dir, crate::glass_apps::IconSrc::Shell(l.to_string_lossy().into_owned()));
            pins.push(lnk_pin(&l, icon));
        }
    }
    *PINS_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((sig, pins.clone()));
    pins
}
static PINS_CACHE: Mutex<Option<(u64, Vec<TaskbarPin>)>> = Mutex::new(None);

fn favorites_blob() -> Vec<u8> {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
    unsafe {
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband");
        let mut size = 0u32;
        if RegGetValueW(HKEY_CURRENT_USER, key, w!("Favorites"), RRF_RT_REG_BINARY, None, None, Some(&mut size)).is_err()
            || size == 0
        {
            return Vec::new();
        }
        let mut buf = vec![0u8; size as usize];
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .is_err()
        {
            return Vec::new();
        }
        buf.truncate(size as usize);
        buf
    }
}

/// The ^ button: Win+B moves keyboard focus to the taskbar's "Show hidden icons" button (and
/// raises an auto-hidden taskbar, behind the dock's cover); then we press that button through
/// UI Automation, which opens Windows' own hidden-icons panel. Nothing is pressed unless the
/// focus really is that button. `button`: our ^ (pixels inside the bar window); the panel is
/// moved to open right above it instead of at the screen's corner.
pub fn open_tray_overflow(button: Option<[i32; 4]>) {
    std::thread::spawn(move || unsafe {
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
        };
        use windows::Win32::UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, UIA_InvokePatternId,
        };
        // Clicking our ^ while the panel is open closes it (it loses focus first): that click
        // means "close", so don't open it again.
        if now_ms().saturating_sub(OVERFLOW_HIDDEN_AT.load(Ordering::Relaxed)) < 400 {
            crate::appbar::log("TRAY ^ click right after the panel closed: leave it closed");
            return;
        }
        // Fast repeated clicks: one at a time.
        if OVERFLOW_BUSY.swap(true, Ordering::SeqCst) {
            crate::appbar::log("TRAY ^ click ignored (still opening)");
            return;
        }
        crate::appbar::log("TRAY ^ click");
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                OVERFLOW_BUSY.store(false, Ordering::SeqCst);
            }
        }
        let _done = Done;
        if let Some(b) = button {
            *OVERFLOW_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = Some(b);
        }
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        crate::appbar::cover_taskbar_soon();
        TRAY_PRESSED_AT.store(now_ms(), Ordering::Relaxed);
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return;
        };
        // Bring Windows' (see-through) taskbar to the front: that raises it, and its buttons
        // load. Then press its ^ directly, without keyboard focus (no tooltip).
        if press_tray_chevron(&uia) {
            crate::appbar::log("TRAY ^ pressed directly");
            return;
        }
        // Backup: Win+B focuses Windows' ^, then press the focused button.
        crate::appbar::log("TRAY ^ direct press failed, trying Win+B");
        crate::commands::system::press("tray");
        // The taskbar may need a moment to raise and move focus.
        // (The overflow watcher puts the panel above our ^ as soon as it shows.)
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let Ok(el) = uia.GetFocusedElement() else { continue };
            let id = el.CurrentAutomationId().map(|s| s.to_string()).unwrap_or_default();
            if id == "SystemTrayIcon" {
                let name = el.CurrentName().map(|s| s.to_string()).unwrap_or_default();
                let done = el
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .map(|p| p.Invoke().is_ok())
                    .unwrap_or(false);
                crate::appbar::log(&format!("TRAY ^ focused '{name}', invoked={done}"));
                break;
            }
            crate::appbar::log(&format!("TRAY ^ focus is on '{id}'"));
        }
    });
}

/// Raise Windows' taskbar and press its "Show hidden icons" button (the leftmost tray
/// button). Returns whether it was pressed. Windows only loads the taskbar's buttons while
/// it's up, so wait up to a second for them.
unsafe fn press_tray_chevron(uia: &windows::Win32::UI::Accessibility::IUIAutomation) -> bool {
    use windows::core::BSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        IUIAutomationInvokePattern, TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_InvokePatternId,
    };
    let tray = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
        windows_sys::core::w!("Shell_TrayWnd"),
        std::ptr::null(),
    );
    if tray.is_null() || windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(tray) == 0 {
        return false;
    }
    let Ok(root) = uia.ElementFromHandle(HWND(tray as _)) else {
        return false;
    };
    let Ok(cond) = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from("SystemTrayIcon")))
    else {
        return false;
    };
    for _ in 0..33 {
        if let Ok(all) = root.FindAll(TreeScope_Descendants, &cond) {
            let n = all.Length().unwrap_or(0);
            let mut best = None;
            for i in 0..n {
                let Ok(el) = all.GetElement(i) else { continue };
                let Ok(r) = el.CurrentBoundingRectangle() else { continue };
                if r.right > r.left && best.as_ref().map_or(true, |(x, _)| r.left < *x) {
                    best = Some((r.left, el));
                }
            }
            if let Some((_, el)) = best {
                return el
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .map(|p| p.Invoke().is_ok())
                    .unwrap_or(false);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    false
}

/// Glass bar is the current mode (set by the bar).
pub static GLASS_ON: AtomicBool = AtomicBool::new(false);
/// Our ^ button (bar-relative pixels), from its last click.
static OVERFLOW_BUTTON: Mutex<Option<[i32; 4]>> = Mutex::new(None);
/// When Windows' hidden-icons panel last closed (ms since the Unix epoch).
static OVERFLOW_HIDDEN_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static OVERFLOW_BUSY: AtomicBool = AtomicBool::new(false);
/// Windows' hidden-icons panel, once seen.
static OVERFLOW_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static OVERFLOW_WATCH: std::sync::Once = std::sync::Once::new();

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Watch Windows' hidden-icons panel: whenever it opens or moves (our ^, Win+B, a second
/// click), put it right above our ^ while the Glass bar is on. Started once.
pub fn watch_overflow() {
    OVERFLOW_WATCH.call_once(|| {
        std::thread::spawn(|| unsafe {
            use windows::Win32::UI::Accessibility::SetWinEventHook;
            use windows::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, GetMessageW, TranslateMessage, EVENT_OBJECT_HIDE,
                EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, MSG, WINEVENT_OUTOFCONTEXT,
            };
            let flags = WINEVENT_OUTOFCONTEXT;
            let _show = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, None, Some(overflow_event), 0, 0, flags);
            let _moved = SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(overflow_event),
                0,
                0,
                flags,
            );
            crate::appbar::log(&format!(
                "TRAY watcher started (hooks ok: {} {})",
                !_show.is_invalid(),
                !_moved.is_invalid()
            ));
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    });
}

unsafe extern "system" fn overflow_event(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    hwnd: windows::Win32::Foundation::HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    use windows::Win32::UI::WindowsAndMessaging::{EVENT_OBJECT_HIDE, EVENT_OBJECT_SHOW, OBJID_WINDOW};
    if id_object != OBJID_WINDOW.0 || hwnd.0.is_null() {
        return;
    }
    let h = hwnd.0 as isize;
    let glass = GLASS_ON.load(Ordering::Relaxed);
    // Windows we already know: follow them as they show, move and hide.
    if h == OVERFLOW_HWND.load(Ordering::Relaxed) {
        if event == EVENT_OBJECT_HIDE {
            OVERFLOW_HIDDEN_AT.store(now_ms(), Ordering::Relaxed);
        } else if glass {
            place_overflow(h as _);
        }
        return;
    }
    if h == QUICK_HWND.load(Ordering::Relaxed) {
        if event == EVENT_OBJECT_SHOW || event == windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_LOCATIONCHANGE {
            place_quick(h as _);
        }
        return;
    }
    if h == JUMP_HWND.load(Ordering::Relaxed) {
        if event == EVENT_OBJECT_HIDE {
            JUMP_HWND.store(0, Ordering::Relaxed);
        } else if glass && since(&JUMP_AT) < 4000 && !is_small(h as _) {
            place_jump(h as _);
        }
        return;
    }
    // Location changes fire for every window: only look up the class on show.
    if event != EVENT_OBJECT_SHOW {
        return;
    }
    let mut class = [0u16; 64];
    let n = windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(h as _, class.as_mut_ptr(), 64);
    let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
    match class.as_str() {
        "TopLevelWindowForOverflowXamlIsland" => {
            crate::appbar::log("TRAY shown: hidden icons panel");
            OVERFLOW_HWND.store(h, Ordering::Relaxed);
            if glass {
                place_overflow(h as _);
            }
        }
        "ControlCenterWindow" => {
            QUICK_HWND.store(h, Ordering::Relaxed);
            place_quick(h as _);
        }
        "Xaml_WindowedPopupClass" => {
            // A right-click on one of our apps opened Windows' menu for it: move it above
            // our icon. Small popups are tooltips.
            // (It may still be tooltip-sized when it shows; it is moved once it has grown.)
            if glass && since(&JUMP_AT) < 2500 {
                crate::appbar::log("JUMP menu shown");
                JUMP_HWND.store(h, Ordering::Relaxed);
                if !is_small(h as _) {
                    place_jump(h as _);
                }
            } else {
                hide_tray_tooltip(h as _);
            }
        }
        _ => {}
    }
}

/// Milliseconds since the time stored in `at`.
fn since(at: &std::sync::atomic::AtomicU64) -> u64 {
    now_ms().saturating_sub(at.load(Ordering::Relaxed))
}

/// A tooltip-sized popup (never a menu or panel).
unsafe fn is_small(h: windows_sys::Win32::Foundation::HWND) -> bool {
    let mut r: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
    windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(h, &mut r) != 0
        && r.bottom - r.top < 80
        && r.right - r.left < 400
}

/// Our sound and network button (bar-relative pixels): Quick Settings opens above it.
static QUICK_BUTTON: Mutex<Option<[i32; 4]>> = Mutex::new(None);
/// When our sound/network button was last clicked.
static QUICK_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Windows' Quick Settings / notification centre window, once seen.
static QUICK_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Right-click on an app: Windows' menu for it opens above this button (bar-relative pixels).
static JUMP_BUTTON: Mutex<Option<[i32; 4]>> = Mutex::new(None);
static JUMP_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static JUMP_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Counts right-clicks: each menu's helper loops stop as soon as a newer one starts, so two
/// quick right-clicks never fight over where the menu goes.
static JUMP_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// One menu opens or closes at a time.
static JUMP_LOCK: Mutex<()> = Mutex::new(());
/// A menu we opened may still be open.
static JUMP_OPEN: AtomicBool = AtomicBool::new(false);
/// The app that had the keyboard before the menu (it gets it back after).
static JUMP_PREV: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// A jump list's window: Windows 11's small CoreWindow (older builds: a XAML popup).
unsafe fn is_menu_window(h: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if h.is_null() {
        return false;
    }
    let mut class = [0u16; 64];
    let n = GetClassNameW(h, class.as_mut_ptr(), 64);
    let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
    let mut wr: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
    GetWindowRect(h, &mut wr);
    (class == "Xaml_WindowedPopupClass" || class == "Windows.UI.Core.CoreWindow")
        && wr.right - wr.left < 900
        && wr.bottom - wr.top < 1300
}

/// Close the menu we opened, if it's still up (Escape, as a user would). True if it was.
/// Call with JUMP_LOCK held.
unsafe fn close_open_menu() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    if !JUMP_OPEN.swap(false, Ordering::Relaxed) {
        return false;
    }
    let fg = GetForegroundWindow();
    if !is_menu_window(fg) {
        return false; // Already closed (it closes when anything else gets the keyboard).
    }
    crate::commands::system::press("escape");
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(15));
        if GetForegroundWindow() != fg {
            break;
        }
    }
    JUMP_HWND.store(0, Ordering::Relaxed);
    crate::appbar::log("JUMP closed the open menu");
    true
}

/// A left-click on our dock: close the app menu if one is open, and hand the keyboard back
/// (our dock never takes it, so Windows would leave the menu up).
pub fn close_jump() {
    let _guard = JUMP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        // The hidden icons panel (^) closes the same way: it keeps the keyboard while open.
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindowVisible};
        let ov = OVERFLOW_HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
        if !ov.is_null() && IsWindowVisible(ov) != 0 && GetForegroundWindow() == ov {
            crate::commands::system::press("escape");
            crate::appbar::log("TRAY hidden icons closed by a click on the bar");
        }
    }
    if !JUMP_OPEN.load(Ordering::Relaxed) {
        return;
    }
    JUMP_GEN.fetch_add(1, Ordering::Relaxed);
    unsafe {
        if close_open_menu() {
            let tray = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
                windows_sys::core::w!("Shell_TrayWnd"),
                std::ptr::null(),
            );
            give_back_focus(tray as isize, JUMP_PREV.load(Ordering::Relaxed));
        }
    }
}

/// The dock window's rectangle, and the monitor it's on (screen pixels).
unsafe fn bar_and_monitor() -> Option<(windows_sys::Win32::Foundation::RECT, windows_sys::Win32::Foundation::RECT)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let bar = crate::appbar::bar_hwnd() as windows_sys::Win32::Foundation::HWND;
    let mut br = std::mem::zeroed();
    if bar.is_null() || GetWindowRect(bar, &mut br) == 0 {
        return None;
    }
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return None;
    }
    Some((br, mi.rcMonitor))
}

/// Quick Settings and the notification centre share one tall window at the screen's right
/// edge. Opened from our sound button: centre it above that button. Opened any other way
/// (the clock, Win+A): put it back at the right edge, where Windows keeps it.
unsafe fn place_quick(h: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let mut r: RECT = std::mem::zeroed();
    if IsWindowVisible(h) == 0 || GetWindowRect(h, &mut r) == 0 {
        return;
    }
    let w = r.right - r.left;
    let Some((br, mon)) = bar_and_monitor() else { return };
    // The window must be on the dock's monitor (other screens have their own).
    if r.left < mon.left - w || r.left > mon.right {
        return;
    }
    let button = *QUICK_BUTTON.lock().unwrap_or_else(|e| e.into_inner());
    let x = match button {
        Some(b) if GLASS_ON.load(Ordering::Relaxed) && since(&QUICK_AT) < 1500 => {
            let centre = br.left + (b[0] + b[2]) / 2;
            (centre - w / 2).clamp(mon.left, mon.right - w)
        }
        // Not ours: Windows' own spot (only fix it if we moved it before).
        _ => mon.right - w,
    };
    if r.left != x {
        SetWindowPos(h, std::ptr::null_mut(), x, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Put Windows' menu for an app (`h`) right above our icon for that app, inside the dock.
unsafe fn place_jump(h: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Some(b) = *JUMP_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    let mut r: RECT = std::mem::zeroed();
    if IsWindowVisible(h) == 0 || GetWindowRect(h, &mut r) == 0 {
        return;
    }
    let Some((br, mon)) = bar_and_monitor() else { return };
    let (w, ht) = (r.right - r.left, r.bottom - r.top);
    let centre = br.left + (b[0] + b[2]) / 2;
    let x = (centre - w / 2).clamp(mon.left, mon.right - w);
    let y = br.top + b[1] - ht - 4;
    if r.left != x || r.top != y {
        SetWindowPos(h, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Our sound/network button: open Windows' Quick Settings right above it (`button`: pixels
/// inside the bar window).
pub fn open_quick(button: Option<[i32; 4]>) {
    *QUICK_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = button;
    QUICK_AT.store(now_ms(), Ordering::Relaxed);
    std::thread::spawn(|| unsafe {
        crate::appbar::cover_taskbar_soon();
        crate::commands::system::press("quick");
        // Windows doesn't always announce the window: also look for it where it opens, and
        // keep putting it in place while it slides in.
        for _ in 0..24 {
            std::thread::sleep(std::time::Duration::from_millis(40));
            let mut h = QUICK_HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
            if h.is_null() {
                h = find_quick();
                if h.is_null() {
                    continue;
                }
                QUICK_HWND.store(h as isize, Ordering::Relaxed);
            }
            place_quick(h);
        }
    });
}

/// Windows' Quick Settings window, found on screen above the taskbar's right end.
unsafe fn find_quick() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Some((br, mon)) = bar_and_monitor() else { return std::ptr::null_mut() };
    let at = WindowFromPoint(POINT { x: mon.right - 60, y: br.top - 120 });
    let h = GetAncestor(at, GA_ROOT);
    let mut class = [0u16; 64];
    let n = GetClassNameW(h, class.as_mut_ptr(), 64);
    if String::from_utf16_lossy(&class[..n.max(0) as usize]) == "ControlCenterWindow" {
        h
    } else {
        std::ptr::null_mut()
    }
}

/// Glass bar turned off: put Quick Settings back at the screen's right edge.
pub fn reset_quick() {
    let h = QUICK_HWND.load(Ordering::Relaxed);
    if h != 0 {
        QUICK_AT.store(0, Ordering::Relaxed);
        unsafe { place_quick(h as _) };
    }
}

/// Right-click on one of our apps: open Windows' own taskbar menu for that app (recent files,
/// tasks, pin/unpin, close...), moved above our icon. `names`: the app's name and its windows'
/// titles; `paths`: its program and shortcut paths; `button`: our icon (bar-relative pixels).
/// Returns false when Windows' taskbar has no button for the app (we show our own menu then).
pub fn open_jump_list(names: Vec<String>, paths: Vec<String>, button: [i32; 4]) -> bool {
    use windows::core::{Interface, BSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement3, TreeScope_Descendants, UIA_ClassNamePropertyId,
    };
    let names: Vec<String> = names.iter().map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()).collect();
    let paths: Vec<String> = paths.iter().map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect();
    crate::appbar::log(&format!("JUMP right-click {names:?}"));
    let guard = JUMP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let gen = JUMP_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let current = move || JUMP_GEN.load(Ordering::Relaxed) == gen;
    unsafe {
        // A menu still open from the last right-click: close it first. The app that had the
        // keyboard is then the one from before that menu.
        let was_open = close_open_menu();
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
            return false;
        };
        let tray = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
            windows_sys::core::w!("Shell_TrayWnd"),
            std::ptr::null(),
        );
        if tray.is_null() {
            return false;
        }
        crate::appbar::cover_taskbar_soon();
        // The app that had the keyboard: it gets it back when the menu closes.
        let fg = windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        let prev = if was_open || fg == tray || is_menu_window(fg) {
            JUMP_PREV.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND
        } else {
            fg
        };
        JUMP_PREV.store(prev as isize, Ordering::Relaxed);
        // Raise Windows' (see-through) taskbar so its buttons load.
        windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(tray);
        let Ok(root) = uia.ElementFromHandle(HWND(tray as _)) else {
            give_back_focus(tray as isize, prev as isize);
            return false;
        };
        let Ok(cond) = uia.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from(BSTR::from("Taskbar.TaskListButtonAutomationPeer")),
        ) else {
            return false;
        };
        for _ in 0..33 {
            let Ok(all) = root.FindAll(TreeScope_Descendants, &cond) else {
                crate::appbar::log("JUMP FindAll failed");
                break;
            };
            let n = all.Length().unwrap_or(0);
            if n == 0 {
                std::thread::sleep(std::time::Duration::from_millis(30));
                continue;
            }
            // Best match: the same program path, else the same name.
            let mut by_name = None;
            let mut by_path = None;
            for i in 0..n {
                let Ok(el) = all.GetElement(i) else { continue };
                let id = el.CurrentAutomationId().map(|s| s.to_string()).unwrap_or_default().to_lowercase();
                let id = id.strip_prefix("appid: ").unwrap_or(&id).to_string();
                if !id.is_empty() && paths.iter().any(|p| *p == id) {
                    by_path = Some(el);
                    break;
                }
                let name = button_name(&el.CurrentName().map(|s| s.to_string()).unwrap_or_default());
                if by_name.is_none() && names.iter().any(|x| *x == name) {
                    by_name = Some(el);
                }
            }
            let Some(el) = by_path.or(by_name) else {
                crate::appbar::log(&format!("JUMP no taskbar button for {names:?}"));
                give_back_focus(tray as isize, prev as isize);
                return false;
            };
            *JUMP_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) = Some(button);
            JUMP_HWND.store(0, Ordering::Relaxed);
            JUMP_AT.store(now_ms(), Ordering::Relaxed);
            let shown = el.cast::<IUIAutomationElement3>().and_then(|e3| e3.ShowContextMenu()).is_ok();
            crate::appbar::log(&format!("JUMP menu for {names:?} (show menu ok: {shown})"));
            if !shown {
                // Backup: focus the button and press Shift+F10.
                let _ = el.SetFocus();
                std::thread::sleep(std::time::Duration::from_millis(60));
                crate::commands::system::press("menu");
            }
            JUMP_OPEN.store(true, Ordering::Relaxed);
            // A newer right-click (or a left-click) may now take over.
            drop(guard);
            // Windows doesn't always announce the menu: also look for it (the keyboard goes to
            // it), and keep it above our icon while it grows. Stop once a newer click starts.
            let r = el.CurrentBoundingRectangle().unwrap_or_default();
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(30));
                if !current() {
                    return true;
                }
                use windows_sys::Win32::UI::WindowsAndMessaging::*;
                let mut h = JUMP_HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
                if h.is_null() || IsWindowVisible(h) == 0 {
                    let fg = GetForegroundWindow();
                    let at = WindowFromPoint(windows_sys::Win32::Foundation::POINT { x: (r.left + r.right) / 2, y: r.top - 40 });
                    let root = GetAncestor(at, GA_ROOT);
                    h = if is_menu_window(fg) {
                        fg
                    } else if is_menu_window(root) {
                        root
                    } else {
                        continue;
                    };
                    JUMP_HWND.store(h as isize, Ordering::Relaxed);
                }
                if !is_small(h) {
                    place_jump(h);
                }
            }
            // Once the menu closes, Windows leaves the keyboard on its own taskbar (which then
            // shows its own preview of that app, away from our dock). Give it back.
            let (tray, prev) = (tray as isize, prev as isize);
            std::thread::spawn(move || {
                use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
                let menu = GetForegroundWindow() as isize;
                for _ in 0..1200 {
                    if !current() {
                        return; // A newer click handles the menu and the keyboard now.
                    }
                    let fg = GetForegroundWindow() as isize;
                    if fg == tray {
                        JUMP_OPEN.store(false, Ordering::Relaxed);
                        give_back_focus(tray, prev);
                        return;
                    }
                    if fg != menu {
                        JUMP_OPEN.store(false, Ordering::Relaxed);
                        return; // A menu item opened something, or the user moved on.
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            });
            return true;
        }
        crate::appbar::log("JUMP no taskbar buttons loaded");
        give_back_focus(tray as isize, prev as isize);
        false
    }
}

/// If Windows' taskbar still has the keyboard, hand it back to `prev` (the app that had it).
fn give_back_focus(tray: isize, prev: isize) {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        if GetForegroundWindow() as isize != tray {
            return;
        }
        let mut prev_h = prev as windows_sys::Win32::Foundation::HWND;
        // Clicking our dock gives it the keyboard: hand it to the app the user was in instead.
        let bar = crate::appbar::bar_hwnd() as isize;
        if prev_h.is_null() || prev == bar || prev == tray || IsWindow(prev_h) == 0 || IsWindowVisible(prev_h) == 0 {
            prev_h = top_app_window(tray);
        }
        if prev_h.is_null() {
            return;
        }
        // Windows only lets the app that has the keyboard pass it on: borrow its input queue.
        let fg_thread = GetWindowThreadProcessId(tray as _, std::ptr::null_mut());
        let me = GetCurrentThreadId();
        let attached = fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
        let ok = SetForegroundWindow(prev_h) != 0;
        if attached {
            AttachThreadInput(me, fg_thread, 0);
        }
        crate::appbar::log(&format!("JUMP focus back to the app (ok: {ok})"));
    }
}

/// The front-most normal app window (not ours, not the taskbar or desktop), in z-order.
unsafe fn top_app_window(tray: isize) -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let me = std::process::id();
    let mut h = GetTopWindow(std::ptr::null_mut());
    while !h.is_null() {
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
        let mut r: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        if h as isize != tray
            && pid != me
            && IsWindowVisible(h) != 0
            && IsIconic(h) == 0
            && cloaked == 0
            && ex & WS_EX_TOOLWINDOW == 0
            && ex & WS_EX_NOACTIVATE == 0
            && GetWindow(h, GW_OWNER).is_null()
            && GetWindowTextLengthW(h) > 0
            && r.right - r.left > 100
            && r.bottom - r.top > 100
        {
            return h;
        }
        h = GetWindow(h, GW_HWNDNEXT);
    }
    std::ptr::null_mut()
}

/// A taskbar button's name without Windows' extras ("Chrome - 2 running windows pinned").
fn button_name(raw: &str) -> String {
    let mut s = raw.trim().to_lowercase();
    if let Some(t) = s.strip_suffix(" pinned") {
        s = t.to_string();
    }
    if let Some(i) = s.rfind(" - ") {
        if s[i + 3..].contains("running window") {
            s.truncate(i);
        }
    }
    s.trim().to_string()
}

/// Pressing Windows' own (see-through) ^ makes it show its "Show hidden icons" tooltip in the
/// screen corner, away from our dock. Right after our ^ click, move that small tooltip away.
unsafe fn hide_tray_tooltip(h: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if !GLASS_ON.load(Ordering::Relaxed) || since(&TRAY_PRESSED_AT) > 1500 {
        return;
    }
    // Only a small popup (a tooltip from the keyboard focus), never a menu or panel.
    // (Moving it doesn't stick: Windows positions its tooltips after showing them.)
    if is_small(h) {
        ShowWindow(h, SW_HIDE);
    }
}

/// When we last pressed Windows' ^ for our own (ms since the Unix epoch).
static TRAY_PRESSED_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Put Windows' hidden-icons panel `h` right above our ^ (centred on it, inside the dock).
unsafe fn place_overflow(h: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Some(button) = *OVERFLOW_BUTTON.lock().unwrap_or_else(|e| e.into_inner()) else {
        return;
    };
    let bar = crate::appbar::bar_hwnd() as windows_sys::Win32::Foundation::HWND;
    let (mut br, mut r): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
    if bar.is_null() || GetWindowRect(bar, &mut br) == 0 || IsWindowVisible(h) == 0 || GetWindowRect(h, &mut r) == 0 {
        return;
    }
    let (w, ht) = (r.right - r.left, r.bottom - r.top);
    let centre = br.left + (button[0] + button[2]) / 2;
    let x = (centre - w / 2).clamp(br.left, (br.right - w).max(br.left));
    let y = br.top - ht;
    if r.left != x || r.top != y {
        SetWindowPos(h, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Glass popups: a blurred picture of what's behind `rect` (screen pixels), exactly the popup's
/// size, so the popup can use it as its background. The popup must be hidden while we copy.
pub fn popup_backdrop(app: &AppHandle, rect: [i32; 4]) -> Option<String> {
    let (w, h, rgb) = capture_behind(rect, true)?;
    let img = image::RgbImage::from_raw(w, h, rgb)?;
    let blurred = image::imageops::fast_blur(&img, 22.0);
    let cut = image::imageops::crop_imm(
        &blurred,
        PAD as u32,
        PAD as u32,
        (rect[2] - rect[0]).max(1) as u32,
        (rect[3] - rect[1]).max(1) as u32,
    )
    .to_image();
    let dir = app.path().app_data_dir().ok()?.join("glass-popup");
    std::fs::create_dir_all(&dir).ok()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dest = dir.join(format!("popup-{stamp}.jpg"));
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 82)
        .encode(cut.as_raw(), cut.width(), cut.height(), image::ExtendedColorType::Rgb8)
        .ok()?;
    std::fs::write(&dest, bytes).ok()?;
    // Keep only the newest few (the popup may still show the previous one while it fades).
    if let Ok(old) = std::fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = old.flatten().map(|e| e.path()).filter(|p| *p != dest).collect();
        files.sort();
        let n = files.len().saturating_sub(2);
        for p in files.into_iter().take(n) {
            let _ = std::fs::remove_file(p);
        }
    }
    Some(dest.to_string_lossy().into_owned())
}
