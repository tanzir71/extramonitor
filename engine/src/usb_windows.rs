//! Windows USB cable support (`04-ENGINE.md` lines 39-44 & `08-MILESTONES.md` Milestone 9):
//! 1. USB tethering (RNDIS / NCM): detect a new USB network interface belonging to the tablet,
//!    dial its gateway address, and if Windows routes default internet traffic through it,
//!    offer a one-time elevated metric raise ("Keep using this computer's own internet?").
//! 2. Existing `adb` if already installed and allowed (NEVER install adb).

use std::net::Ipv4Addr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbTetherLink {
    pub interface_name: String,
    pub local_ip: Ipv4Addr,
    pub gateway_ip: Ipv4Addr,
    pub dial_target: String,
}

/// Heuristic match for Windows RNDIS / USB NCM / Android USB tethering network interfaces.
pub fn is_usb_tether_interface(name_or_desc: &str, ip: Ipv4Addr) -> bool {
    let low = name_or_desc.to_ascii_lowercase();
    let desc_match = low.contains("rndis")
        || low.contains("remote ndis")
        || low.contains("usb ncm")
        || low.contains("usb ethernet")
        || low.contains("android")
        || low.contains("tethering");
    let oct = ip.octets();
    // Android USB tethering conventionally assigns 192.168.42.x or 172.16-31 / 192.168.x with RNDIS/NCM
    let android_tether_subnet = oct[0] == 192 && oct[1] == 168 && oct[2] == 42;
    desc_match || android_tether_subnet
}

/// Infer the Android USB tethering gateway IP from the local adapter IP when no explicit route is known.
/// Android's `TetheringManager` uses `.129` on `192.168.42.0/24` and `.1` or `.129` on newer NCM subnets.
pub fn infer_tether_gateway(local_ip: Ipv4Addr) -> Ipv4Addr {
    let oct = local_ip.octets();
    if oct[0] == 192 && oct[1] == 168 && oct[2] == 42 {
        Ipv4Addr::new(192, 168, 42, 129)
    } else if oct[3] == 1 {
        Ipv4Addr::new(oct[0], oct[1], oct[2], 129)
    } else {
        Ipv4Addr::new(oct[0], oct[1], oct[2], 1)
    }
}

/// Detect active USB tethering links on this machine.
pub fn detect_usb_tether_links(port: u16) -> Vec<UsbTetherLink> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for iface in ifaces {
        if iface.is_loopback() {
            continue;
        }
        let std::net::IpAddr::V4(v4) = iface.ip() else {
            continue;
        };
        if is_usb_tether_interface(&iface.name, v4) {
            let gw = query_gateway_for_ip(v4).unwrap_or_else(|| infer_tether_gateway(v4));
            out.push(UsbTetherLink {
                interface_name: iface.name,
                local_ip: v4,
                gateway_ip: gw,
                dial_target: format!("{gw}:{port}"),
            });
        }
    }
    out
}

#[cfg(windows)]
fn query_gateway_for_ip(local_ip: Ipv4Addr) -> Option<Ipv4Addr> {
    // Parse `route print -4` for the interface's default gateway without spawning PowerShell
    let out = std::process::Command::new("route")
        .args(["print", "-4"])
        .output()
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let ip_str = local_ip.to_string();
    for line in txt.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        // Format: NetworkDestination Netmask Gateway Interface Metric
        if cols.len() >= 5 && cols[0] == "0.0.0.0" && cols[3] == ip_str {
            if let Ok(gw) = cols[2].parse::<Ipv4Addr>() {
                return Some(gw);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn query_gateway_for_ip(_local_ip: Ipv4Addr) -> Option<Ipv4Addr> {
    None
}

/// Raise the IPv4 interface metric of any detected USB tethering adapter so Windows keeps
/// routing internet traffic over Wi-Fi/Ethernet (`04-ENGINE.md`: "Keep using this computer's own internet?").
pub fn elevate_usb_tether_metrics() -> anyhow::Result<usize> {
    let links = detect_usb_tether_links(9012);
    let mut updated = 0usize;
    #[cfg(windows)]
    {
        for link in &links {
            let status = std::process::Command::new("netsh")
                .args([
                    "interface",
                    "ipv4",
                    "set",
                    "interface",
                    &link.interface_name,
                    "metric=500",
                ])
                .status();
            if status.map(|s| s.success()).unwrap_or(false) {
                updated += 1;
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = links;
    }
    Ok(updated)
}

/// Check if an existing `adb` binary is already installed on PATH (never installs adb, `04-ENGINE.md`).
pub fn existing_adb_available() -> bool {
    let cmd = if cfg!(windows) { "adb.exe" } else { "adb" };
    std::process::Command::new(cmd)
        .arg("version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_rndis_ncm_and_android_tether_subnets() {
        assert!(is_usb_tether_interface(
            "Remote NDIS based Internet Sharing Device",
            Ipv4Addr::new(192, 168, 137, 42)
        ));
        assert!(is_usb_tether_interface(
            "USB NCM Host Device",
            Ipv4Addr::new(172, 20, 10, 2)
        ));
        assert!(is_usb_tether_interface(
            "Ethernet 3",
            Ipv4Addr::new(192, 168, 42, 77)
        ));
        assert!(!is_usb_tether_interface(
            "Wi-Fi",
            Ipv4Addr::new(192, 168, 68, 108)
        ));
    }

    #[test]
    fn infers_gateway_for_tether_subnets() {
        assert_eq!(
            infer_tether_gateway(Ipv4Addr::new(192, 168, 42, 77)),
            Ipv4Addr::new(192, 168, 42, 129)
        );
        assert_eq!(
            infer_tether_gateway(Ipv4Addr::new(172, 20, 10, 5)),
            Ipv4Addr::new(172, 20, 10, 1)
        );
    }
}
