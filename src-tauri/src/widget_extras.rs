//! Optional widget features. DWM window previews are live compositor thumbnails (no files,
//! screen recording, focus switching, or periodic screenshot capture).
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD,
            NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        },
        WindowsAndMessaging::*,
    },
};
const PREVIEW_TIMER: usize = 0x534e5056;
const NOTIFY_TIMER: usize = 0x534e4e46;
const NOTIFY_ID: u32 = 0x534e4e46;
/// Message the notification icon sends to its host window (balloon clicks arrive here).
const NOTIFY_CALLBACK: u32 = WM_APP + 0x51;
const NIN_BALLOONUSERCLICK: u32 = 0x0405;
const NOTICE_SUBCLASS: usize = 0x534e4e43;
static NOTICE_APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
thread_local! {
    /// What clicking the current notification does (None = nothing).
    static ON_CLICK: std::cell::Cell<Option<fn(&AppHandle)>> = const { std::cell::Cell::new(None) };
}
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(
        h: HWND,
        cb: Option<unsafe extern "system" fn(HWND, u32, usize, isize, usize, usize) -> isize>,
        id: usize,
        data: usize,
    ) -> i32;
    fn RemoveWindowSubclass(
        h: HWND,
        cb: Option<unsafe extern "system" fn(HWND, u32, usize, isize, usize, usize) -> isize>,
        id: usize,
    ) -> i32;
    fn DefSubclassProc(h: HWND, m: u32, w: usize, l: isize) -> isize;
}
unsafe extern "system" fn notice_proc(
    h: HWND,
    m: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    if m == NOTIFY_CALLBACK && (l as u32 & 0xffff) == NIN_BALLOONUSERCLICK {
        if let (Some(f), Some(app)) = (ON_CLICK.with(|c| c.take()), NOTICE_APP.get()) {
            f(app);
        }
    }
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(notice_proc), NOTICE_SUBCLASS);
    }
    DefSubclassProc(h, m, w, l)
}
#[repr(C)]
struct ThumbProps {
    flags: u32,
    dest: RECT,
    source: RECT,
    opacity: u8,
    visible: i32,
    client_only: i32,
}
#[repr(C)]
struct ThumbSize {
    cx: i32,
    cy: i32,
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmRegisterThumbnail(
        dest: HWND,
        source: HWND,
        thumbnail: *mut *mut core::ffi::c_void,
    ) -> i32;
    fn DwmUnregisterThumbnail(thumbnail: *mut core::ffi::c_void) -> i32;
    fn DwmQueryThumbnailSourceSize(thumbnail: *mut core::ffi::c_void, size: *mut ThumbSize) -> i32;
    fn DwmUpdateThumbnailProperties(
        thumbnail: *mut core::ffi::c_void,
        props: *const ThumbProps,
    ) -> i32;
}
struct Preview {
    owner: HWND,
    source: HWND,
    pid: u32,
    window: HWND,
    thumb: *mut core::ffi::c_void,
    owner_rect: [i32; 4],
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRequest {
    pub hwnd: String,
    pub pid: u32,
    pub rect: [f64; 4],
}
thread_local! {
    static PREVIEW:RefCell<Option<Preview>>=const{RefCell::new(None)};
    static LAST_REQUEST:RefCell<u64>=const{RefCell::new(0)};
    static NOTIFY:RefCell<Notices>=RefCell::new(Notices{owner:null_mut(),last:HashMap::new()});
}
unsafe fn bounds(h: HWND) -> Option<[i32; 4]> {
    let mut q: RECT = std::mem::zeroed();
    if GetWindowRect(h, &mut q) == 0 {
        None
    } else {
        Some([q.left, q.top, q.right, q.bottom])
    }
}
unsafe fn dispose(p: Preview) {
    KillTimer(p.owner, PREVIEW_TIMER);
    if !p.thumb.is_null() {
        DwmUnregisterThumbnail(p.thumb);
    }
    if !p.window.is_null() {
        DestroyWindow(p.window);
    }
}
pub fn hide_for_owner(owner: HWND) {
    PREVIEW.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            if s.as_ref().map(|p| p.owner == owner).unwrap_or(false) {
                if let Some(p) = s.take() {
                    unsafe {
                        dispose(p);
                    }
                }
            }
        }
    });
}
unsafe extern "system" fn preview_timer(_: HWND, _: u32, _: usize, _: u32) {
    PREVIEW.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            let invalid = s
                .as_ref()
                .map(|p| {
                    let mut pid = 0;
                    GetWindowThreadProcessId(p.source, &mut pid);
                    pid != p.pid
                        || IsWindowVisible(p.owner) == 0
                        || IsWindowVisible(p.source) == 0
                        || IsIconic(p.source) != 0
                        || bounds(p.owner) != Some(p.owner_rect)
                })
                .unwrap_or(false);
            if invalid {
                if let Some(p) = s.take() {
                    dispose(p);
                }
            }
        }
    });
}
pub fn preview(
    window: &WebviewWindow,
    request: Option<PreviewRequest>,
    sequence: u64,
) -> Result<(), String> {
    if !(window.label() == "popup" || window.label().starts_with("companion-")) {
        return Err("Preview is available only in widget panels".into());
    }
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as HWND;
    let fresh = LAST_REQUEST.with(|s| {
        let mut s = s.borrow_mut();
        if sequence < *s {
            false
        } else {
            *s = sequence;
            true
        }
    });
    if !fresh {
        return Ok(());
    }
    if request.is_none() {
        hide_for_owner(owner);
        return Ok(());
    }
    let request = request.unwrap();
    PREVIEW.with(|s| {
        if let Some(old) = s.borrow_mut().take() {
            unsafe {
                dispose(old);
            }
        }
    });
    let source = request
        .hwnd
        .parse::<usize>()
        .map_err(|_| "Invalid source window")? as HWND;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let [x, y, w, h] = request.rect;
    if ![x, y, w, h, scale].iter().all(|v| v.is_finite())
        || x < 0.0
        || y < 0.0
        || w < 32.0
        || h < 32.0
        || w > 2000.0
        || h > 1000.0
        || scale <= 0.0
        || scale > 8.0
    {
        return Err("Invalid preview rectangle".into());
    }
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(source, &mut pid);
        if source.is_null()
            || pid != request.pid
            || pid == 0
            || pid == std::process::id()
            || GetAncestor(source, GA_ROOT) != source
            || IsWindowVisible(source) == 0
            || IsIconic(source) != 0
            || IsWindowVisible(owner) == 0
        {
            return Err("Window preview unavailable (closed, minimized or hidden)".into());
        }
        let b = bounds(owner).ok_or("Panel geometry unavailable")?;
        let px = b[0] + (x * scale).round() as i32;
        let py = b[1] + (y * scale).round() as i32;
        let pw = (w * scale).round() as i32;
        let ph = (h * scale).round() as i32;
        if px < b[0] || py < b[1] || px + pw > b[2] || py + ph > b[3] {
            return Err("Preview does not fit inside this panel".into());
        }
        let class: Vec<u16> = "STATIC".encode_utf16().chain(Some(0)).collect();
        let target = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            null(),
            WS_POPUP | WS_DISABLED,
            px,
            py,
            pw,
            ph,
            owner,
            null_mut(),
            null_mut(),
            null(),
        );
        if target.is_null() {
            return Err("Could not create thumbnail surface".into());
        }
        let mut thumb = null_mut();
        if DwmRegisterThumbnail(target, source, &mut thumb) != 0 || thumb.is_null() {
            DestroyWindow(target);
            return Err("Windows did not provide a live thumbnail".into());
        }
        let mut size = ThumbSize { cx: 0, cy: 0 };
        if DwmQueryThumbnailSourceSize(thumb, &mut size) != 0 || size.cx <= 0 || size.cy <= 0 {
            DwmUnregisterThumbnail(thumb);
            DestroyWindow(target);
            return Err("Window thumbnail has no available content".into());
        }
        let fit = (pw as f64 / size.cx as f64).min(ph as f64 / size.cy as f64);
        let dw = (size.cx as f64 * fit).round().max(1.0) as i32;
        let dh = (size.cy as f64 * fit).round().max(1.0) as i32;
        let left = (pw - dw) / 2;
        let top = (ph - dh) / 2;
        let props = ThumbProps {
            flags: 1 | 4 | 8,
            dest: RECT {
                left,
                top,
                right: left + dw,
                bottom: top + dh,
            },
            source: std::mem::zeroed(),
            opacity: 255,
            visible: 1,
            client_only: 0,
        };
        if DwmUpdateThumbnailProperties(thumb, &props) != 0
            || SetWindowPos(
                target,
                HWND_TOPMOST,
                px,
                py,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) == 0
        {
            DwmUnregisterThumbnail(thumb);
            DestroyWindow(target);
            return Err("Preview could not be displayed".into());
        }
        if SetTimer(owner, PREVIEW_TIMER, 100, Some(preview_timer)) == 0 {
            DwmUnregisterThumbnail(thumb);
            DestroyWindow(target);
            return Err("Preview lifetime timer failed".into());
        }
        PREVIEW.with(|s| {
            *s.borrow_mut() = Some(Preview {
                owner,
                source,
                pid,
                window: target,
                thumb,
                owner_rect: b,
            })
        });
    }
    Ok(())
}
// Standard Windows notification-area notification, no new persistent tray icon.
struct Notices {
    owner: HWND,
    last: HashMap<String, Instant>,
}
fn wide<const N: usize>(out: &mut [u16; N], text: &str) {
    out.fill(0);
    for (i, c) in text.encode_utf16().take(N - 1).enumerate() {
        out[i] = c;
    }
}
unsafe fn notice_data(owner: HWND) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = owner;
    data.uID = NOTIFY_ID;
    data
}
unsafe fn remove_notice(s: &mut Notices) {
    if !s.owner.is_null() {
        let d = notice_data(s.owner);
        Shell_NotifyIconW(NIM_DELETE, &d);
        KillTimer(s.owner, NOTIFY_TIMER);
        s.owner = null_mut();
    }
}
unsafe extern "system" fn notification_timer(_: HWND, _: u32, _: usize, _: u32) {
    NOTIFY.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            remove_notice(&mut s);
        }
    });
}
pub fn notify(
    app: &AppHandle,
    channel: &str,
    viewers: Option<u64>,
    test: bool,
) -> Result<bool, String> {
    let channel = channel.trim().to_ascii_lowercase();
    if channel.is_empty()
        || channel.len() > 25
        || !channel
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err("Enter a valid Twitch username first".into());
    }
    if !test {
        let store = app.state::<crate::state::Store>();
        let config = store.state.lock().unwrap();
        if !config.widgets.iter().any(|w| {
            w.kind == "twitch"
                && w.config
                    .get("channel")
                    .and_then(|v| v.as_str())
                    .map(|x| x.eq_ignore_ascii_case(&channel))
                    .unwrap_or(false)
                && w.config.get("liveNotifications").and_then(|v| v.as_bool()) == Some(true)
        }) {
            return Ok(false);
        }
    }
    let title = if test {
        "Snow's Widgets — test"
    } else {
        "Twitch — Live now"
    };
    let body = if test {
        format!("Twitch notifications are enabled for {channel}.")
    } else {
        format!(
            "{channel} is live{}.",
            viewers
                .map(|v| format!(" · {v} viewers"))
                .unwrap_or_default()
        )
    };
    show_notice(
        app,
        &channel,
        title,
        &body,
        crate::sounds::enabled("live"),
        None,
        test,
    )
}

/// A Windows notification from Snow's Widgets. `key` limits repeats (one per key per 10 minutes,
/// unless `force`); `on_click` runs when the user clicks it. Must run on the main thread.
pub fn show_notice(
    app: &AppHandle,
    key: &str,
    title: &str,
    body: &str,
    sound: bool,
    on_click: Option<fn(&AppHandle)>,
    force: bool,
) -> Result<bool, String> {
    let h = app
        .get_webview_window("appbar")
        .ok_or("No notification host")?
        .hwnd()
        .map_err(|e| e.to_string())?
        .0 as HWND;
    let _ = NOTICE_APP.set(app.clone());
    NOTIFY.with(|s| {
        let mut s = s.borrow_mut();
        s.last.retain(|_, t| t.elapsed() < Duration::from_secs(600));
        if !force && s.last.contains_key(key) {
            return Ok(false);
        }
        unsafe {
            let mut d = notice_data(h);
            if s.owner != h {
                remove_notice(&mut s);
                d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
                d.uCallbackMessage = NOTIFY_CALLBACK;
                d.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
                wide(&mut d.szTip, "Snow's Widgets");
                if Shell_NotifyIconW(NIM_ADD, &d) == 0 {
                    return Err("Windows rejected the notification icon".into());
                }
                SetWindowSubclass(h, Some(notice_proc), NOTICE_SUBCLASS, 0);
                s.owner = h;
            }
            d.uFlags = NIF_INFO;
            d.dwInfoFlags = NIIF_INFO | 0x80 | if sound { 0x10 } else { 0 }; // NIIF_RESPECT_QUIET_TIME
            wide(&mut d.szInfoTitle, title);
            wide(&mut d.szInfo, body);
            if Shell_NotifyIconW(NIM_MODIFY, &d) == 0 {
                remove_notice(&mut s);
                return Err("Windows rejected the notification".into());
            }
            if SetTimer(h, NOTIFY_TIMER, 20000, Some(notification_timer)) == 0 {
                remove_notice(&mut s);
                return Err("Notification cleanup timer failed".into());
            }
            ON_CLICK.with(|c| c.set(on_click));
            if !force {
                s.last.insert(key.to_string(), Instant::now());
            }
        }
        Ok(true)
    })
}
pub fn shutdown() {
    PREVIEW.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            if let Some(p) = s.take() {
                unsafe {
                    dispose(p);
                }
            }
        }
    });
    NOTIFY.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            unsafe {
                remove_notice(&mut s);
            }
        }
    });
}
