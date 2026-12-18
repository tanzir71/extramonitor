//! Millimetre desk map snapping and pixel layout alignment (`02-ARCHITECTURE.md`).

use crate::ipc::{Wh, Xy};

#[derive(Debug, Clone, Copy)]
pub struct DeskRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub px_w: u32,
    pub px_h: u32,
    pub px_x: i32,
    pub px_y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnappedPlacement {
    pub mm_at: Xy,
    pub px_at: (i32, i32),
    pub side: Side,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
    Above,
    Below,
}

const MIN_SHARED_MM: f64 = 10.0;

/// Snap a screen of size `mm` placed near `desired` to touch one edge of `anchors`
/// with zero gap and at least 10 mm shared edge, and compute the aligned pixel coordinate
/// so the midpoint of the shared edge crosses identically on both displays.
pub fn snap_and_place(
    desired: Xy,
    mm: Wh,
    px: Wh,
    anchors: &[DeskRect],
) -> Option<SnappedPlacement> {
    if anchors.is_empty() {
        return None;
    }
    let mw = mm.w.max(1) as f64;
    let mh = mm.h.max(1) as f64;

    let mut best: Option<(f64, SnappedPlacement)> = None;

    for a in anchors {
        // 4 candidate sides: right, left, below, above
        let candidates = [
            // Right of anchor: x = a.x + a.w, y clamped to share >= MIN_SHARED_MM
            (
                Side::Right,
                a.x + a.w,
                clamp_overlap(desired.y, mh, a.y, a.h),
            ),
            // Left of anchor: x = a.x - mw
            (
                Side::Left,
                a.x - mw,
                clamp_overlap(desired.y, mh, a.y, a.h),
            ),
            // Below anchor: y = a.y + a.h
            (
                Side::Below,
                clamp_overlap(desired.x, mw, a.x, a.w),
                a.y + a.h,
            ),
            // Above anchor: y = a.y - mh
            (
                Side::Above,
                clamp_overlap(desired.x, mw, a.x, a.w),
                a.y - mh,
            ),
        ];

        for (side, sx, sy) in candidates {
            let dist = ((sx - desired.x).powi(2) + (sy - desired.y).powi(2)).sqrt();
            let px_at = align_pixels(side, sx, sy, mw, mh, px, a);
            let candidate = SnappedPlacement {
                mm_at: Xy {
                    x: sx.round(),
                    y: sy.round(),
                },
                px_at,
                side,
            };
            if best.as_ref().is_none_or(|(d, _)| dist < *d) {
                best = Some((dist, candidate));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn clamp_overlap(pos: f64, len: f64, anchor_pos: f64, anchor_len: f64) -> f64 {
    let min_shared = MIN_SHARED_MM.min(len).min(anchor_len);
    let min_pos = anchor_pos + min_shared - len;
    let max_pos = anchor_pos + anchor_len - min_shared;
    pos.clamp(min_pos, max_pos)
}

fn align_pixels(side: Side, sx: f64, sy: f64, mw: f64, mh: f64, px: Wh, a: &DeskRect) -> (i32, i32) {
    match side {
        Side::Right | Side::Left => {
            let top = sy.max(a.y);
            let bot = (sy + mh).min(a.y + a.h);
            let c = (top + bot) * 0.5;
            let anchor_frac = ((c - a.y) / a.h.max(1.0)).clamp(0.0, 1.0);
            let screen_frac = ((c - sy) / mh.max(1.0)).clamp(0.0, 1.0);
            let c_px_y = a.px_y as f64 + anchor_frac * a.px_h as f64;
            let py = (c_px_y - screen_frac * px.h as f64).round() as i32;
            let px_x = if side == Side::Right {
                a.px_x + a.px_w as i32
            } else {
                a.px_x - px.w as i32
            };
            (px_x, py)
        }
        Side::Below | Side::Above => {
            let left = sx.max(a.x);
            let right = (sx + mw).min(a.x + a.w);
            let c = (left + right) * 0.5;
            let anchor_frac = ((c - a.x) / a.w.max(1.0)).clamp(0.0, 1.0);
            let screen_frac = ((c - sx) / mw.max(1.0)).clamp(0.0, 1.0);
            let c_px_x = a.px_x as f64 + anchor_frac * a.px_w as f64;
            let px_x = (c_px_x - screen_frac * px.w as f64).round() as i32;
            let py = if side == Side::Below {
                a.px_y + a.px_h as i32
            } else {
                a.px_y - px.h as i32
            };
            (px_x, py)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_right_and_aligns_shared_midpoint() {
        let main = DeskRect {
            x: 0.0,
            y: 0.0,
            w: 600.0,
            h: 340.0,
            px_w: 2560,
            px_h: 1440,
            px_x: 0,
            px_y: 0,
        };
        let p = snap_and_place(
            Xy { x: 615.0, y: 100.0 },
            Wh { w: 240, h: 140 },
            Wh { w: 2560, h: 1600 },
            &[main],
        )
        .unwrap();
        assert_eq!(p.side, Side::Right);
        assert_eq!(p.mm_at.x, 600.0);
        assert_eq!(p.px_at.0, 2560);
        // Shared midpoint c = 170 mm -> 50% of main height (720 px) = 50% of tablet height (800 px) -> py = -80
        assert_eq!(p.px_at.1, -80);
    }

    #[test]
    fn enforces_minimum_10mm_shared_edge() {
        let main = DeskRect {
            x: 0.0,
            y: 0.0,
            w: 600.0,
            h: 340.0,
            px_w: 1920,
            px_h: 1080,
            px_x: 0,
            px_y: 0,
        };
        let p = snap_and_place(
            Xy { x: 650.0, y: 360.0 },
            Wh { w: 200, h: 100 },
            Wh { w: 1280, h: 800 },
            &[main],
        )
        .unwrap();
        assert_eq!(p.side, Side::Right);
        assert!(p.mm_at.y <= 330.0);
    }
}
