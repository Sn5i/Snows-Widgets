//! Reads the Windows taskbar with UI Automation: where Start, search, the app buttons, the
//! Widgets button and the tray are, and from that the two free gaps the zones can use.
//! Ported from the Testing Taskbar spike (stress-tested 2026-12-02).

use std::fmt::Write as _;

/// One thing on the taskbar that UI Automation reports.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub class: String,
    pub auto_id: String,
    pub control: i32,
    pub rect: [i32; 4],
}

/// What a scan found: the taskbar rectangle and the free gaps (screen px, [x0, x1]).
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub taskbar: [i32; 4],
    /// Between the left edge (or the Widgets button) and Start / the first app icon.
    pub left: Option<[i32; 2]>,
    /// Between the last app icon and the tray.
    pub right: Option<[i32; 2]>,
    pub items: Vec<Item>,
}

const BUTTON: i32 = 50000;
const GAP: i32 = 8;
/// Narrower than this and a gap is not worth using.
const MIN_ZONE: i32 = 60;

#[cfg(windows)]
pub use scanner::Scanner;

#[cfg(windows)]
mod scanner {
    use super::*;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Descendants,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, GetWindowThreadProcessId};

    pub struct Scanner {
        uia: IUIAutomation,
    }

    impl Scanner {
        /// COM must already be initialised on this thread.
        pub fn new() -> windows::core::Result<Self> {
            let uia: IUIAutomation =
                unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
            Ok(Self { uia })
        }

        pub fn scan(&self, tray: HWND) -> windows::core::Result<Layout> {
            let mut tb = RECT::default();
            unsafe { GetWindowRect(tray, &mut tb)? };
            let taskbar = [tb.left, tb.top, tb.right, tb.bottom];
            let root = unsafe { self.uia.ElementFromHandle(tray)? };
            let cond = unsafe { self.uia.CreateTrueCondition()? };
            let all = unsafe { root.FindAll(TreeScope_Descendants, &cond)? };
            let n = unsafe { all.Length()? };
            let mut items = Vec::new();
            // The zones are owned by the taskbar, so UI Automation lists their chips as part of
            // it. Their content lives in WebView2's own process, so keep only what the taskbar's
            // own process (Explorer) draws, or our widgets look like taskbar icons.
            let mut shell_pid = 0u32;
            unsafe { GetWindowThreadProcessId(tray, Some(&mut shell_pid)) };
            for i in 0..n {
                let Ok(e) = (unsafe { all.GetElement(i) }) else {
                    continue;
                };
                if unsafe { e.CurrentProcessId() }.map_or(true, |p| p as u32 != shell_pid) {
                    continue;
                }
                if let Some(item) = read(&e) {
                    items.push(item);
                }
            }
            Ok(layout(taskbar, items))
        }
    }

    fn read(e: &IUIAutomationElement) -> Option<Item> {
        unsafe {
            let r = e.CurrentBoundingRectangle().ok()?;
            Some(Item {
                class: e
                    .CurrentClassName()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
                auto_id: e
                    .CurrentAutomationId()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
                control: e.CurrentControlType().map(|c| c.0).unwrap_or(0),
                rect: [r.left, r.top, r.right, r.bottom],
            })
        }
    }
}

fn is_tray(i: &Item) -> bool {
    i.class.starts_with("SystemTray")
        || i.auto_id.starts_with("SystemTray")
        || i.class.contains("NotifyItem")
        || i.class == "TrayClockWClass"
        || i.class == "TrayNotifyWnd"
}

fn is_widgets(i: &Item) -> bool {
    i.auto_id == "WidgetsButton"
}

/// Turn the scanned items into the two free gaps.
pub fn layout(taskbar: [i32; 4], items: Vec<Item>) -> Layout {
    let [tl, tt, tr, tbm] = taskbar;
    let inside = |i: &Item| {
        let [l, t, r, b] = i.rect;
        r > l && b > t && l >= tl - 2 && r <= tr + 2 && t >= tt - 2 && b <= tbm + 2 && (b - t) >= 16
    };
    let mut center: Option<[i32; 2]> = None;
    let mut tray_left: Option<i32> = None;
    let mut widgets_right: Option<i32> = None;
    for i in items.iter().filter(|i| inside(i)) {
        if is_tray(i) {
            tray_left = Some(tray_left.map_or(i.rect[0], |v| v.min(i.rect[0])));
        } else if is_widgets(i) {
            widgets_right = Some(widgets_right.map_or(i.rect[2], |v| v.max(i.rect[2])));
        } else if i.control == BUTTON {
            center = Some(match center {
                None => [i.rect[0], i.rect[2]],
                Some([a, b]) => [a.min(i.rect[0]), b.max(i.rect[2])],
            });
        }
    }
    let tray_left = tray_left.unwrap_or(tr - 320);
    let left_start = widgets_right.unwrap_or(tl) + GAP;
    let (left, right) = match center {
        Some([a, b]) => (
            (a - GAP - left_start >= MIN_ZONE).then_some([left_start, a - GAP]),
            (tray_left - GAP - (b + GAP) >= MIN_ZONE).then_some([b + GAP, tray_left - GAP]),
        ),
        None => (None, None),
    };
    Layout {
        taskbar,
        left,
        right,
        items,
    }
}

/// Merge a new scan with the last good one. One scan sometimes sees only half the taskbar, so a
/// gap only goes away after 3 misses in a row. While the scan sees nothing at all (auto-hide,
/// Win+X menu), the last good gaps stay. `None` = keep the old layout as it is.
pub fn merge(old: Option<&Layout>, mut new: Layout, miss: &mut [u8; 2]) -> Option<Layout> {
    let empty = new.left.is_none() && new.right.is_none();
    if empty && old.is_some() {
        return None;
    }
    if let Some(old) = old {
        for (k, m) in miss.iter_mut().enumerate() {
            let (new_side, old_side) = if k == 0 {
                (&mut new.left, old.left)
            } else {
                (&mut new.right, old.right)
            };
            if new_side.is_some() {
                *m = 0;
            } else if old_side.is_some() {
                *m = m.saturating_add(1);
                if *m < 3 {
                    *new_side = old_side;
                }
            }
        }
    }
    Some(new)
}

/// A readable dump of everything found (for the log).
pub fn describe(l: &Layout) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "TB taskbar={:?} left gap={:?} right gap={:?}",
        l.taskbar, l.left, l.right
    );
    for i in &l.items {
        let tag = if is_tray(i) {
            "TRAY"
        } else if is_widgets(i) {
            "WIDGETS"
        } else if i.control == BUTTON {
            "BUTTON"
        } else {
            "      "
        };
        let _ = writeln!(
            s,
            "  {tag} type={} rect={:?} class={:?} id={:?}",
            i.control, i.rect, i.class, i.auto_id
        );
    }
    s
}

/// Window classes of the Windows shell (desktop, taskbar, Start, Search, flyouts).
pub fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "WorkerW"
            | "Progman"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
    )
}

/// Exe names of the Windows shell. When one of these is in front, the taskbar is showing.
pub fn is_shell_exe(exe: &str) -> bool {
    matches!(
        exe.to_ascii_lowercase().as_str(),
        "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "shellexperiencehost.exe"
            | "explorer.exe"
            | "shellhost.exe"
            | "textinputhost.exe"
            | "lockapp.exe"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(l: i32, r: i32) -> Item {
        Item {
            control: BUTTON,
            rect: [l, 1036, r, 1076],
            ..Default::default()
        }
    }
    fn tray(l: i32) -> Item {
        Item {
            class: "TrayNotifyWnd".into(),
            rect: [l, 1032, 1920, 1080],
            ..Default::default()
        }
    }
    const TB: [i32; 4] = [0, 1032, 1920, 1080];

    #[test]
    fn taskbar_shell_classes() {
        assert!(is_shell_class("Shell_TrayWnd"));
        assert!(is_shell_class("XamlExplorerHostIslandWindow"));
        assert!(is_shell_class("WorkerW"));
        assert!(!is_shell_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn taskbar_shell_exes() {
        assert!(is_shell_exe("StartMenuExperienceHost.exe"));
        assert!(!is_shell_exe("game.exe"));
    }

    #[test]
    fn taskbar_centred_icons_give_both_gaps() {
        let l = layout(TB, vec![button(700, 760), button(760, 1220), tray(1500)]);
        assert_eq!(l.left, Some([8, 692]));
        assert_eq!(l.right, Some([1228, 1492]));
    }

    #[test]
    fn taskbar_left_aligned_icons_have_no_left_gap() {
        let l = layout(TB, vec![button(12, 72), button(72, 520), tray(1500)]);
        assert_eq!(l.left, None);
        assert_eq!(l.right, Some([528, 1492]));
    }

    #[test]
    fn taskbar_widgets_button_starts_the_left_gap() {
        let w = Item {
            auto_id: "WidgetsButton".into(),
            rect: [0, 1032, 180, 1080],
            ..Default::default()
        };
        let l = layout(TB, vec![w, button(700, 1220), tray(1500)]);
        assert_eq!(l.left, Some([188, 692]));
    }

    #[test]
    fn taskbar_miss_counter_drops_side_after_3() {
        let good = layout(TB, vec![button(700, 1220), tray(1500)]);
        let mut miss = [0u8; 2];
        let mut cur = merge(None, good.clone(), &mut miss).unwrap();
        // Half a taskbar: only the right gap missing.
        let half = Layout {
            right: None,
            ..good.clone()
        };
        for round in 1..=3 {
            cur = merge(Some(&cur), half.clone(), &mut miss).unwrap();
            assert_eq!(cur.right.is_some(), round < 3, "round {round}");
        }
    }

    #[test]
    fn taskbar_empty_scan_keeps_last_good() {
        let good = layout(TB, vec![button(700, 1220), tray(1500)]);
        let mut miss = [0u8; 2];
        assert!(merge(Some(&good), Layout::default(), &mut miss).is_none());
    }
}
