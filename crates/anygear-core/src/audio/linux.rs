//! Linux audio through `pactl`, which talks to PulseAudio and to PipeWire's PulseAudio service,
//! the sound servers on almost every desktop distribution.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

use serde_json::Value;

use super::equalizer::{EqualizerState, Missing, Setting, Settings};
use super::pipewire_eq::{self, Filters};
use super::{Audio, AudioDevice, AudioFormat, AudioValue, Direction};

pub struct PulseAudio {
    settings: Settings,
    filters: Filters,
    /// One equaliser change at a time, as each rewrites the settings file.
    changing: Mutex<()>,
}

impl PulseAudio {
    /// Starts the equalisers that were on, in the background.
    pub fn new(equalizers: PathBuf) -> Self {
        let filters = Filters::new(equalizers.with_file_name("equalizer"));
        let settings = Settings::new(equalizers);
        for (id, setting) in settings.all() {
            if let (Some(name), true) = (id.strip_prefix("sinks:"), setting.on) {
                filters.restore(name, &setting);
            }
        }
        Self {
            settings,
            filters,
            changing: Mutex::new(()),
        }
    }
}

pub(super) fn pactl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("pactl")
        .args(args)
        .output()
        .map_err(|_| "Couldn't run pactl. Is PulseAudio or PipeWire running?".to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// "s32le 2ch 48000Hz" -> format.
fn parse_spec(spec: &str) -> Option<AudioFormat> {
    let mut parts = spec.split_whitespace();
    let sample = parts.next()?;
    let channels = parts.next()?.trim_end_matches("ch").parse().ok()?;
    let sample_rate = parts.next()?.trim_end_matches("Hz").parse().ok()?;
    let bits = sample
        .trim_start_matches(|c: char| c.is_alphabetic())
        .trim_end_matches(|c: char| c.is_alphabetic())
        .parse()
        .ok()?;
    Some(AudioFormat {
        sample_rate,
        bits,
        channels,
    })
}

fn percent(v: &Value) -> Option<u8> {
    v.get("value_percent")?
        .as_str()?
        .trim_end_matches('%')
        .parse::<u32>()
        .ok()
        .map(|p| p.min(100) as u8)
}

fn devices(kind: &str, direction: Direction) -> Result<Vec<AudioDevice>, String> {
    let default = pactl(&[if kind == "sinks" {
        "get-default-sink"
    } else {
        "get-default-source"
    }])
    .unwrap_or_default()
    .trim()
    .to_string();
    let json: Value =
        serde_json::from_str(&pactl(&["--format=json", "list", kind])?).map_err(|_| {
            "pactl is too old to report devices (needs PulseAudio 16 or PipeWire).".to_string()
        })?;
    let mut out = Vec::new();
    for d in json.as_array().into_iter().flatten() {
        let name = d["name"].as_str().unwrap_or_default();
        // Monitors are copies of outputs, not microphones; AnyGear's equalisers aren't devices.
        if name.ends_with(".monitor") || name.starts_with(pipewire_eq::PREFIX) {
            continue;
        }
        let channels: Vec<&Value> = d["volume"]
            .as_object()
            .map(|m| m.values().collect())
            .unwrap_or_default();
        let levels: Vec<u8> = channels.iter().filter_map(|c| percent(c)).collect();
        let volume = levels.iter().copied().max().unwrap_or(0);
        let balance = (levels.len() == 2).then(|| {
            d["balance"]
                .as_f64()
                .map(|b| (b * 100.0).round().clamp(-100.0, 100.0) as i8)
                .unwrap_or(0)
        });
        out.push(AudioDevice {
            id: format!("{kind}:{name}"),
            name: d["description"].as_str().unwrap_or(name).to_string(),
            direction,
            form_factor: d["properties"]["device.form_factor"]
                .as_str()
                .map(str::to_string),
            is_default: name == default,
            volume,
            muted: d["mute"].as_bool().unwrap_or(false),
            balance,
            format: d["sample_specification"].as_str().and_then(parse_spec),
            active: d["state"].as_str() == Some("RUNNING"),
            // A sound card's outputs and inputs share its device name.
            container: d["properties"]["device.name"].as_str().map(str::to_string),
        });
    }
    Ok(out)
}

impl Audio for PulseAudio {
    fn list(&self) -> Result<Vec<AudioDevice>, String> {
        let mut all = devices("sinks", Direction::Output)?;
        all.extend(devices("sources", Direction::Input)?);
        Ok(all)
    }

    fn set(&self, id: &str, value: AudioValue) -> Result<(), String> {
        let (kind, name) = id
            .split_once(':')
            .ok_or("That audio device isn't connected any more.")?;
        let sink = kind == "sinks";
        let noun = if sink { "sink" } else { "source" };
        match value {
            AudioValue::Volume(v) => {
                pactl(&[&format!("set-{noun}-volume"), name, &format!("{v}%")])?
            }
            AudioValue::Muted(m) => {
                pactl(&[&format!("set-{noun}-mute"), name, if m { "1" } else { "0" }])?
            }
            AudioValue::Balance(b) => {
                let current = devices(
                    kind,
                    if sink {
                        Direction::Output
                    } else {
                        Direction::Input
                    },
                )?
                .into_iter()
                .find(|d| d.id == id)
                .ok_or("That audio device isn't connected any more.")?;
                let (l, r) = super::channels_for(f32::from(current.volume), b);
                pactl(&[
                    &format!("set-{noun}-volume"),
                    name,
                    &format!("{}%", l.round()),
                    &format!("{}%", r.round()),
                ])?
            }
            AudioValue::MakeDefault => pactl(&[&format!("set-default-{noun}"), name])?,
            AudioValue::Format(_) => {
                return Err("Changing sound quality isn't available on Linux yet.".into())
            }
        };
        Ok(())
    }

    fn equalizer(&self, id: &str) -> Result<EqualizerState, String> {
        let missing = (!pipewire_eq::available()).then_some(Missing::Pipewire);
        Ok(EqualizerState::new(&self.settings.get(id), missing, false))
    }

    fn set_equalizer(&self, id: &str, setting: &Setting) -> Result<EqualizerState, String> {
        let name = id
            .strip_prefix("sinks:")
            .ok_or("The equaliser is for sound outputs.")?;
        setting.check()?;
        if !pipewire_eq::available() {
            return Err("The equaliser needs PipeWire with WirePlumber 0.5 or newer.".into());
        }
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        self.filters.set(name, setting)?;
        let mut all = self.settings.all();
        all.insert(id.to_string(), setting.clone());
        self.settings.save(&all)?;
        self.equalizer(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sample_specs() {
        assert_eq!(
            parse_spec("s32le 2ch 48000Hz"),
            Some(AudioFormat {
                sample_rate: 48000,
                bits: 32,
                channels: 2
            })
        );
        assert_eq!(
            parse_spec("s16le 1ch 44100Hz"),
            Some(AudioFormat {
                sample_rate: 44100,
                bits: 16,
                channels: 1
            })
        );
        assert_eq!(
            parse_spec("float32le 2ch 96000Hz"),
            Some(AudioFormat {
                sample_rate: 96000,
                bits: 32,
                channels: 2
            })
        );
        assert_eq!(parse_spec("nonsense"), None);
    }
}
