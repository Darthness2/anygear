//! Settings the service has to remember because the device can't report them (wheel range,
//! centring). Kept as a small JSON file in the user's config directory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Remembered values for one device, keyed by capability name.
pub type Remembered = BTreeMap<String, u16>;

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    /// Keyed by `vvvv:pppp`.
    devices: BTreeMap<String, Remembered>,
}

pub struct Store {
    path: PathBuf,
}

/// Where the settings file lives for the current user.
pub fn default_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)?
            .join("AnyGear")
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/AnyGear")
    } else {
        match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir).join("anygear"),
            None => PathBuf::from(std::env::var_os("HOME")?).join(".config/anygear"),
        }
    };
    Some(base.join("settings.json"))
}

pub fn device_key(vendor_id: u16, product_id: u16) -> String {
    format!("{vendor_id:04x}:{product_id:04x}")
}

impl Store {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }

    fn load(&self) -> File {
        // A missing or damaged file means nothing remembered yet; never fail a device over it.
        crate::files::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn get(&self, device: &str) -> Remembered {
        self.load().devices.remove(device).unwrap_or_default()
    }

    pub fn set(&self, device: &str, capability: &str, value: u16) -> std::io::Result<()> {
        let mut file = self.load();
        file.devices
            .entry(device.to_string())
            .or_default()
            .insert(capability.to_string(), value);
        if let Some(dir) = self.path.parent() {
            crate::files::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(&file).map_err(std::io::Error::other)?;
        // Write then rename, so a crash never leaves a half-written file.
        let tmp = self.path.with_extension("json.tmp");
        crate::files::write(&tmp, &text)?;
        crate::files::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> Store {
        let path = std::env::temp_dir()
            .join(format!("anygear-store-{name}-{}", std::process::id()))
            .join("settings.json");
        let _ = std::fs::remove_file(&path);
        Store::new(path)
    }

    #[test]
    fn remembers_values_per_device() {
        let store = temp_store("remember");
        assert!(store.get("046d:c24f").is_empty());
        store.set("046d:c24f", "wheel_range", 540).unwrap();
        store.set("046d:c24f", "wheel_centering", 30).unwrap();
        store.set("046d:c547", "wheel_range", 900).unwrap();
        let g29 = store.get("046d:c24f");
        assert_eq!(g29.get("wheel_range"), Some(&540));
        assert_eq!(g29.get("wheel_centering"), Some(&30));
    }

    #[test]
    fn damaged_file_is_treated_as_empty() {
        let store = temp_store("damaged");
        std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
        std::fs::write(&store.path, "{not json").unwrap();
        assert!(store.get("046d:c24f").is_empty());
        store.set("046d:c24f", "wheel_range", 900).unwrap();
        assert_eq!(store.get("046d:c24f").get("wheel_range"), Some(&900));
    }
}
