//! Glass dock apps: icons drawn the way the Windows taskbar draws them, the taskbar's pins read
//! from Windows' own list (Store apps included), and a signal to the dock the moment a window
//! opens, closes, minimizes or comes to the front.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, Once, OnceLock,
    },
};
use tauri::{AppHandle, Emitter};

/// Where an icon comes from.
pub enum IconSrc {
    /// A file, shortcut or `shell:AppsFolder\<app id>` item, as Explorer shows it.
    Shell(String),
    /// The icon a window sets for itself (apps run by a host such as Java), else `fallback`.
    Window(isize, String),
}

enum Slot {
    Ready(String),
    /// Failed at this time (ms); tried again after a while.
    Failed(u64),
}

fn cache() -> &'static Mutex<HashMap<String, Slot>> {
    static C: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h = (h ^ *b as u64).wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Programs that run other apps (the window's own icon is the app's, not theirs).
pub fn is_host(path: &str) -> bool {
    let exe = Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        exe.as_str(),
        "java.exe"
            | "javaw.exe"
            | "python.exe"
            | "pythonw.exe"
            | "py.exe"
            | "pyw.exe"
            | "rundll32.exe"
            | "dllhost.exe"
            | "mmc.exe"
            | "mshta.exe"
            | "wscript.exe"
            | "applicationframehost.exe"
    )
}

/// A PNG of the icon (cached in memory and on disk), or None if Windows has none for it.
pub fn icon_for(data_dir: &Path, src: IconSrc) -> Option<String> {
    let key = match &src {
        IconSrc::Shell(n) => format!("s:{}", n.to_lowercase()),
        IconSrc::Window(h, f) => format!("w:{h}:{}", f.to_lowercase()),
    };
    {
        let c = cache().lock().unwrap_or_else(|e| e.into_inner());
        match c.get(&key) {
            Some(Slot::Ready(p)) if Path::new(p).exists() => return Some(p.clone()),
            Some(Slot::Failed(at)) if now_ms().saturating_sub(*at) < 30_000 => return None,
            _ => {}
        }
    }
    let dir = data_dir.join("icons");
    let _ = std::fs::create_dir_all(&dir);
    let out: PathBuf = dir.join(format!("g2-{:016x}.png", fnv(&key)));
    let made = match &src {
        // Files keep the same icon: reuse the one made on an earlier run.
        IconSrc::Shell(n) => out.exists() || unsafe { shell_png(n, &out) },
        IconSrc::Window(h, fallback) => unsafe {
            window_png(*h, &out) || (!fallback.is_empty() && shell_png(fallback, &out))
        },
    };
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    if c.len() > 512 {
        c.clear();
    }
    if made {
        let p = out.to_string_lossy().into_owned();
        c.insert(key, Slot::Ready(p.clone()));
        Some(p)
    } else {
        c.insert(key, Slot::Failed(now_ms()));
        None
    }
}

fn com_init() {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    // Fails harmlessly if this thread already joined COM in another mode.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// Explorer's own picture of `name` (a path or shell: item), 64 px.
unsafe fn shell_png(name: &str, out: &Path) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName};
    com_init();
    let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(name), None) else {
        return false;
    };
    item_png(&item, out)
}

unsafe fn item_png(item: &windows::Win32::UI::Shell::IShellItem, out: &Path) -> bool {
    use windows::core::Interface;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SIIGBF_ICONONLY};
    let Ok(f) = item.cast::<IShellItemImageFactory>() else { return false };
    let Ok(hb) = f.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY) else { return false };
    let h = hb.0 as windows_sys::Win32::Graphics::Gdi::HBITMAP;
    let px = bitmap_rgba(h);
    windows_sys::Win32::Graphics::Gdi::DeleteObject(h as _);
    match px {
        Some((w, ht, rgba)) => save_png(w, ht, rgba, out),
        None => false,
    }
}

/// A bitmap's pixels, top row first, as RGBA.
unsafe fn bitmap_rgba(h: windows_sys::Win32::Graphics::Gdi::HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(h as _, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) == 0 {
        return None;
    }
    let (w, ht) = (bm.bmWidth, bm.bmHeight.abs());
    if w <= 0 || ht <= 0 || w > 1024 || ht > 1024 {
        return None;
    }
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -ht;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut buf = vec![0u8; (w * ht * 4) as usize];
    let dc = GetDC(std::ptr::null_mut());
    let n = GetDIBits(dc, h, 0, ht as u32, buf.as_mut_ptr() as *mut _, &mut bmi, DIB_RGB_COLORS);
    ReleaseDC(std::ptr::null_mut(), dc);
    if n == 0 {
        return None;
    }
    for p in buf.chunks_exact_mut(4) {
        p.swap(0, 2); // BGRA -> RGBA
    }
    Some((w as u32, ht as u32, buf))
}

/// The icon a window sets for itself (what the taskbar shows for it).
unsafe fn window_png(h: isize, out: &Path) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let hwnd = h as windows_sys::Win32::Foundation::HWND;
    if IsWindow(hwnd) == 0 {
        return false;
    }
    let ask = |which: usize| -> usize {
        let mut r: usize = 0;
        SendMessageTimeoutW(hwnd, WM_GETICON, which, 0, SMTO_ABORTIFHUNG | SMTO_BLOCK, 200, &mut r);
        r
    };
    let mut icon = ask(ICON_BIG as usize);
    if icon == 0 {
        icon = GetClassLongPtrW(hwnd, GCLP_HICON);
    }
    if icon == 0 {
        icon = ask(ICON_SMALL2 as usize);
    }
    if icon == 0 {
        return false;
    }
    match icon_rgba(icon as HICON) {
        Some((s, rgba)) => save_png(s, s, rgba, out),
        None => false,
    }
}

/// Draw an icon at its own size (at least 32 px) into RGBA pixels.
unsafe fn icon_rgba(icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<(u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let mut ii: ICONINFO = std::mem::zeroed();
    let mut size = 32;
    if GetIconInfo(icon, &mut ii) != 0 {
        let mut bm: BITMAP = std::mem::zeroed();
        let src = if ii.hbmColor.is_null() { ii.hbmMask } else { ii.hbmColor };
        if GetObjectW(src as _, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) != 0 {
            size = bm.bmWidth.clamp(32, 64);
        }
        if !ii.hbmColor.is_null() {
            DeleteObject(ii.hbmColor as _);
        }
        if !ii.hbmMask.is_null() {
            DeleteObject(ii.hbmMask as _);
        }
    }
    let draw = |flags: u32| -> Option<Vec<u8>> {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size;
        bmi.bmiHeader.biHeight = -size;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, dib as _);
        DrawIconEx(dc, 0, 0, icon, size, size, 0, std::ptr::null_mut(), flags);
        let mut v = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize).to_vec();
        SelectObject(dc, old);
        DeleteObject(dib as _);
        DeleteDC(dc);
        for p in v.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        Some(v)
    };
    let mut px = draw(DI_NORMAL)?;
    // Old icons have no alpha: take the shape from their mask (black = drawn).
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        let mask = draw(DI_MASK)?;
        for (p, m) in px.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
            p[3] = if m[0] < 128 { 255 } else { 0 };
        }
    }
    Some((size as u32, px))
}

/// Save RGBA pixels as a PNG: straight (not premultiplied) alpha, trimmed to the drawn part
/// when the icon only fills a small corner of the picture.
fn save_png(w: u32, h: u32, mut px: Vec<u8>, out: &Path) -> bool {
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        if px.chunks_exact(4).all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0) {
            return false; // Nothing drawn.
        }
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    let premultiplied = px.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
    if premultiplied {
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a > 0 && a < 255 {
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if px[((y * w + x) * 4 + 3) as usize] > 8 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x1 < x0 {
        return false;
    }
    let Some(img) = image::RgbaImage::from_raw(w, h, px) else { return false };
    let side = (x1 - x0 + 1).max(y1 - y0 + 1);
    let img = if side * 10 < w * 6 {
        // A small icon in the corner of a big picture: keep just the icon, centred.
        let mut sq = image::RgbaImage::new(side, side);
        let sub = image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
        image::imageops::overlay(&mut sq, &sub, ((side - sub.width()) / 2) as i64, ((side - sub.height()) / 2) as i64);
        sq
    } else {
        img
    };
    img.save(out).is_ok()
}

/// The app id Windows groups a window under (Store apps and many others set one), or "".
pub fn window_aumid(h: isize) -> String {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc};
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    unsafe {
        com_init();
        let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(HWND(h as _)) else {
            return String::new();
        };
        let Ok(v) = store.GetValue(&PKEY_AppUserModel_ID) else { return String::new() };
        let Ok(p) = PropVariantToStringAlloc(&v) else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// One pin from the taskbar's own list, in its order.
pub struct FavItem {
    pub name: String,
    /// The pin's shortcut file, if it has one.
    pub lnk: Option<String>,
    /// A Store app's id (pins without a shortcut file).
    pub aumid: Option<String>,
    pub icon: Option<String>,
}

/// Read the taskbar's "Favorites" record: one shell item per pin. Each entry is a 4-byte size,
/// the item's ID list, then one separator byte; 0xFF ends the list.
pub fn favorites(blob: &[u8], data_dir: &Path) -> Vec<FavItem> {
    use windows::Win32::UI::Shell::{
        Common::ITEMIDLIST, IShellItem, SHCreateItemFromIDList, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
        SIGDN_PARENTRELATIVEPARSING,
    };
    com_init();
    let mut items = Vec::new();
    let mut p = 1usize;
    while p + 4 <= blob.len() && blob[p] != 0xFF && items.len() < 200 {
        let len = u32::from_le_bytes([blob[p], blob[p + 1], blob[p + 2], blob[p + 3]]) as usize;
        if len == 0 || p + 4 + len > blob.len() {
            break;
        }
        let mut pidl = blob[p + 4..p + 4 + len].to_vec();
        pidl.extend_from_slice(&[0, 0, 0, 0]);
        p += 4 + len + 1;
        unsafe {
            let Ok(item) = SHCreateItemFromIDList::<IShellItem>(pidl.as_ptr() as *const ITEMIDLIST) else {
                continue;
            };
            let name_of = |k| {
                item.GetDisplayName(k).ok().map(|s| {
                    let t = s.to_string().unwrap_or_default();
                    windows::Win32::System::Com::CoTaskMemFree(Some(s.0 as _));
                    t
                })
            };
            let name = name_of(SIGDN_NORMALDISPLAY).unwrap_or_default();
            let abs = name_of(SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default();
            let (lnk, aumid) = if abs.to_lowercase().ends_with(".lnk") && Path::new(&abs).exists() {
                (Some(abs.clone()), None)
            } else {
                match name_of(SIGDN_PARENTRELATIVEPARSING) {
                    Some(id) if id.contains('!') => (None, Some(id)),
                    _ => continue,
                }
            };
            let icon = match (&lnk, &aumid) {
                (Some(l), _) => icon_for(data_dir, IconSrc::Shell(l.clone())),
                (None, Some(a)) => icon_for(data_dir, IconSrc::Shell(format!("shell:AppsFolder\\{a}"))),
                _ => None,
            };
            items.push(FavItem { name, lnk, aumid, icon });
        }
    }
    items
}

// ---- Telling the dock that windows changed ----

static DIRTY: AtomicBool = AtomicBool::new(false);
/// The app windows the dock showed last (to tell new and closing windows from the rest).
fn known() -> &'static Mutex<HashSet<isize>> {
    static K: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
    K.get_or_init(|| Mutex::new(HashSet::new()))
}
pub fn set_known(hwnds: impl Iterator<Item = isize>) {
    *known().lock().unwrap_or_else(|e| e.into_inner()) = hwnds.collect();
}

/// Start watching windows and the taskbar's pins (once). The dock gets "glass-apps-changed"
/// within ~50 ms of a window opening, closing, minimizing or coming to the front, and
/// "glass-pins-changed" when the taskbar's pins change.
pub fn watch(app: AppHandle) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| unsafe {
            use windows::Win32::UI::Accessibility::SetWinEventHook;
            use windows::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, GetMessageW, TranslateMessage, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
            };
            let f = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            for (a, b) in [(0x0003, 0x0003), (0x0016, 0x0017), (0x8001, 0x8003), (0x800C, 0x800C), (0x8017, 0x8018)] {
                let _ = SetWinEventHook(a, b, None, Some(window_event), 0, 0, f);
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
        let a = app.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if DIRTY.swap(false, Ordering::Relaxed) {
                let _ = a.emit("glass-apps-changed", ());
            }
        });
        std::thread::spawn(move || watch_pins(app));
    });
}

unsafe extern "system" fn window_event(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    hwnd: windows::Win32::Foundation::HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOT};
    if id_object != 0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    let h = hwnd.0 as isize;
    let is_known = known().lock().unwrap_or_else(|e| e.into_inner()).contains(&h);
    let changed = match event {
        0x0003 | 0x0016 | 0x0017 => true, // front window, minimize, restore
        0x8001 | 0x8003 | 0x8017 => is_known, // a dock app's window closes or hides
        // A window shows (or gets its first title): only top-level ones the dock doesn't have.
        // (Tooltips, menus and other tool windows never get a dock button.)
        _ => {
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongW, GWL_EXSTYLE, WS_EX_TOOLWINDOW};
            !is_known
                && GetAncestor(h as _, GA_ROOT) as isize == h
                && GetWindowLongW(h as _, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
        }
    };
    if changed {
        DIRTY.store(true, Ordering::Relaxed);
    }
}

/// Follow the taskbar's pin list and tell the dock when it changes. Windows doesn't send registry
/// change notifications for these writes (tested: RegNotifyChangeKeyValue never fires), so read
/// its change counters every 150 ms instead: two small numbers, practically free.
fn watch_pins(app: AppHandle) {
    use windows_sys::Win32::System::Registry::*;
    let path: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband\0".encode_utf16().collect();
    let read = |name: &str| -> u64 {
        let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut v: u32 = 0;
        let mut size = 4u32;
        let mut blob_size = 0u32;
        unsafe {
            let ok = RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD,
                std::ptr::null_mut(), (&mut v as *mut u32).cast(), &mut size) == 0;
            // The list's size too, in case a Windows version doesn't keep the counters.
            let fav: Vec<u16> = "Favorites\0".encode_utf16().collect();
            RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), fav.as_ptr(), RRF_RT_REG_BINARY,
                std::ptr::null_mut(), std::ptr::null_mut(), &mut blob_size);

            if !ok { v = 0; }
        }
        ((v as u64) << 32) | blob_size as u64
    };
    let sig = || read("FavoritesChanges") ^ read("FavoritesRemovedChanges").rotate_left(16);
    let mut last = sig();
    crate::appbar::log("PINS watcher started");
    loop {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let now = sig();
        if now != last {
            last = now;
            crate::appbar::log("PINS changed in Windows");
            let _ = app.emit("glass-pins-changed", ());
        }
    }
}

/// The app id of a packaged (Store) app's process, such as the new Notepad, whose windows don't
/// carry one themselves; "" for ordinary programs.
pub fn process_aumid(pid: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let ok = GetApplicationUserModelId(p, &mut len, buf.as_mut_ptr()) == 0;
        CloseHandle(p);
        if !ok || len == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)])
    }
}
