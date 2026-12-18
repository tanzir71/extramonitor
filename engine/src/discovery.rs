//! Automatic same-Wi-Fi mDNS/DNS-SD discovery & advertisement (`_extramonitor._tcp` + `_opensidecar._tcp`).
//!
//! As soon as ExtraMonitor opens on more than one device on the same Wi-Fi network,
//! each device advertises itself and browses for peers so available devices appear
//! immediately with zero IP typing.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::sync::{broadcast, Mutex, RwLock};
use tracing::{debug, info, warn};

use crate::ipc::{Nearby, Role, ScreenKind, State};

pub const EXTRAMONITOR_SERVICE: &str = "_extramonitor._tcp.local.";
pub const OPENDISPLAY_SERVICE: &str = "_opensidecar._tcp.local.";

#[derive(Debug, Clone)]
pub struct DiscoveredPeer {
    pub id: String,
    pub fullname: String,
    pub name: String,
    pub kind: ScreenKind,
    pub os: Option<String>,
    pub role: Role,
    pub secure: bool,
    pub address: String, // "ip:port"
    pub print: Option<String>,
}

pub struct DiscoveryHandle {
    daemon: Option<ServiceDaemon>,
    self_id: String,
    self_print: String,
    registered_fullname: Mutex<Option<String>>,
    pub peers: Arc<Mutex<HashMap<String, DiscoveredPeer>>>,
}

impl DiscoveryHandle {
    pub fn start(
        self_id: String,
        self_print: String,
        initial_name: String,
        initial_role: Role,
        state: Arc<RwLock<State>>,
        notify: broadcast::Sender<()>,
    ) -> Arc<Self> {
        let peers = Arc::new(Mutex::new(HashMap::new()));
        let daemon = match ServiceDaemon::new() {
            Ok(d) => Some(d),
            Err(e) => {
                warn!("mDNS discovery daemon unavailable: {e}");
                None
            }
        };

        let handle = Arc::new(Self {
            daemon,
            self_id: self_id.clone(),
            self_print,
            registered_fullname: Mutex::new(None),
            peers: peers.clone(),
        });

        // Advertise this computer right away
        let h_adv = handle.clone();
        tokio::spawn(async move {
            h_adv.advertise(&initial_name, initial_role).await;
        });

        // Browse both ExtraMonitor and OpenDisplay services on the local Wi-Fi
        if let Some(d) = &handle.daemon {
            for service_type in [EXTRAMONITOR_SERVICE, OPENDISPLAY_SERVICE] {
                match d.browse(service_type) {
                    Ok(rx) => {
                        let peers_c = peers.clone();
                        let state_c = state.clone();
                        let notify_c = notify.clone();
                        let self_id_c = self_id.clone();
                        let is_xm = service_type == EXTRAMONITOR_SERVICE;
                        std::thread::spawn(move || {
                            let rt = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build();
                            let Ok(rt) = rt else { return };
                            while let Ok(ev) = rx.recv() {
                                match ev {
                                    ServiceEvent::ServiceResolved(info) => {
                                        if let Some(peer) =
                                            parse_resolved(&info, is_xm, &self_id_c)
                                        {
                                            rt.block_on(async {
                                                {
                                                    let mut g = peers_c.lock().await;
                                                    g.insert(peer.id.clone(), peer);
                                                }
                                                sync_nearby_into_state(&peers_c, &state_c).await;
                                                let _ = notify_c.send(());
                                            });
                                        }
                                    }
                                    ServiceEvent::ServiceRemoved(_, fullname) => {
                                        rt.block_on(async {
                                            let removed = {
                                                let mut g = peers_c.lock().await;
                                                let before = g.len();
                                                g.retain(|_, p| p.fullname != fullname);
                                                g.len() != before
                                            };
                                            if removed {
                                                sync_nearby_into_state(&peers_c, &state_c).await;
                                                let _ = notify_c.send(());
                                            }
                                        });
                                    }
                                    _ => {}
                                }
                            }
                        });
                    }
                    Err(e) => warn!("mDNS browse failed for {service_type}: {e}"),
                }
            }
        }

        handle
    }

    /// Re-register our mDNS advertisement (on startup, rename, or role change).
    pub async fn advertise(&self, name: &str, role: Role) {
        let Some(daemon) = &self.daemon else { return };
        if let Some(prev) = self.registered_fullname.lock().await.take() {
            let _ = daemon.unregister(&prev);
        }
        let port: u16 = if role == Role::Extra { 9000 } else { 9012 };
        let role_str = match role {
            Role::Main => "main",
            Role::Extra => "extra",
            Role::Unset => "unset",
        };
        let os_str = if cfg!(windows) { "Windows" } else { "Linux" };
        let instance = sanitize_instance_name(&format!("{name}-{}", &self.self_id[..self.self_id.len().min(6)]));
        let host = format!("{}.local.", sanitize_host_label(&crate::platform::hostname()));
        let props = [
            ("id", self.self_id.as_str()),
            ("name", name),
            ("os", os_str),
            ("role", role_str),
            ("kind", "laptop"),
            ("print", self.self_print.as_str()),
            ("v", "1"),
        ];
        match ServiceInfo::new(EXTRAMONITOR_SERVICE, &instance, &host, (), port, &props[..]) {
            Ok(info) => {
                let info = info.enable_addr_auto();
                let fullname = info.get_fullname().to_string();
                match daemon.register(info) {
                    Ok(()) => {
                        info!("advertising on Wi-Fi via mDNS: {name} ({role_str}, port {port})");
                        *self.registered_fullname.lock().await = Some(fullname);
                    }
                    Err(e) => debug!("mDNS register failed: {e}"),
                }
            }
            Err(e) => debug!("mDNS ServiceInfo error: {e}"),
        }
    }

    pub async fn refresh_nearby_view(&self, state: &Arc<RwLock<State>>) {
        sync_nearby_into_state(&self.peers, state).await;
    }

    pub async fn lookup(&self, id: &str) -> Option<DiscoveredPeer> {
        self.peers.lock().await.get(id).cloned()
    }
}

fn sanitize_instance_name(s: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ' ' || *c == '_')
        .take(48)
        .collect();
    if clean.trim().is_empty() {
        "ExtraMonitor".into()
    } else {
        clean.trim().to_string()
    }
}

fn sanitize_host_label(s: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(40)
        .collect();
    if clean.is_empty() {
        "extramonitor".into()
    } else {
        clean.to_ascii_lowercase()
    }
}

fn parse_resolved(info: &mdns_sd::ResolvedService, is_xm: bool, self_id: &str) -> Option<DiscoveredPeer> {
    let txt_val = |k: &str| -> Option<String> {
        info.get_property_val_str(k)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let id = txt_val("id").unwrap_or_else(|| info.get_fullname().to_string());
    if id == self_id {
        return None;
    }
    // Prefer a private IPv4 address on the LAN
    let mut best_ip: Option<IpAddr> = None;
    for scoped in info.get_addresses() {
        let ip = scoped.to_ip_addr();
        if ip.is_loopback() {
            continue;
        }
        if let IpAddr::V4(v4) = ip {
            let oct = v4.octets();
            if oct[0] == 169 && oct[1] == 254 {
                continue;
            }
            best_ip = Some(ip);
            break;
        } else if best_ip.is_none() {
            best_ip = Some(ip);
        }
    }
    let ip = best_ip?;
    let port = info.get_port();
    let address = match ip {
        IpAddr::V4(v4) => format!("{v4}:{port}"),
        IpAddr::V6(v6) => format!("[{v6}]:{port}"),
    };

    let raw_instance = info
        .get_fullname()
        .split('.')
        .next()
        .unwrap_or("ExtraMonitor")
        .to_string();
    let name = txt_val("name").unwrap_or(raw_instance);
    let os = txt_val("os").or_else(|| (!is_xm).then(|| "OpenDisplay".into()));
    let kind = match txt_val("kind")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "phone" => ScreenKind::Phone,
        "laptop" | "pc" | "desktop" => ScreenKind::Laptop,
        _ => ScreenKind::Tablet,
    };
    let role = match txt_val("role")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "main" => Role::Main,
        "extra" => Role::Extra,
        _ => {
            if is_xm {
                Role::Unset
            } else {
                Role::Extra
            }
        }
    };
    let print = txt_val("print");

    Some(DiscoveredPeer {
        id,
        fullname: info.get_fullname().to_string(),
        name,
        kind,
        os,
        role,
        secure: is_xm,
        address,
        print,
    })
}

/// Filter discovered Wi-Fi peers for the current role and publish them into `state.nearby`.
pub fn filter_nearby_for_role(peers: &[DiscoveredPeer], my_role: Role) -> Vec<Nearby> {
    let mut out: Vec<Nearby> = peers
        .iter()
        .filter(|p| match my_role {
            // Extra screen wants to see Main (or not-yet-chosen) computers on Wi-Fi
            Role::Extra => matches!(p.role, Role::Main | Role::Unset),
            // Main computer (or Unset) sees all other ExtraMonitor/OpenDisplay devices on Wi-Fi
            Role::Main | Role::Unset => true,
        })
        .map(|p| Nearby {
            id: p.id.clone(),
            name: p.name.clone(),
            kind: p.kind,
            os: p.os.clone(),
            secure: p.secure,
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

async fn sync_nearby_into_state(
    peers: &Arc<Mutex<HashMap<String, DiscoveredPeer>>>,
    state: &Arc<RwLock<State>>,
) {
    let list: Vec<DiscoveredPeer> = peers.lock().await.values().cloned().collect();
    let mut st = state.write().await;
    let role = st.role;
    // Exclude screens that are already actively joined so nearby shows actionable devices
    let joined_ids: std::collections::HashSet<String> = st
        .screens
        .iter()
        .filter(|s| s.state == crate::ipc::ScreenState::Joined)
        .map(|s| s.id.clone())
        .collect();
    let filtered: Vec<DiscoveredPeer> = list
        .into_iter()
        .filter(|p| !joined_ids.contains(&p.id))
        .collect();
    st.nearby = filter_nearby_for_role(&filtered, role);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_nearby_peers_by_role_and_sorts_by_name() {
        let peers = vec![
            DiscoveredPeer {
                id: "1".into(),
                fullname: "b._extramonitor._tcp.local.".into(),
                name: "Studio PC".into(),
                kind: ScreenKind::Laptop,
                os: Some("Windows".into()),
                role: Role::Main,
                secure: true,
                address: "192.168.1.10:9012".into(),
                print: None,
            },
            DiscoveredPeer {
                id: "2".into(),
                fullname: "a._extramonitor._tcp.local.".into(),
                name: "Galaxy Tab S9".into(),
                kind: ScreenKind::Tablet,
                os: Some("Android".into()),
                role: Role::Extra,
                secure: true,
                address: "192.168.1.25:9000".into(),
                print: None,
            },
        ];
        // Extra screen sees Main PCs only
        let for_extra = filter_nearby_for_role(&peers, Role::Extra);
        assert_eq!(for_extra.len(), 1);
        assert_eq!(for_extra[0].name, "Studio PC");

        // Main computer sees all nearby Wi-Fi devices, sorted alphabetically
        let for_main = filter_nearby_for_role(&peers, Role::Main);
        assert_eq!(for_main.len(), 2);
        assert_eq!(for_main[0].name, "Galaxy Tab S9");
        assert_eq!(for_main[1].name, "Studio PC");
    }
}
