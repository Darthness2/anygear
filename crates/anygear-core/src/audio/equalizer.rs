//! An equaliser for any sound output, run by the computer rather than the device.
//!
//! AnyGear doesn't process sound itself. On Linux, PipeWire's own filters do it
//! (`pipewire_eq.rs`). On Windows, where changing every app's sound takes a component inside
//! Windows' audio engine, Equalizer APO does it once AnyGear has set it up
//! (`equalizer_apo.rs`, `apo_setup.rs`). Headsets with an equaliser of their own are `CapabilityState::Equalizer`.
//!
//! Both use the same ten peaking filters, so a setting sounds the same on either.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::capability::EqBand;

/// The centre of each band, an octave apart.
pub const BANDS: [u16; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// The furthest a band goes either way, in dB.
pub const LIMIT: i8 = 12;
/// How wide each band is: one octave, so neighbours meet.
pub const Q: f64 = 1.41;

/// What one output is set to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    pub on: bool,
    pub gains: Vec<i8>,
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            on: false,
            gains: vec![0; BANDS.len()],
        }
    }
}

impl Setting {
    pub fn check(&self) -> Result<(), String> {
        let fits = self.gains.len() == BANDS.len()
            && self.gains.iter().all(|g| (-LIMIT..=LIMIT).contains(g));
        fits.then_some(())
            .ok_or_else(|| "That isn't a valid equaliser setting.".into())
    }
}

/// Why the equaliser can't be used on this computer yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Missing {
    /// Windows without Equalizer APO. AnyGear can install it.
    EqualizerApo,
    /// Equalizer APO is there, but not switched on for this device. AnyGear can do that.
    Device,
    /// Linux without PipeWire and WirePlumber 0.5, which can put a filter in front of one output.
    Pipewire,
    /// Nothing to run one with on this system.
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EqualizerState {
    pub on: bool,
    pub bands: Vec<EqBand>,
    pub min: i8,
    pub max: i8,
    pub missing: Option<Missing>,
    /// Equalizer APO has settings of its own, which add to these.
    #[serde(default)]
    pub others: bool,
}

impl EqualizerState {
    pub fn new(setting: &Setting, missing: Option<Missing>, others: bool) -> Self {
        Self {
            on: setting.on && missing.is_none(),
            bands: BANDS
                .iter()
                .zip(&setting.gains)
                .map(|(hz, db)| EqBand {
                    hz: *hz,
                    db: Some(*db),
                })
                .collect(),
            min: -LIMIT,
            max: LIMIT,
            missing,
            others,
        }
    }
}

/// How much one peaking filter changes the level at `hz`, in dB (the Audio EQ Cookbook's filter,
/// which Equalizer APO and PipeWire both use).
fn peaking_db(centre: f64, gain: f64, hz: f64) -> f64 {
    const RATE: f64 = 48000.0;
    let turn = |f: f64| 2.0 * std::f64::consts::PI * f / RATE;
    let a = 10f64.powf(gain / 40.0);
    let (w0, w) = (turn(centre), turn(hz));
    let alpha = w0.sin() / (2.0 * Q);
    let size = |b0: f64, b1: f64, b2: f64| {
        let re = b0 + b1 * w.cos() + b2 * (2.0 * w).cos();
        let im = b1 * w.sin() + b2 * (2.0 * w).sin();
        re * re + im * im
    };
    let middle = -2.0 * w0.cos();
    10.0 * (size(1.0 + alpha * a, middle, 1.0 - alpha * a)
        / size(1.0 + alpha / a, middle, 1.0 - alpha / a))
    .log10()
}

/// How far to turn everything down first (0 or less, in tenths of a dB), so the loudest boost
/// ends up no louder than the sound came in and can't distort.
pub fn preamp(gains: &[i8]) -> f64 {
    let loudest = (0..=240)
        .map(|i| 20.0 * 1000f64.powf(f64::from(i) / 240.0))
        .map(|hz| {
            BANDS
                .iter()
                .zip(gains)
                .filter(|(_, g)| **g != 0)
                .map(|(c, g)| peaking_db(f64::from(*c), f64::from(*g), hz))
                .sum::<f64>()
        })
        .fold(0.0, f64::max);
    // `0.0 -` rather than a minus sign, so nothing to turn down is 0 and not -0.
    0.0 - (loudest * 10.0).ceil() / 10.0
}

/// The settings of every output, in a small JSON file keyed by the OS's id for it.
pub struct Settings {
    path: PathBuf,
}

impl Settings {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn all(&self) -> BTreeMap<String, Setting> {
        // A missing or damaged file means no equaliser; never fail a sound device over it.
        let mut all: BTreeMap<String, Setting> = crate::files::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        all.retain(|_, s| s.check().is_ok());
        all
    }

    pub fn get(&self, id: &str) -> Setting {
        self.all().remove(id).unwrap_or_default()
    }

    pub fn save(&self, all: &BTreeMap<String, Setting>) -> Result<(), String> {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.path.parent() {
                crate::files::create_dir_all(dir)?;
            }
            let text = serde_json::to_string_pretty(all).map_err(std::io::Error::other)?;
            let tmp = self.path.with_extension("json.tmp");
            crate::files::write(&tmp, &text)?;
            crate::files::rename(&tmp, &self.path)
        };
        write().map_err(|e| format!("Couldn't save the equaliser: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preamp_makes_room_for_the_loudest_boost() {
        assert_eq!(preamp(&[0; 10]), 0.0);
        assert!(preamp(&[0; 10]).is_sign_positive());
        assert_eq!(preamp(&[-6; 10]), 0.0, "cuts need no room");
        let one = preamp(&[0, 0, 0, 0, 0, 6, 0, 0, 0, 0]);
        assert!((-6.1..=-5.9).contains(&one), "{one}");
        // Neighbouring boosts overlap and add up.
        assert!(preamp(&[6; 10]) < -6.5);
    }

    #[test]
    fn a_peak_is_its_gain_at_the_centre_and_nothing_far_away() {
        assert!((peaking_db(1000.0, 6.0, 1000.0) - 6.0).abs() < 1e-9);
        assert!(peaking_db(1000.0, 6.0, 50.0).abs() < 0.1);
    }

    #[test]
    fn settings_are_kept_per_output_and_bad_ones_ignored() {
        let path = std::env::temp_dir().join(format!("anygear-eq-{}.json", std::process::id()));
        let settings = Settings::new(path.clone());
        assert_eq!(settings.get("a"), Setting::default());
        let loud = Setting {
            on: true,
            gains: vec![3; 10],
        };
        let broken = Setting {
            on: true,
            gains: vec![99; 10],
        };
        settings
            .save(&BTreeMap::from([
                ("a".to_string(), loud.clone()),
                ("b".to_string(), broken),
            ]))
            .unwrap();
        assert_eq!(settings.get("a"), loud);
        assert_eq!(settings.get("b"), Setting::default());
        let _ = std::fs::remove_file(path);
    }
}
