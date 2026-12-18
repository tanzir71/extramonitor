//! Persistent user state (`role`, paired screens, settings, custom computer name).

use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::ipc::{Id, Millis, Role, Screen, ScreenKind, ScreenOptions, ScreenState, ScreenVia, Settings, Wh, Xy};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StoredDevice {
    pub id: Id,
    pub name: String,
    pub kind: ScreenKind,
    #[serde(default)]
    pub print: Option<String>,
    #[serde(default)]
    pub addresses: Vec<String>,
    pub px: Wh,
    pub mm: Wh,
    pub at: Xy,
    pub last_seen: Millis,
    pub options: ScreenOptions,
}

impl StoredDevice {
    pub fn to_screen(&self) -> Screen {
        Screen {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: self.kind,
            via: ScreenVia::App,
            px: self.px,
            mm: self.mm,
            at: self.at,
            state: ScreenState::Away,
            away_since: Some(self.last_seen),
            last_seen: self.last_seen,
            moved_windows: None,
            link: None,
            options: self.options.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Persisted {
    pub role: Role,
    pub computer_name: Option<String>,
    pub settings: Settings,
    pub devices: Vec<StoredDevice>,
}

impl Default for Persisted {
    fn default() -> Self {
        Self {
            role: Role::Unset,
            computer_name: None,
            settings: Settings::default(),
            devices: Vec::new(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(d) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(d).join("ExtraMonitor");
        }
    }
    #[cfg(unix)]
    {
        if let Some(d) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(d).join("extramonitor");
        }
        if let Some(h) = std::env::var_os("HOME") {
            return PathBuf::from(h).join(".local/share/extramonitor");
        }
    }
    std::env::temp_dir().join("extramonitor")
}

pub fn state_path() -> PathBuf {
    data_dir().join("state.json")
}

pub fn load() -> Persisted {
    let p = state_path();
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(data: &Persisted) -> Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join("state.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(data)?)?;
    std::fs::rename(&tmp, state_path())?;
    Ok(())
}
