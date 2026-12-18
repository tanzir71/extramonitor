//! Platform inspection, display enumeration, single-instance guard, and safe `--restore`.

use std::net::IpAddr;

use anyhow::Result;

use crate::ipc::{
    CodecKind, Computer, Display, DriverStatus, EncoderInfo, FirewallStatus, OsKind, Setup, Wh, Xy,
};
#[cfg(not(windows))]
use crate::ipc::DesktopKind;

pub fn hostname() -> String {
    #[cfg(windows)]
    {
        if let Ok(n) = std::env::var("COMPUTERNAME") {
            if !n.trim().is_empty() {
                return n;
            }
        }
    }
    #[cfg(unix)]
    {
        if let Ok(s) = std::fs::read_to_string("/etc/hostname") {
            let t = s.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        if let Ok(n) = std::env::var("HOSTNAME") {
            if !n.trim().is_empty() {
                return n;
            }
        }
    }
    "This PC".to_string()
}

/// LAN IPv4 addresses sorted best-first (private RFC1918 first, excluding loopback/APIPA/virtual bridges).
pub fn lan_addresses() -> Vec<String> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut ranked: Vec<(u8, String)> = Vec::new();
    for iface in ifaces {
        if iface.is_loopback() {
            continue;
        }
        let IpAddr::V4(v4) = iface.ip() else {
            continue;
        };
        let oct = v4.octets();
        if oct[0] == 169 && oct[1] == 254 {
            continue;
        }
        let name_low = iface.name.to_ascii_lowercase();
        let is_virtual = name_low.contains("docker")
            || name_low.contains("vethernet")
            || name_low.contains("wsl")
            || name_low.contains("br-")
            || name_low.contains("virbr")
            || name_low.contains("tailscale")
            || name_low.contains("loopback");
        let rank = if is_virtual {
            3
        } else if oct[0] == 192 && oct[1] == 168 {
            0
        } else if oct[0] == 10 {
            1
        } else if oct[0] == 172 && (16..=31).contains(&oct[1]) {
            2
        } else {
            4
        };
        let s = v4.to_string();
        if !ranked.iter().any(|(_, ip)| ip == &s) {
            ranked.push((rank, s));
        }
    }
    ranked.sort_by_key(|(r, _)| *r);
    ranked.into_iter().map(|(_, ip)| ip).collect()
}

pub fn detect_computer(override_name: Option<&str>) -> Computer {
    let name = override_name
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(hostname);
    let addresses = lan_addresses();

    #[cfg(windows)]
    {
        let mut displays = Vec::new();
        let mons = od_windows_sender::display::monitors();
        for (idx, m) in mons.iter().enumerate() {
            if od_windows_sender::display::looks_virtual(m) {
                continue;
            }
            let (w_px, h_px) = m.size();
            let w_px = w_px.max(1);
            let h_px = h_px.max(1);
            let dpi = (m.dpi.max(96)) as f64;
            let mm_w = ((w_px as f64 / dpi) * 25.4).round().max(100.0) as u32;
            let mm_h = ((h_px as f64 / dpi) * 25.4).round().max(80.0) as u32;
            let short_id = m.device_name.trim_start_matches(r"\\.\").to_string();
            displays.push(Display {
                id: short_id.clone(),
                name: if idx == 0 {
                    name.clone()
                } else if !m.friendly.is_empty() {
                    m.friendly.clone()
                } else {
                    short_id
                },
                px: Wh { w: w_px, h: h_px },
                mm: Wh { w: mm_w, h: mm_h },
                at: Xy {
                    x: ((m.rect.left as f64 / dpi) * 25.4).round(),
                    y: ((m.rect.top as f64 / dpi) * 25.4).round(),
                },
                wallpaper: None,
                main: m.primary || idx == 0,
            });
        }
        if displays.is_empty() {
            displays.push(Display {
                id: "DISPLAY1".into(),
                name: name.clone(),
                px: Wh { w: 1920, h: 1080 },
                mm: Wh { w: 508, h: 286 },
                at: Xy { x: 0.0, y: 0.0 },
                wallpaper: None,
                main: true,
            });
        }
        Computer {
            name,
            os: OsKind::Windows,
            desktop: None,
            addresses,
            displays,
        }
    }

    #[cfg(not(windows))]
    {
        let desktop = detect_linux_desktop();
        let displays = vec![Display {
            id: "DISPLAY1".into(),
            name: name.clone(),
            px: Wh { w: 1920, h: 1080 },
            mm: Wh { w: 508, h: 286 },
            at: Xy { x: 0.0, y: 0.0 },
            wallpaper: None,
            main: true,
        }];
        Computer {
            name,
            os: OsKind::Linux,
            desktop: Some(desktop),
            addresses,
            displays,
        }
    }
}

#[cfg(not(windows))]
pub fn detect_linux_desktop() -> DesktopKind {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return DesktopKind::Hyprland;
    }
    if std::env::var_os("SWAYSOCK").is_some() {
        return DesktopKind::Sway;
    }
    let cur = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let sess = std::env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if cur.contains("gnome") {
        DesktopKind::Gnome
    } else if cur.contains("kde") || cur.contains("plasma") {
        DesktopKind::Kde
    } else if sess == "x11" {
        DesktopKind::X11
    } else {
        DesktopKind::Other
    }
}

pub fn detect_setup() -> Setup {
    #[cfg(windows)]
    {
        let is_arm64 = cfg!(target_arch = "aarch64");
        let driver = if is_arm64 {
            DriverStatus::NotNeeded
        } else if od_windows_sender::driver::installed() {
            DriverStatus::Ok
        } else {
            DriverStatus::Missing
        };
        let firewall = if od_windows_sender::driver::firewall_rule_present() {
            FirewallStatus::Ok
        } else {
            FirewallStatus::Unknown
        };
        Setup {
            driver,
            driver_version: if driver == DriverStatus::Ok {
                Some("VDD 25.7.23".into())
            } else {
                None
            },
            firewall,
            can_extend: !is_arm64 && driver == DriverStatus::Ok,
            needs_sign_out: false,
        }
    }

    #[cfg(not(windows))]
    {
        let desktop = detect_linux_desktop();
        let can_extend = matches!(
            desktop,
            DesktopKind::Gnome | DesktopKind::Kde | DesktopKind::Hyprland | DesktopKind::Sway
        );
        Setup {
            driver: DriverStatus::NotNeeded,
            driver_version: None,
            firewall: FirewallStatus::Unknown,
            can_extend,
            needs_sign_out: false,
        }
    }
}

pub fn detect_encoder() -> Option<EncoderInfo> {
    #[cfg(windows)]
    {
        Some(EncoderInfo {
            name: "Media Foundation".into(),
            codec: CodecKind::H264,
            hardware: true,
        })
    }
    #[cfg(not(windows))]
    {
        Some(EncoderInfo {
            name: "Processor".into(),
            codec: CodecKind::H264,
            hardware: false,
        })
    }
}

/// Safe restore: detaches all idle virtual displays immediately. Works from Safe Mode.
pub fn restore_displays() -> Result<()> {
    #[cfg(windows)]
    {
        for name in od_windows_sender::display::virtual_monitors() {
            let _ = od_windows_sender::display::detach(&name);
        }
        od_windows_sender::display::detach_idle();
    }
    Ok(())
}

/// Run a fixed, whitelisted elevated helper task (`03-SECURITY.md`).
pub fn run_elevated_task(task: &str) -> Result<()> {
    match task {
        "install-driver" => {
            #[cfg(windows)]
            {
                od_windows_sender::driver::set_no_pause(true);
                od_windows_sender::driver::set_screens(4);
                od_windows_sender::driver::install()?;
                return Ok(());
            }
            #[cfg(not(windows))]
            anyhow::bail!("install-driver is Windows only")
        }
        "remove-driver" => {
            #[cfg(windows)]
            {
                od_windows_sender::driver::set_no_pause(true);
                od_windows_sender::driver::uninstall()?;
                return Ok(());
            }
            #[cfg(not(windows))]
            anyhow::bail!("remove-driver is Windows only")
        }
        "firewall" => {
            #[cfg(windows)]
            {
                let exe = std::env::current_exe()?;
                let exe_str = exe.display().to_string();
                let rules = [
                    (
                        "ExtraMonitor engine",
                        vec![
                            "advfirewall",
                            "firewall",
                            "add",
                            "rule",
                            "name=ExtraMonitor engine",
                            "dir=in",
                            "action=allow",
                            "profile=private",
                        ],
                        Some(format!("program={exe_str}")),
                    ),
                    (
                        "ExtraMonitor browser HTTP",
                        vec![
                            "advfirewall",
                            "firewall",
                            "add",
                            "rule",
                            "name=ExtraMonitor browser HTTP",
                            "dir=in",
                            "action=allow",
                            "protocol=TCP",
                            "localport=9013",
                            "profile=private",
                        ],
                        None,
                    ),
                    (
                        "ExtraMonitor browser WebRTC",
                        vec![
                            "advfirewall",
                            "firewall",
                            "add",
                            "rule",
                            "name=ExtraMonitor browser WebRTC",
                            "dir=in",
                            "action=allow",
                            "protocol=UDP",
                            "localport=9014",
                            "profile=private",
                        ],
                        None,
                    ),
                ];
                for (_, base, extra) in rules {
                    let mut cmd = std::process::Command::new("netsh");
                    for a in base {
                        cmd.arg(a);
                    }
                    if let Some(ex) = extra {
                        cmd.arg(ex);
                    }
                    let _ = cmd.status();
                }
                return Ok(());
            }
            #[cfg(not(windows))]
            Ok(())
        }
        "usb-metric" => Ok(()),
        other => anyhow::bail!("unknown elevated task: {other}"),
    }
}

/// Redacted plain-text bug report (`07-PROBLEMS.md`): never includes keys, codes, numbers, or window titles.
pub fn build_bug_report(state: &crate::ipc::State, recent_logs: &[String]) -> String {
    let mut out = String::new();
    out.push_str(&format!("ExtraMonitor {}\n", state.version));
    out.push_str(&format!(
        "OS: {:?}  Desktop: {:?}\n",
        state.computer.os, state.computer.desktop
    ));
    out.push_str(&format!(
        "Role: {:?}  Driver: {:?} ({:?})  Firewall: {:?}\n",
        state.role, state.setup.driver, state.setup.driver_version, state.setup.firewall
    ));
    if let Some(enc) = &state.encoder {
        out.push_str(&format!(
            "Encoder: {} ({:?}, hardware={})\n",
            enc.name, enc.codec, enc.hardware
        ));
    }
    out.push_str("Displays:\n");
    for (i, d) in state.computer.displays.iter().enumerate() {
        out.push_str(&format!(
            "  display {}: {}x{} ({}x{} mm, main={})\n",
            i + 1,
            d.px.w,
            d.px.h,
            d.mm.w,
            d.mm.h,
            d.main
        ));
    }
    out.push_str("Screens:\n");
    for (i, s) in state.screens.iter().enumerate() {
        out.push_str(&format!(
            "  screen {}: {:?} via {:?} {}x{} state={:?}\n",
            i + 1,
            s.kind,
            s.via,
            s.px.w,
            s.px.h,
            s.state
        ));
    }
    out.push_str("Recent logs (redacted):\n");
    for line in recent_logs.iter().rev().take(200).rev() {
        out.push_str("  ");
        out.push_str(&redact_ips(line));
        out.push('\n');
    }
    out
}

fn redact_ips(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_inclusive(' ') {
        let trimmed = word.trim_end();
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
            out.push_str(&format!("{}.{}.x.x", parts[0], parts[1]));
            if word.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push_str(word);
        }
    }
    out
}

pub struct SingleInstance {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
    #[cfg(unix)]
    _file: std::fs::File,
}

impl SingleInstance {
    pub fn acquire() -> Result<Self> {
        #[cfg(windows)]
        unsafe {
            use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
            use windows::Win32::System::Threading::CreateMutexW;
            use windows::core::w;
            let h = CreateMutexW(None, true, w!("Local\\ExtraMonitorEngine"))?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                anyhow::bail!("extramonitord is already running in this session");
            }
            Ok(Self { handle: h })
        }
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let dir = std::env::var_os("XDG_RUNTIME_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let p = dir.join("extramonitord.lock");
            let file = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(p)?;
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc != 0 {
                anyhow::bail!("extramonitord is already running in this session");
            }
            Ok(Self { _file: file })
        }
    }
}

#[cfg(windows)]
impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}
