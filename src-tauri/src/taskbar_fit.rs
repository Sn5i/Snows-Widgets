//! Which widget goes in which taskbar zone (pure; no Windows calls).
//!
//! Rules (Plans/2026-12-02-v0.9-design.md, "Which widget goes where"):
//! 1. The Snow logo chip goes first in the left zone, or first in the right zone when there is no
//!    left space.
//! 2. Widgets go on their own side, in list order, while they fit.
//! 3. A side with no space at all sends its widgets to the other side (after that side's own).
//! 4. What still doesn't fit folds into that zone's "+N" chip, whose width is reserved once
//!    anything overflows.

/// The logo chip's id in fit results.
pub const LOGO: &str = "__logo";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub struct FitItem {
    pub id: String,
    pub side: Side,
    /// Width in physical px.
    pub w: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fit {
    pub left: Vec<String>,
    pub right: Vec<String>,
    pub more_left: Vec<String>,
    pub more_right: Vec<String>,
}

/// Fill one zone: `queue` in order (logo first if given), into `gap` px.
/// Returns (shown, folded into "+N").
fn fill(queue: Vec<(&str, i32)>, gap: i32, more_w: i32, pad: i32) -> (Vec<String>, Vec<String>) {
    let total: i32 = queue.iter().map(|(_, w)| w + pad).sum();
    if total <= gap {
        return (
            queue.into_iter().map(|(id, _)| id.to_string()).collect(),
            Vec::new(),
        );
    }
    // Overflow: keep items while they fit next to the "+N" chip; once one doesn't fit, the rest fold.
    let mut used = more_w + pad;
    let mut shown = Vec::new();
    let mut more = Vec::new();
    for (id, w) in queue {
        if more.is_empty() && used + w + pad <= gap {
            used += w + pad;
            shown.push(id.to_string());
        } else {
            more.push(id.to_string());
        }
    }
    (shown, more)
}

/// Assign widgets to the two zones. Gaps are physical px (None = no space on that side).
/// An empty widget list gives an empty fit: the caller hides both zones.
pub fn fit(
    items: &[FitItem],
    left_gap: Option<i32>,
    right_gap: Option<i32>,
    logo_w: i32,
    more_w: i32,
    pad: i32,
) -> Fit {
    if items.is_empty() {
        return Fit::default();
    }
    let side = |s: Side| {
        items
            .iter()
            .filter(move |i| i.side == s)
            .map(|i| (i.id.as_str(), i.w))
    };
    let mut left: Vec<(&str, i32)> = Vec::new();
    let mut right: Vec<(&str, i32)> = Vec::new();
    match (left_gap, right_gap) {
        (Some(_), Some(_)) => {
            left.extend(side(Side::Left));
            right.extend(side(Side::Right));
        }
        (Some(_), None) => {
            left.extend(side(Side::Left));
            left.extend(side(Side::Right));
        }
        (None, _) => {
            right.extend(side(Side::Right));
            right.extend(side(Side::Left));
        }
    }
    let logo = (LOGO, logo_w);
    if left_gap.is_some() {
        left.insert(0, logo);
    } else {
        right.insert(0, logo);
    }
    let mut out = Fit::default();
    if let Some(g) = left_gap {
        (out.left, out.more_left) = fill(left, g, more_w, pad);
    }
    match right_gap {
        Some(g) => (out.right, out.more_right) = fill(right, g, more_w, pad),
        // No space anywhere on the right: everything meant for it folds into "+N".
        None => out.more_right = right.into_iter().map(|(id, _)| id.to_string()).collect(),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(spec: &[(&str, Side, i32)]) -> Vec<FitItem> {
        spec.iter()
            .map(|(id, side, w)| FitItem {
                id: id.to_string(),
                side: *side,
                w: *w,
            })
            .collect()
    }
    use Side::{Left as L, Right as R};

    #[test]
    fn all_fit_on_own_sides() {
        let it = items(&[
            ("a", L, 80),
            ("b", L, 80),
            ("c", L, 80),
            ("d", R, 80),
            ("e", R, 80),
        ]);
        let f = fit(&it, Some(600), Some(600), 40, 48, 4);
        assert_eq!(f.left, [LOGO, "a", "b", "c"]);
        assert_eq!(f.right, ["d", "e"]);
        assert!(f.more_left.is_empty() && f.more_right.is_empty());
    }

    #[test]
    fn no_left_gap_moves_left_items_right() {
        let it = items(&[("a", L, 80), ("d", R, 80)]);
        let f = fit(&it, None, Some(600), 40, 48, 4);
        assert!(f.left.is_empty());
        assert_eq!(f.right, [LOGO, "d", "a"]);
    }

    #[test]
    fn no_right_gap_moves_right_items_left() {
        let it = items(&[("a", L, 80), ("d", R, 80)]);
        let f = fit(&it, Some(600), None, 40, 48, 4);
        assert_eq!(f.left, [LOGO, "a", "d"]);
        assert!(f.right.is_empty() && f.more_right.is_empty());
    }

    #[test]
    fn overflow_goes_to_more_and_reserves_chip() {
        let it = items(&[
            ("a", R, 80),
            ("b", R, 80),
            ("c", R, 80),
            ("d", R, 80),
            ("e", R, 80),
        ]);
        let f = fit(&it, Some(600), Some(300), 40, 48, 4);
        assert_eq!(f.right, ["a", "b"]);
        assert_eq!(f.more_right, ["c", "d", "e"]);
        assert_eq!(f.left, [LOGO]);
    }

    #[test]
    fn fit_uses_physical_widths() {
        let at = |w| items(&[("a", R, w), ("b", R, w), ("c", R, w)]);
        let f100 = fit(&at(80), Some(600), Some(300), 40, 48, 4);
        let f150 = fit(&at(120), Some(600), Some(300), 40, 48, 4);
        assert_eq!(f100.more_right.len(), 0);
        // 3 × (120 + 4) = 372 > 300; "+N" (48 + 4) + 2 × 124 = 300 fits, so one folds.
        assert_eq!(f150.more_right.len(), 1);
    }

    #[test]
    fn empty_widget_list_gives_no_zones() {
        assert_eq!(fit(&[], Some(600), Some(600), 40, 48, 4), Fit::default());
    }

    #[test]
    fn no_gaps_at_all_puts_everything_in_more_right() {
        let it = items(&[("a", L, 80), ("d", R, 80)]);
        let f = fit(&it, None, None, 40, 48, 4);
        assert!(f.left.is_empty() && f.right.is_empty() && f.more_left.is_empty());
        assert_eq!(f.more_right, [LOGO, "d", "a"]);
    }

    #[test]
    fn order_is_kept_after_an_item_folds() {
        // A wide item folds; a later small one must not jump ahead of it.
        let it = items(&[("a", R, 80), ("wide", R, 200), ("small", R, 20)]);
        let f = fit(&it, Some(600), Some(200), 40, 48, 4);
        assert_eq!(f.right, ["a"]);
        assert_eq!(f.more_right, ["wide", "small"]);
    }
}

/// v0.9 auto-fallback: how long the taskbar has been too full. Ticks once a second.
#[derive(Default, Debug)]
pub struct Crowded {
    secs: u32,
    asked: bool,
}

/// Ten minutes straight of "+N" (or a side with widgets and no gap) before we offer the Snow bar.
pub const CROWDED_SECS: u32 = 600;

impl Crowded {
    /// True exactly once per app run, when the taskbar has been crowded for `CROWDED_SECS`
    /// straight. A roomy tick starts the count again. `never` = "Don't ask again".
    pub fn tick(&mut self, crowded_now: bool, dt_secs: u32, never: bool) -> bool {
        if !crowded_now {
            self.secs = 0;
            return false;
        }
        self.secs = self.secs.saturating_add(dt_secs);
        if never || self.asked || self.secs < CROWDED_SECS {
            return false;
        }
        self.asked = true;
        true
    }

    /// The offer couldn't be shown (no zone on screen): try again on the next crowded tick.
    pub fn not_shown(&mut self) {
        self.asked = false;
    }
}

#[cfg(test)]
mod crowded_tests {
    use super::Crowded;

    #[test]
    fn fires_once_after_10_min() {
        let mut c = Crowded::default();
        let fired: Vec<u32> = (1..=1300).filter(|_| c.tick(true, 1, false)).collect();
        assert_eq!(fired, vec![600]);
    }

    #[test]
    fn resets_when_space_returns() {
        let mut c = Crowded::default();
        for _ in 0..599 {
            assert!(!c.tick(true, 1, false));
        }
        assert!(!c.tick(false, 1, false));
        for _ in 0..599 {
            assert!(!c.tick(true, 1, false));
        }
        assert!(c.tick(true, 1, false));
    }

    #[test]
    fn not_shown_asks_again() {
        let mut c = Crowded::default();
        assert!((0..600).filter(|_| c.tick(true, 1, false)).count() == 1);
        c.not_shown();
        assert!(
            c.tick(true, 1, false),
            "an offer that never showed is retried"
        );
        assert!(!c.tick(true, 1, false));
    }

    #[test]
    fn never_ask_blocks() {
        let mut c = Crowded::default();
        assert!((0..2000).all(|_| !c.tick(true, 1, true)));
    }
}
