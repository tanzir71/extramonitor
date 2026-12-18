//! Window position save/restore when a virtual screen leaves and returns,
//! plus dark-screen / clamshell safety (`04-ENGINE.md` and `07-PROBLEMS.md`).

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WinRect {
    pub fn center(self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }

    pub fn contains_point(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn close_to(self, other: WinRect, tol: i32) -> bool {
        (self.left - other.left).abs() <= tol
            && (self.top - other.top).abs() <= tol
            && (self.right - other.right).abs() <= tol
            && (self.bottom - other.bottom).abs() <= tol
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedWindow {
    pub hwnd: usize,
    pub orig: WinRect,
    /// Where Windows relocated the window right after the virtual display detached.
    /// If the user later moved it elsewhere, we skip restoring it (`04-ENGINE.md`).
    pub relocated: Option<WinRect>,
    pub show_cmd: u32,
}

#[derive(Debug, Default)]
pub struct WindowTracker {
    by_screen: HashMap<String, Vec<SavedWindow>>,
}

impl WindowTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pure core: record all windows whose center lies inside `monitor_rect`.
    pub fn record_snapshot(
        &mut self,
        screen_id: &str,
        monitor_rect: WinRect,
        windows: &[(usize, WinRect, u32)],
    ) -> u32 {
        let mut saved = Vec::new();
        for &(hwnd, rect, show_cmd) in windows {
            let (cx, cy) = rect.center();
            if monitor_rect.contains_point(cx, cy) {
                saved.push(SavedWindow {
                    hwnd,
                    orig: rect,
                    relocated: None,
                    show_cmd,
                });
            }
        }
        let count = saved.len() as u32;
        if count > 0 {
            self.by_screen.insert(screen_id.to_string(), saved);
        } else {
            self.by_screen.remove(screen_id);
        }
        count
    }

    /// Record where Windows placed the saved windows right after detaching the virtual screen.
    pub fn record_relocated(&mut self, screen_id: &str, current: &HashMap<usize, WinRect>) {
        if let Some(list) = self.by_screen.get_mut(screen_id) {
            for w in list.iter_mut() {
                if let Some(&r) = current.get(&w.hwnd) {
                    w.relocated = Some(r);
                }
            }
        }
    }

    /// Pure core: compute which saved windows should be restored (skipping any moved by user).
    pub fn plan_restore(
        &mut self,
        screen_id: &str,
        current: &HashMap<usize, WinRect>,
    ) -> Vec<SavedWindow> {
        let Some(list) = self.by_screen.remove(screen_id) else {
            return Vec::new();
        };
        let mut to_restore = Vec::new();
        for w in list {
            let Some(&now_rect) = current.get(&w.hwnd) else {
                continue; // Window was closed while screen was away
            };
            if let Some(reloc) = w.relocated {
                // Skip if user dragged or resized the window since Windows relocated it
                if !now_rect.close_to(reloc, 16) {
                    continue;
                }
            }
            to_restore.push(w);
        }
        to_restore
    }

    pub fn saved_count(&self, screen_id: &str) -> u32 {
        self.by_screen
            .get(screen_id)
            .map(|v| v.len() as u32)
            .unwrap_or(0)
    }

    /// Capture live top-level windows on `monitor_rect` on Windows.
    #[cfg(windows)]
    pub fn capture_live(&mut self, screen_id: &str, monitor_rect: WinRect) -> u32 {
        let snap = enum_visible_windows();
        self.record_snapshot(screen_id, monitor_rect, &snap)
    }

    #[cfg(not(windows))]
    pub fn capture_live(&mut self, _screen_id: &str, _monitor_rect: WinRect) -> u32 {
        0
    }

    /// Record post-detach relocated positions on Windows.
    #[cfg(windows)]
    pub fn snapshot_relocated_live(&mut self, screen_id: &str) {
        let cur: HashMap<usize, WinRect> = enum_visible_windows()
            .into_iter()
            .map(|(h, r, _)| (h, r))
            .collect();
        self.record_relocated(screen_id, &cur);
    }

    #[cfg(not(windows))]
    pub fn snapshot_relocated_live(&mut self, _screen_id: &str) {}

    /// Restore saved windows onto the returning virtual monitor on Windows.
    #[cfg(windows)]
    pub fn restore_live(&mut self, screen_id: &str) -> u32 {
        let cur: HashMap<usize, WinRect> = enum_visible_windows()
            .into_iter()
            .map(|(h, r, _)| (h, r))
            .collect();
        let plan = self.plan_restore(screen_id, &cur);
        let mut restored = 0u32;
        for w in plan {
            if apply_window_placement(w) {
                restored += 1;
            }
        }
        restored
    }

    #[cfg(not(windows))]
    pub fn restore_live(&mut self, _screen_id: &str) -> u32 {
        0
    }
}

/// Never save a layout in which only virtual screens are active (`07-PROBLEMS.md`).
pub fn can_save_layout(active_real_displays: usize) -> bool {
    active_real_displays > 0
}

/// If every real display disappears, take virtual screens down unless the user intentionally
/// joined a tablet in clamshell mode during this session (`07-PROBLEMS.md`).
pub fn should_detach_all_virtual_for_dark_guard(
    active_real_displays: usize,
    clamshell_intentional: bool,
) -> bool {
    active_real_displays == 0 && !clamshell_intentional
}

#[cfg(windows)]
fn enum_visible_windows() -> Vec<(usize, WinRect, u32)> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowPlacement, GetWindowRect, IsWindowVisible, WINDOWPLACEMENT,
    };

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut wp = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd, &mut wp).is_err() {
                return BOOL(1);
            }
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_err() {
                return BOOL(1);
            }
            if rc.right - rc.left < 60 || rc.bottom - rc.top < 40 {
                return BOOL(1);
            }
            let out = &mut *(lparam.0 as *mut Vec<(usize, WinRect, u32)>);
            out.push((
                hwnd.0 as usize,
                WinRect {
                    left: rc.left,
                    top: rc.top,
                    right: rc.right,
                    bottom: rc.bottom,
                },
                wp.showCmd,
            ));
            BOOL(1)
        }
    }

    let mut list: Vec<(usize, WinRect, u32)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

#[cfg(windows)]
fn apply_window_placement(w: SavedWindow) -> bool {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, IsWindow, SetWindowPlacement, WINDOWPLACEMENT,
    };
    unsafe {
        let hwnd = HWND(w.hwnd as *mut core::ffi::c_void);
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if GetWindowPlacement(hwnd, &mut wp).is_err() {
            return false;
        }
        wp.rcNormalPosition = RECT {
            left: w.orig.left,
            top: w.orig.top,
            right: w.orig.right,
            bottom: w.orig.bottom,
        };
        wp.showCmd = w.show_cmd;
        SetWindowPlacement(hwnd, &wp).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_unmoved_windows_and_skips_user_moved_windows() {
        let mut tracker = WindowTracker::new();
        let virt = WinRect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1200,
        };
        let w1 = (
            101,
            WinRect {
                left: 2000,
                top: 100,
                right: 2800,
                bottom: 700,
            },
            1,
        );
        let w2 = (
            102,
            WinRect {
                left: 2900,
                top: 120,
                right: 3700,
                bottom: 800,
            },
            1,
        );
        let on_main = (
            103,
            WinRect {
                left: 100,
                top: 100,
                right: 900,
                bottom: 700,
            },
            1,
        );
        assert_eq!(tracker.record_snapshot("s1", virt, &[w1, w2, on_main]), 2);

        // Windows relocates both virtual-screen windows to primary monitor
        let mut reloc = HashMap::new();
        reloc.insert(
            101,
            WinRect {
                left: 80,
                top: 80,
                right: 880,
                bottom: 680,
            },
        );
        reloc.insert(
            102,
            WinRect {
                left: 120,
                top: 120,
                right: 920,
                bottom: 800,
            },
        );
        tracker.record_relocated("s1", &reloc);

        // User drags window 102 somewhere else, leaves 101 untouched
        let mut on_return = reloc.clone();
        on_return.insert(
            102,
            WinRect {
                left: 500,
                top: 300,
                right: 1300,
                bottom: 980,
            },
        );
        let plan = tracker.plan_restore("s1", &on_return);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].hwnd, 101);
        assert_eq!(plan[0].orig, w1.1);
    }

    #[test]
    fn dark_screen_safety_guards() {
        assert!(!can_save_layout(0));
        assert!(can_save_layout(1));
        assert!(should_detach_all_virtual_for_dark_guard(0, false));
        assert!(!should_detach_all_virtual_for_dark_guard(0, true));
        assert!(!should_detach_all_virtual_for_dark_guard(1, false));
    }
}
