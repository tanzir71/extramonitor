//! Wire contract between the ExtraMonitor window and `extramonitord`.
//! Exact Rust mirror of `handover/contract/ipc.ts`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type Id = String;
pub type Millis = u64;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Wh {
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Xy {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(rename = "type")]
    pub msg_type: String,
    pub contract: u32,
    pub version: String,
    pub role: Role,
    pub computer: Computer,
    pub screens: Vec<Screen>,
    pub nearby: Vec<Nearby>,
    pub pairing: Option<Pairing>,
    pub setup: Setup,
    pub problem: Option<Problem>,
    pub encoder: Option<EncoderInfo>,
    pub settings: Settings,
}

impl State {
    pub fn new(computer: Computer, setup: Setup, encoder: Option<EncoderInfo>) -> Self {
        Self {
            msg_type: "state".into(),
            contract: 1,
            version: env!("CARGO_PKG_VERSION").into(),
            role: Role::Unset,
            computer,
            screens: Vec::new(),
            nearby: Vec::new(),
            pairing: None,
            setup,
            problem: None,
            encoder,
            settings: Settings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Unset,
    Main,
    Extra,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    pub name: String,
    pub os: OsKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<DesktopKind>,
    pub addresses: Vec<String>,
    pub displays: Vec<Display>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OsKind {
    Windows,
    Linux,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DesktopKind {
    Gnome,
    Kde,
    Hyprland,
    Sway,
    X11,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub id: String,
    pub name: String,
    pub px: Wh,
    pub mm: Wh,
    pub at: Xy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wallpaper: Option<String>,
    pub main: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub id: Id,
    pub name: String,
    pub kind: ScreenKind,
    pub via: ScreenVia,
    pub px: Wh,
    pub mm: Wh,
    pub at: Xy,
    pub state: ScreenState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub away_since: Option<Millis>,
    pub last_seen: Millis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved_windows: Option<u32>,
    pub link: Option<Link>,
    pub options: ScreenOptions,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScreenKind {
    #[default]
    Tablet,
    Phone,
    Laptop,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScreenVia {
    App,
    Browser,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScreenState {
    Joined,
    Connecting,
    Late,
    Away,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub path: LinkPath,
    pub detail: String,
    pub delay: u32,
    pub late: u32,
    pub fps: u32,
    pub stages: LinkStages,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LinkPath {
    Wifi,
    Cable,
    Network,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkStages {
    pub encode: u32,
    pub send: u32,
    pub decode: u32,
    pub show: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenOptions {
    pub show: ShowMode,
    pub picture: PictureMode,
    pub scale: u32,
    pub scale_choices: Vec<u32>,
    pub turn: bool,
    pub touch: bool,
    pub battery: bool,
}

impl Default for ScreenOptions {
    fn default() -> Self {
        Self {
            show: ShowMode::Extend,
            picture: PictureMode::Text,
            scale: 150,
            scale_choices: vec![100, 125, 150, 175, 200],
            turn: true,
            touch: true,
            battery: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShowMode {
    Extend,
    Copy,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PictureMode {
    Text,
    Motion,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenOptionsPatch {
    pub show: Option<ShowMode>,
    pub picture: Option<PictureMode>,
    pub scale: Option<u32>,
    pub turn: Option<bool>,
    pub touch: Option<bool>,
    pub battery: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Nearby {
    pub id: Id,
    pub name: String,
    pub kind: ScreenKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    pub secure: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "step", rename_all = "lowercase")]
pub enum Pairing {
    Offer {
        qr: String,
        address: String,
        browser: String,
        expires: Millis,
    },
    Compare {
        id: Id,
        name: String,
        kind: ScreenKind,
        via: ScreenVia,
        number: String,
    },
    Waiting {
        name: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub driver: DriverStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver_version: Option<String>,
    pub firewall: FirewallStatus,
    pub can_extend: bool,
    pub needs_sign_out: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum DriverStatus {
    Ok,
    Missing,
    Refused,
    NotNeeded,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FirewallStatus {
    Ok,
    Blocked,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum ProblemCode {
    DriverMissing,
    DriverRefused,
    ScreenOff,
    Firewall,
    Late,
    EncoderSlow,
    SignOut,
    DesktopUnsupported,
    PortalAsk,
    BrowserSilent,
    EngineStopped,
}

impl ProblemCode {
    /// Priority order from `07-PROBLEMS.md`: lower is more serious.
    pub fn rank(self) -> u8 {
        match self {
            Self::EngineStopped => 0,
            Self::DriverRefused => 1,
            Self::DriverMissing => 2,
            Self::DesktopUnsupported => 3,
            Self::PortalAsk => 4,
            Self::SignOut => 5,
            Self::Firewall => 6,
            Self::ScreenOff => 7,
            Self::BrowserSilent => 8,
            Self::EncoderSlow => 9,
            Self::Late => 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub code: ProblemCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EncoderInfo {
    pub name: String,
    pub codec: CodecKind,
    pub hardware: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CodecKind {
    #[serde(rename = "H.264")]
    H264,
    #[serde(rename = "HEVC")]
    Hevc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub open_at_sign_in: bool,
    pub move_windows_back: bool,
    pub allow_open_display: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            open_at_sign_in: true,
            move_windows_back: true,
            allow_open_display: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub open_at_sign_in: Option<bool>,
    pub move_windows_back: Option<bool>,
    pub allow_open_display: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RequestEnvelope {
    pub n: u64,
    #[serde(flatten)]
    pub action: RequestAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum RequestAction {
    SetRole { role: Role },
    AddScreen,
    CancelPairing,
    Connect { id: Id },
    Disconnect { id: Id },
    AnswerPairing { accept: bool },
    ConnectAddress { address: String },
    Place { id: Id, at: Xy },
    SetOptions { id: Id, options: ScreenOptionsPatch },
    Forget { id: Id },
    SetSettings { settings: SettingsPatch },
    Rename { name: String },
    Fix { code: ProblemCode, screen: Option<Id> },
    Dismiss { code: ProblemCode },
    RemoveDriver,
    Pause { on: bool },
    BugReport,
    Quit,
    /// Debug/test helper to simulate a problem code (Milestone 6 check).
    #[serde(rename = "_debugProblem")]
    DebugProblem {
        code: Option<ProblemCode>,
        screen: Option<Id>,
        data: Option<BTreeMap<String, String>>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Reply {
    Ok {
        #[serde(rename = "type")]
        msg_type: String,
        n: u64,
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
    Err {
        #[serde(rename = "type")]
        msg_type: String,
        n: u64,
        ok: bool,
        error: String,
    },
}

impl Reply {
    pub fn ok(n: u64, value: Option<String>) -> Self {
        Self::Ok {
            msg_type: "reply".into(),
            n,
            ok: true,
            value,
        }
    }

    pub fn err(n: u64, error: impl Into<String>) -> Self {
        Self::Err {
            msg_type: "reply".into(),
            n,
            ok: false,
            error: error.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_handover_state_examples() {
        let raw = std::fs::read_to_string("../handover/contract/state-examples.json")
            .expect("state-examples.json");
        let map: BTreeMap<String, State> = serde_json::from_str(&raw).expect("valid State map");
        assert!(map.contains_key("01-desk"));
        assert!(map.contains_key("15-browser-asks"));
        assert!(map.contains_key("panel-encoder-missing"));
        assert_eq!(map["01-desk"].contract, 1);
    }

    #[test]
    fn parses_all_request_variants() {
        let samples = [
            r#"{"n":1,"do":"setRole","role":"main"}"#,
            r#"{"n":2,"do":"addScreen"}"#,
            r#"{"n":3,"do":"cancelPairing"}"#,
            r#"{"n":4,"do":"connect","id":"abc"}"#,
            r#"{"n":5,"do":"disconnect","id":"abc"}"#,
            r#"{"n":6,"do":"answerPairing","accept":true}"#,
            r#"{"n":7,"do":"connectAddress","address":"127.0.0.1:9000"}"#,
            r#"{"n":8,"do":"place","id":"abc","at":{"x":600,"y":120}}"#,
            r#"{"n":9,"do":"setOptions","id":"abc","options":{"battery":true,"scale":125}}"#,
            r#"{"n":10,"do":"forget","id":"abc"}"#,
            r#"{"n":11,"do":"setSettings","settings":{"allowOpenDisplay":true}}"#,
            r#"{"n":12,"do":"rename","name":"Workstation"}"#,
            r#"{"n":13,"do":"fix","code":"driver-missing"}"#,
            r#"{"n":14,"do":"dismiss","code":"encoder-slow"}"#,
            r#"{"n":15,"do":"removeDriver"}"#,
            r#"{"n":16,"do":"pause","on":true}"#,
            r#"{"n":17,"do":"bugReport"}"#,
            r#"{"n":18,"do":"quit"}"#,
        ];
        for s in samples {
            let req: RequestEnvelope = serde_json::from_str(s).expect(s);
            assert!(req.n > 0);
        }
    }
}
