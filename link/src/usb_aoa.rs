//! Android Open Accessory (AOA) USB host transport for Linux (`04-ENGINE.md`, `PROTOCOL.md` §2.3).
//!
//! Ported from OpenDisplay's `Mac/USBAccessory.swift` to Rust + `nusb`:
//! - NEVER sends AOA vendor control requests to any USB device that does not expose an
//!   adb (`FF/42/01`) or MTP (`06/01/01` or `FF/FF/00`) interface (prevents taking down dock NICs).
//! - Appends a zero-length packet (ZLP) whenever a bulk OUT write is an exact multiple of the
//!   endpoint's max packet size.
//! - Resets the USB device on session end so Android returns to normal USB mode.
//! - Runs TLS 1.3 (`crate::tls`) over the bulk pipe identically to Wi-Fi.

pub const GOOGLE_VENDOR_ID: u16 = 0x18D1;
/// 0x2D00 = accessory only; 0x2D01 = accessory + adb.
pub const ACCESSORY_PIDS: [u16; 2] = [0x2D00, 0x2D01];

/// AOA vendor control request codes (`PROTOCOL.md` §2.3).
pub const AOA_GET_PROTOCOL: u8 = 51;
pub const AOA_SEND_STRING: u8 = 52;
pub const AOA_START: u8 = 53;

/// ExtraMonitor AOA identity strings (index 0..=5), matching `Android/.../accessory_filter.xml`.
pub const AOA_IDENTITY: [&str; 6] = [
    "ExtraMonitor",
    "ExtraMonitor Screen",
    "Second display over USB",
    "1",
    "https://tanzir71.github.io/extramonitor/",
    "1",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbInterfaceTriple {
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
}

/// Strictly check whether a USB device exposes an adb (`FF/42/01`) or MTP (`06/01/01` or `FF/FF/00`)
/// interface before sending AOA control requests (`04-ENGINE.md` line 29).
pub fn is_safe_aoa_candidate(interfaces: &[UsbInterfaceTriple]) -> bool {
    interfaces.iter().any(|i| {
        // adb: FF/42/01
        (i.class == 0xFF && i.subclass == 0x42 && i.protocol == 0x01)
            // MTP (still image): 06/01/01
            || (i.class == 0x06 && i.subclass == 0x01 && i.protocol == 0x01)
            // MTP (vendor-specific): FF/FF/00
            || (i.class == 0xFF && i.subclass == 0xFF && i.protocol == 0x00)
    })
}

pub fn is_accessory_id(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == GOOGLE_VENDOR_ID && ACCESSORY_PIDS.contains(&product_id)
}

/// Returns `true` when a bulk OUT transfer of `len` bytes must be followed by a Zero-Length Packet (ZLP)
/// so Android's 16 KB OUT gadget request flushes immediately (`PROTOCOL.md` §2.3).
pub fn needs_zlp(len: usize, max_packet_size: usize) -> bool {
    max_packet_size > 0 && len > 0 && len % max_packet_size == 0
}

/// Null-terminated byte payload for `AOA_SEND_STRING`.
pub fn aoa_string_bytes(idx: usize) -> Option<Vec<u8>> {
    AOA_IDENTITY.get(idx).map(|s| {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    })
}

#[cfg(target_os = "linux")]
pub mod linux {
    use super::*;
    use anyhow::{Context, Result, bail};
    use nusb::transfer::{ControlIn, ControlOut, ControlType, Recipient, RequestBuffer};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[derive(Debug, Clone)]
    pub struct AttachedAndroid {
        pub serial: String,
        pub vendor_id: u16,
        pub product_id: u16,
        pub is_accessory: bool,
    }

    /// Enumerate USB devices that are either already in AOA mode or safely expose adb/MTP.
    pub fn list_android_devices() -> Vec<AttachedAndroid> {
        let Ok(devs) = nusb::list_devices() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for d in devs {
            let vid = d.vendor_id();
            let pid = d.product_id();
            let is_acc = is_accessory_id(vid, pid);
            let triples: Vec<UsbInterfaceTriple> = d
                .interfaces()
                .map(|i| UsbInterfaceTriple {
                    class: i.class(),
                    subclass: i.subclass(),
                    protocol: i.protocol(),
                })
                .collect();
            if is_acc || is_safe_aoa_candidate(&triples) {
                let serial = d.serial_number().unwrap_or("unknown").to_string();
                out.push(AttachedAndroid {
                    serial,
                    vendor_id: vid,
                    product_id: pid,
                    is_accessory: is_acc,
                });
            }
        }
        out
    }

    /// Perform the AOA control handshake (GET_PROTOCOL -> SEND_STRING 0..5 -> START) on a safe Android device.
    pub fn switch_to_accessory(serial: &str) -> Result<()> {
        let info = nusb::list_devices()?
            .find(|d| d.serial_number() == Some(serial))
            .context("Android USB device not found")?;
        if is_accessory_id(info.vendor_id(), info.product_id()) {
            return Ok(());
        }
        let triples: Vec<UsbInterfaceTriple> = info
            .interfaces()
            .map(|i| UsbInterfaceTriple {
                class: i.class(),
                subclass: i.subclass(),
                protocol: i.protocol(),
            })
            .collect();
        if !is_safe_aoa_candidate(&triples) {
            bail!("refusing AOA handshake on USB device without adb or MTP interface");
        }
        let dev = info.open().context("open USB device (check udev rule)")?;

        // 1. GET_PROTOCOL
        let proto = futures_lite_block_on(dev.control_in(ControlIn {
            control_type: ControlType::Vendor,
            recipient: Recipient::Device,
            request: AOA_GET_PROTOCOL,
            value: 0,
            index: 0,
            length: 2,
        }))
        .into_result()
        .context("AOA GET_PROTOCOL")?;
        let version = if proto.len() >= 2 {
            u16::from_le_bytes([proto[0], proto[1]])
        } else {
            0
        };
        if version == 0 {
            bail!("device does not support Android Open Accessory");
        }

        // 2. SEND_STRING 0..5
        for idx in 0..AOA_IDENTITY.len() {
            let payload = aoa_string_bytes(idx).unwrap();
            futures_lite_block_on(dev.control_out(ControlOut {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request: AOA_SEND_STRING,
                value: 0,
                index: idx as u16,
                data: &payload,
            }))
            .into_result()
            .with_context(|| format!("AOA SEND_STRING {idx}"))?;
        }

        // 3. START
        futures_lite_block_on(dev.control_out(ControlOut {
            control_type: ControlType::Vendor,
            recipient: Recipient::Device,
            request: AOA_START,
            value: 0,
            index: 0,
            data: &[],
        }))
        .into_result()
        .context("AOA START")?;
        Ok(())
    }

    /// Open an accessory-mode device (`18d1:2d00` or `2d01`) and pump its bulk IN/OUT endpoints
    /// to a local loopback TCP listener (so TLS 1.3 runs inside identically to Wi-Fi).
    /// Resets the USB device when the relay closes.
    pub async fn start_accessory_relay(serial: String) -> Result<std::net::SocketAddr> {
        let info = nusb::list_devices()?
            .find(|d| {
                d.serial_number() == Some(serial.as_str())
                    && is_accessory_id(d.vendor_id(), d.product_id())
            })
            .context("accessory device not attached")?;
        let dev = info.open().context("open AOA accessory device")?;

        // Find bulk IN and OUT endpoints on interface 0
        let cfg = dev.active_configuration().context("active USB config")?;
        let mut ep_in = None;
        let mut ep_out = None;
        let mut max_pkt: usize = 512;
        if let Some(iface_group) = cfg.interfaces().next() {
            if let Some(alt) = iface_group.alt_settings().next() {
                for ep in alt.endpoints() {
                    if ep.transfer_type() == nusb::transfer::EndpointType::Bulk {
                        match ep.direction() {
                            nusb::transfer::Direction::In => ep_in = Some(ep.address()),
                            nusb::transfer::Direction::Out => {
                                ep_out = Some(ep.address());
                                max_pkt = ep.max_packet_size().max(64);
                            }
                        }
                    }
                }
            }
        }
        let ep_in = ep_in.context("no bulk IN endpoint on AOA interface")?;
        let ep_out = ep_out.context("no bulk OUT endpoint on AOA interface")?;
        let iface = dev.claim_interface(0).context("claim AOA interface 0")?;

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;

        tokio::spawn(async move {
            if let Ok((stream, _)) =
                tokio::time::timeout(Duration::from_secs(30), listener.accept()).await.unwrap_or(Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "timeout")))
            {
                let _ = stream.set_nodelay(true);
                let (mut tcp_rd, mut tcp_wr) = stream.into_split();
                let iface_in = iface.clone();
                let iface_out = iface.clone();

                let in_task = tokio::spawn(async move {
                    loop {
                        let comp = iface_in.bulk_in(ep_in, RequestBuffer::new(16384)).await;
                        match comp.into_result() {
                            Ok(data) if !data.is_empty() => {
                                if tcp_wr.write_all(&data).await.is_err() {
                                    break;
                                }
                            }
                            Ok(_) => {}
                            Err(_) => break,
                        }
                    }
                });

                let out_task = tokio::spawn(async move {
                    let mut buf = vec![0u8; 16384];
                    loop {
                        let n = match tcp_rd.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        if iface_out
                            .bulk_out(ep_out, buf[..n].to_vec())
                            .await
                            .into_result()
                            .is_err()
                        {
                            break;
                        }
                        if needs_zlp(n, max_pkt) {
                            let _ = iface_out.bulk_out(ep_out, Vec::new()).await.into_result();
                        }
                    }
                });

                tokio::select! {
                    _ = in_task => {}
                    _ = out_task => {}
                }
            }
            drop(iface);
            // Reset device on session end so phone returns to normal USB mode (`04-ENGINE.md`)
            let _ = dev.reset();
        });

        Ok(addr)
    }

    fn futures_lite_block_on<F: std::future::Future>(f: F) -> F::Output {
        match tokio::runtime::Handle::try_current() {
            Ok(h) => tokio::task::block_in_place(|| h.block_on(f)),
            Err(_) => tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_non_android_usb_devices_such_as_dock_nics() {
        let dock_nic = [
            UsbInterfaceTriple { class: 0x02, subclass: 0x06, protocol: 0x00 }, // CDC Ethernet
            UsbInterfaceTriple { class: 0x0A, subclass: 0x00, protocol: 0x00 }, // CDC Data
        ];
        assert!(!is_safe_aoa_candidate(&dock_nic));

        let adb = [UsbInterfaceTriple { class: 0xFF, subclass: 0x42, protocol: 0x01 }];
        assert!(is_safe_aoa_candidate(&adb));

        let mtp = [UsbInterfaceTriple { class: 0x06, subclass: 0x01, protocol: 0x01 }];
        assert!(is_safe_aoa_candidate(&mtp));

        let mtp_vendor = [UsbInterfaceTriple { class: 0xFF, subclass: 0xFF, protocol: 0x00 }];
        assert!(is_safe_aoa_candidate(&mtp_vendor));
    }

    #[test]
    fn zlp_appended_on_exact_packet_size_multiples() {
        assert!(!needs_zlp(0, 512));
        assert!(!needs_zlp(511, 512));
        assert!(needs_zlp(512, 512));
        assert!(needs_zlp(1024, 512));
        assert!(!needs_zlp(1025, 512));
        assert!(needs_zlp(1024, 1024));
    }

    #[test]
    fn accessory_identity_strings_are_null_terminated() {
        assert_eq!(aoa_string_bytes(0).unwrap(), b"ExtraMonitor\0");
        assert_eq!(aoa_string_bytes(1).unwrap(), b"ExtraMonitor Screen\0");
        assert!(is_accessory_id(0x18D1, 0x2D00));
        assert!(is_accessory_id(0x18D1, 0x2D01));
        assert!(!is_accessory_id(0x18D1, 0x4EE7));
    }
}
