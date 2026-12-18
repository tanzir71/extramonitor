//! Problem detection, hysteresis, distro encoder commands, and priority selection (`07-PROBLEMS.md`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::ipc::{
    DriverStatus, FirewallStatus, Id, OsKind, Problem, ProblemCode, Role, ScreenState, State,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuVendor {
    Intel,
    Amd,
    Nvidia,
    Unknown,
}

/// Resolve the exact verified command for `encoder-slow` (`07-PROBLEMS.md`).
/// Returns `None` if distro/GPU doesn't match or the package manager check fails.
pub fn resolve_encoder_slow_command<F>(
    os_release: &str,
    vendor: GpuVendor,
    mut cmd_available: F,
) -> Option<(String, String)>
where
    F: FnMut(&str) -> bool,
{
    let mut id = String::new();
    let mut id_like = String::new();
    for line in os_release.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("ID=") {
            id = v.trim_matches('"').to_ascii_lowercase();
        } else if let Some(v) = line.strip_prefix("ID_LIKE=") {
            id_like = v.trim_matches('"').to_ascii_lowercase();
        }
    }
    let is_fedora = id == "fedora" || id_like.contains("fedora");
    let is_debian = id == "debian"
        || id == "ubuntu"
        || id_like.contains("debian")
        || id_like.contains("ubuntu");
    let is_arch = id == "arch" || id_like.contains("arch");

    if is_fedora && vendor == GpuVendor::Amd && cmd_available("dnf") {
        return Some((
            "Fedora".into(),
            "sudo dnf swap mesa-va-drivers mesa-va-drivers-freeworld".into(),
        ));
    }
    if is_fedora && vendor == GpuVendor::Intel && cmd_available("dnf") {
        return Some(("Fedora".into(), "sudo dnf install intel-media-driver".into()));
    }
    if is_debian && vendor == GpuVendor::Intel && cmd_available("apt") {
        return Some((
            "Debian/Ubuntu".into(),
            "sudo apt install intel-media-va-driver-non-free".into(),
        ));
    }
    if is_arch && vendor == GpuVendor::Intel && cmd_available("pacman") {
        return Some(("Arch".into(), "sudo pacman -S intel-media-driver".into()));
    }
    None
}

/// Detect GPU vendor on Linux from `/sys/class/drm/card*/device/vendor`.
#[cfg(not(windows))]
pub fn detect_linux_gpu_vendor() -> GpuVendor {
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let p = entry.path().join("device/vendor");
            if let Ok(raw) = std::fs::read_to_string(p) {
                match raw.trim().to_ascii_lowercase().as_str() {
                    "0x8086" => return GpuVendor::Intel,
                    "0x1002" => return GpuVendor::Amd,
                    "0x10de" => return GpuVendor::Nvidia,
                    _ => {}
                }
            }
        }
    }
    GpuVendor::Unknown
}

/// Parse a KDE Plasma / KWin version string (e.g. `kwin 6.7.4` or `plasmashell 6.8.0`) -> `(major, minor)`.
pub fn parse_plasma_version(output: &str) -> Option<(u32, u32)> {
    for tok in output.split_whitespace() {
        let mut parts = tok.split('.');
        if let (Some(maj), Some(min)) = (parts.next(), parts.next()) {
            if let (Ok(m), Ok(n)) = (maj.parse::<u32>(), min.parse::<u32>()) {
                return Some((m, n));
            }
        }
    }
    None
}

/// Returns `true` if KDE Plasma is older than 6.8 and requires a sign-out (`07-PROBLEMS.md`).
pub fn plasma_needs_sign_out(version: (u32, u32)) -> bool {
    version.0 < 6 || (version.0 == 6 && version.1 < 8)
}

#[derive(Debug, Default)]
pub struct HealthTracker {
    /// When a joined screen first disappeared from active monitors while still virtual.
    screen_off_since: HashMap<Id, Instant>,
    /// Last time `screen-off` was fixed per screen; if it recurs within 60 s, show bug report first.
    screen_off_fixed_at: HashMap<Id, Instant>,
    /// Screens currently flagged as `screen-off` (>2 s inactive).
    pub active_screen_off: HashMap<Id, bool>, // id -> suggest_bug_report

    /// Per-screen delay hysteresis: >100ms median or >200ms p95 for 5s => late; 10s good => clear.
    late_bad_since: HashMap<Id, Instant>,
    late_good_since: HashMap<Id, Instant>,
    pub late_screens: HashSet<Id>,

    /// Set when a browser joined, received frames for 3s, and rendered zero frames.
    pub browser_silent_screen: Option<Id>,
    /// Set when Linux desktop falls back to portal permission request.
    pub portal_ask_active: bool,
    /// Set when Linux startup test encode fell back to CPU x264.
    pub encoder_slow_data: Option<BTreeMap<String, String>>,
    /// Set when pairing from a visible tablet timed out (firewall suspect).
    pub firewall_suspect_screen: Option<Id>,
}

impl HealthTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Update `screen-off` state for a joined screen.
    /// `is_virtual_only` = true when monitor is in `virtual_monitors()` but NOT in active `monitors()`.
    pub fn tick_screen_off(&mut self, id: &str, is_virtual_only: bool, now: Instant) {
        if is_virtual_only {
            let since = *self
                .screen_off_since
                .entry(id.to_string())
                .or_insert(now);
            if now.duration_since(since) >= Duration::from_secs(2) {
                let repeat_within_min = self
                    .screen_off_fixed_at
                    .get(id)
                    .map(|t| now.duration_since(*t) <= Duration::from_secs(60))
                    .unwrap_or(false);
                self.active_screen_off
                    .insert(id.to_string(), repeat_within_min);
            }
        } else {
            self.screen_off_since.remove(id);
            self.active_screen_off.remove(id);
        }
    }

    pub fn mark_screen_off_fixed(&mut self, id: &str, now: Instant) {
        self.screen_off_since.remove(id);
        self.active_screen_off.remove(id);
        self.screen_off_fixed_at.insert(id.to_string(), now);
    }

    /// Update `late` hysteresis (`04-ENGINE.md` & `07-PROBLEMS.md`):
    /// median > 100 ms OR p95 > 200 ms for 5 s => late; clear after 10 good seconds.
    pub fn tick_delay(&mut self, id: &str, median_ms: u32, p95_ms: u32, now: Instant) -> bool {
        let is_bad = median_ms > 100 || p95_ms > 200;
        if is_bad {
            self.late_good_since.remove(id);
            let since = *self.late_bad_since.entry(id.to_string()).or_insert(now);
            if now.duration_since(since) >= Duration::from_secs(5) {
                self.late_screens.insert(id.to_string());
            }
        } else {
            self.late_bad_since.remove(id);
            if self.late_screens.contains(id) {
                let good_since = *self
                    .late_good_since
                    .entry(id.to_string())
                    .or_insert(now);
                if now.duration_since(good_since) >= Duration::from_secs(10) {
                    self.late_screens.remove(id);
                    self.late_good_since.remove(id);
                }
            }
        }
        self.late_screens.contains(id)
    }

    pub fn clear_screen(&mut self, id: &str) {
        self.screen_off_since.remove(id);
        self.active_screen_off.remove(id);
        self.late_bad_since.remove(id);
        self.late_good_since.remove(id);
        self.late_screens.remove(id);
        if self.browser_silent_screen.as_deref() == Some(id) {
            self.browser_silent_screen = None;
        }
    }

    /// Compute the single most serious problem according to the exact priority table in `07-PROBLEMS.md`.
    pub fn compute_problem(
        &self,
        state: &State,
        dismissed: &HashSet<ProblemCode>,
        debug_override: Option<&Problem>,
    ) -> Option<Problem> {
        if let Some(p) = debug_override {
            return Some(p.clone());
        }
        let mut candidates: Vec<Problem> = Vec::new();
        if state.role == Role::Main {
            match state.setup.driver {
                DriverStatus::Refused => candidates.push(Problem {
                    code: ProblemCode::DriverRefused,
                    screen: None,
                    data: None,
                }),
                DriverStatus::Missing if state.screens.is_empty() => candidates.push(Problem {
                    code: ProblemCode::DriverMissing,
                    screen: None,
                    data: None,
                }),
                _ => {}
            }
            if !state.setup.can_extend && state.computer.os == OsKind::Linux {
                let mut data = BTreeMap::new();
                if let Some(d) = state.computer.desktop {
                    data.insert("desktop".into(), format!("{d:?}"));
                }
                candidates.push(Problem {
                    code: ProblemCode::DesktopUnsupported,
                    screen: None,
                    data: if data.is_empty() { None } else { Some(data) },
                });
            }
            if self.portal_ask_active {
                candidates.push(Problem {
                    code: ProblemCode::PortalAsk,
                    screen: None,
                    data: None,
                });
            }
            if state.setup.needs_sign_out {
                candidates.push(Problem {
                    code: ProblemCode::SignOut,
                    screen: None,
                    data: None,
                });
            }
            if state.setup.firewall == FirewallStatus::Blocked
                || self.firewall_suspect_screen.is_some()
            {
                candidates.push(Problem {
                    code: ProblemCode::Firewall,
                    screen: self
                        .firewall_suspect_screen
                        .clone()
                        .or_else(|| state.screens.first().map(|s| s.id.clone())),
                    data: None,
                });
            }
            if let Some((id, suggest_bug)) = self.active_screen_off.iter().next() {
                let mut data = BTreeMap::new();
                if *suggest_bug {
                    data.insert("suggestBugReport".into(), "true".into());
                }
                candidates.push(Problem {
                    code: ProblemCode::ScreenOff,
                    screen: Some(id.clone()),
                    data: if data.is_empty() { None } else { Some(data) },
                });
            }
            if let Some(id) = &self.browser_silent_screen {
                candidates.push(Problem {
                    code: ProblemCode::BrowserSilent,
                    screen: Some(id.clone()),
                    data: None,
                });
            }
            if let Some(data) = &self.encoder_slow_data {
                candidates.push(Problem {
                    code: ProblemCode::EncoderSlow,
                    screen: None,
                    data: if data.is_empty() {
                        None
                    } else {
                        Some(data.clone())
                    },
                });
            }
            if let Some(late_s) = state
                .screens
                .iter()
                .find(|s| s.state == ScreenState::Late || self.late_screens.contains(&s.id))
            {
                candidates.push(Problem {
                    code: ProblemCode::Late,
                    screen: Some(late_s.id.clone()),
                    data: None,
                });
            }
        }
        candidates.retain(|p| !dismissed.contains(&p.code));
        candidates.sort_by_key(|p| p.code.rank());
        candidates.into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{Computer, Display, Setup, Wh, Xy};

    fn dummy_state() -> State {
        let mut s = State::new(
            Computer {
                name: "TestPC".into(),
                os: OsKind::Windows,
                desktop: None,
                addresses: vec!["192.168.1.5".into()],
                displays: vec![Display {
                    id: "DISPLAY1".into(),
                    name: "TestPC".into(),
                    px: Wh { w: 1920, h: 1080 },
                    mm: Wh { w: 508, h: 286 },
                    at: Xy { x: 0.0, y: 0.0 },
                    wallpaper: None,
                    main: true,
                }],
            },
            Setup {
                driver: DriverStatus::Ok,
                driver_version: Some("VDD 25.7.23".into()),
                firewall: FirewallStatus::Ok,
                can_extend: true,
                needs_sign_out: false,
            },
            None,
        );
        s.role = Role::Main;
        s
    }

    #[test]
    fn screen_off_triggers_after_2s_and_escalates_on_repeat() {
        let mut h = HealthTracker::new();
        let t0 = Instant::now();
        h.tick_screen_off("s1", true, t0);
        assert!(h.active_screen_off.is_empty());
        h.tick_screen_off("s1", true, t0 + Duration::from_secs(3));
        assert_eq!(h.active_screen_off.get("s1"), Some(&false));

        // Fix it, then break again within 60 s => suggestBugReport = true
        h.mark_screen_off_fixed("s1", t0 + Duration::from_secs(4));
        assert!(h.active_screen_off.is_empty());
        h.tick_screen_off("s1", true, t0 + Duration::from_secs(10));
        h.tick_screen_off("s1", true, t0 + Duration::from_secs(13));
        assert_eq!(h.active_screen_off.get("s1"), Some(&true));
    }

    #[test]
    fn delay_hysteresis_5s_bad_10s_good() {
        let mut h = HealthTracker::new();
        let t0 = Instant::now();
        assert!(!h.tick_delay("s1", 120, 150, t0));
        assert!(!h.tick_delay("s1", 120, 150, t0 + Duration::from_secs(4)));
        assert!(h.tick_delay("s1", 120, 150, t0 + Duration::from_secs(5)));

        // Good for 9s: still late
        assert!(h.tick_delay("s1", 40, 60, t0 + Duration::from_secs(6)));
        assert!(h.tick_delay("s1", 40, 60, t0 + Duration::from_secs(15)));
        // Good for 10s: clears
        assert!(!h.tick_delay("s1", 40, 60, t0 + Duration::from_secs(16)));
    }

    #[test]
    fn encoder_slow_distro_table() {
        let fed = "ID=fedora\nVERSION_ID=42\n";
        let (_, cmd) =
            resolve_encoder_slow_command(fed, GpuVendor::Amd, |c| c == "dnf").unwrap();
        assert_eq!(cmd, "sudo dnf swap mesa-va-drivers mesa-va-drivers-freeworld");

        let (_, cmd) =
            resolve_encoder_slow_command(fed, GpuVendor::Intel, |c| c == "dnf").unwrap();
        assert_eq!(cmd, "sudo dnf install intel-media-driver");

        let ubu = "ID=ubuntu\nID_LIKE=debian\n";
        let (_, cmd) =
            resolve_encoder_slow_command(ubu, GpuVendor::Intel, |c| c == "apt").unwrap();
        assert_eq!(cmd, "sudo apt install intel-media-va-driver-non-free");

        let arch = "ID=arch\n";
        let (_, cmd) =
            resolve_encoder_slow_command(arch, GpuVendor::Intel, |c| c == "pacman").unwrap();
        assert_eq!(cmd, "sudo pacman -S intel-media-driver");

        // Unverified / unavailable package manager => None
        assert!(resolve_encoder_slow_command(fed, GpuVendor::Amd, |_| false).is_none());
        assert!(resolve_encoder_slow_command(ubu, GpuVendor::Amd, |_| true).is_none());
    }

    #[test]
    fn priority_order_matches_spec() {
        let mut h = HealthTracker::new();
        let mut st = dummy_state();
        st.setup.firewall = FirewallStatus::Blocked;
        h.active_screen_off.insert("s1".into(), false);
        h.browser_silent_screen = Some("s2".into());
        h.encoder_slow_data = Some(BTreeMap::new());
        // Firewall ranks above ScreenOff, BrowserSilent, EncoderSlow
        let p = h.compute_problem(&st, &HashSet::new(), None).unwrap();
        assert_eq!(p.code, ProblemCode::Firewall);

        // Dismiss firewall => ScreenOff is next
        let mut dis = HashSet::new();
        dis.insert(ProblemCode::Firewall);
        let p = h.compute_problem(&st, &dis, None).unwrap();
        assert_eq!(p.code, ProblemCode::ScreenOff);

        // Dismiss ScreenOff => BrowserSilent is next
        dis.insert(ProblemCode::ScreenOff);
        let p = h.compute_problem(&st, &dis, None).unwrap();
        assert_eq!(p.code, ProblemCode::BrowserSilent);
    }

    #[test]
    fn plasma_version_detection() {
        assert_eq!(parse_plasma_version("kwin 6.7.4"), Some((6, 7)));
        assert!(plasma_needs_sign_out((6, 7)));
        assert!(!plasma_needs_sign_out((6, 8)));
        assert!(!plasma_needs_sign_out((7, 0)));
    }
}
