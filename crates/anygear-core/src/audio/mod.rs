//! Audio devices (speakers, headphones, IEMs, DACs, microphones) through the operating system's
//! own audio system. This works for every audio device the OS knows about, whatever the brand,
//! because it changes OS settings for the device rather than sending anything to the hardware.

use serde::{Deserialize, Serialize};

#[cfg(windows)]
pub mod apo_setup;
pub mod equalizer;
#[cfg(any(windows, test))]
mod equalizer_apo;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod pipewire_eq;
#[cfg(windows)]
mod windows;

use equalizer::{EqualizerState, Missing, Setting};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Output,
    Input,
}

/// The format the OS runs the device at, as set in its sound settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub bits: u16,
    pub channels: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDevice {
    /// The OS's own ID for the device; stable while it stays plugged in.
    pub id: String,
    pub name: String,
    pub direction: Direction,
    /// "headphones", "speakers", "microphone", "headset" and so on, when the OS knows.
    pub form_factor: Option<String>,
    /// The device the OS uses for this direction by default.
    pub is_default: bool,
    /// 0 to 100.
    pub volume: u8,
    pub muted: bool,
    /// -100 (all left) to 100 (all right). `None` for devices without two channels.
    pub balance: Option<i8>,
    pub format: Option<AudioFormat>,
    /// Sound is passing through it right now (something is playing or recording).
    #[serde(default)]
    pub active: bool,
    /// The physical device this endpoint belongs to. A headset's output and microphone share it.
    #[serde(default)]
    pub container: Option<String>,
}

/// A live level reading for one endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioLevel {
    pub id: String,
    pub peak: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum AudioValue {
    Volume(u8),
    Muted(bool),
    Balance(i8),
    /// Makes this the OS's default device for its direction.
    MakeDefault,
    /// The sample rate and bit depth the OS runs the device at (channels are kept as they are).
    Format(AudioFormat),
}

pub trait Audio: Send + Sync {
    fn list(&self) -> Result<Vec<AudioDevice>, String>;
    fn set(&self, id: &str, value: AudioValue) -> Result<(), String>;
    /// How loud the sound through each active endpoint is right now, 0.0 to 1.0. Cheap enough to
    /// call many times a second.
    fn levels(&self) -> Result<Vec<AudioLevel>, String> {
        Ok(Vec::new())
    }
    /// The formats this device can run at, lowest first.
    fn formats(&self, _id: &str) -> Result<Vec<AudioFormat>, String> {
        Err("Changing sound quality isn't available on this system yet.".into())
    }
    /// The equaliser this computer runs for an output.
    fn equalizer(&self, _id: &str) -> Result<EqualizerState, String> {
        Ok(EqualizerState::new(
            &Setting::default(),
            Some(Missing::Unsupported),
            false,
        ))
    }
    fn set_equalizer(&self, _id: &str, _setting: &Setting) -> Result<EqualizerState, String> {
        Err("The equaliser isn't available on this system yet.".into())
    }
}

/// This computer's audio system. `equalizers` is the file the outputs' equalisers are kept in.
pub fn system(equalizers: std::path::PathBuf) -> Box<dyn Audio> {
    #[cfg(windows)]
    return Box::new(windows::WindowsAudio::new(equalizers));
    #[cfg(target_os = "linux")]
    return Box::new(linux::PulseAudio::new(equalizers));
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = equalizers;
        Box::new(Unavailable)
    }
}

/// For systems AnyGear can't control audio on yet.
pub struct Unavailable;

impl Audio for Unavailable {
    fn list(&self) -> Result<Vec<AudioDevice>, String> {
        Err("Audio controls aren't available on this system yet.".into())
    }
    fn set(&self, _id: &str, _value: AudioValue) -> Result<(), String> {
        Err("Audio controls aren't available on this system yet.".into())
    }
}

/// Fixed devices for tests and for clients without real audio.
pub struct MockAudio(pub std::sync::Mutex<Vec<AudioDevice>>);

impl Audio for MockAudio {
    fn list(&self) -> Result<Vec<AudioDevice>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set(&self, id: &str, value: AudioValue) -> Result<(), String> {
        let mut devices = self.0.lock().unwrap();
        let direction = devices
            .iter()
            .find(|d| d.id == id)
            .ok_or("That audio device isn't connected any more.")?
            .direction;
        for d in devices.iter_mut() {
            if value == AudioValue::MakeDefault && d.direction == direction {
                d.is_default = d.id == id;
            }
            if d.id != id {
                continue;
            }
            match value {
                AudioValue::Volume(v) => d.volume = v.min(100),
                AudioValue::Muted(m) => d.muted = m,
                AudioValue::Balance(b) => d.balance = d.balance.map(|_| b.clamp(-100, 100)),
                AudioValue::MakeDefault => {}
                AudioValue::Format(f) => d.format = Some(f),
            }
        }
        Ok(())
    }

    fn formats(&self, id: &str) -> Result<Vec<AudioFormat>, String> {
        let devices = self.0.lock().unwrap();
        let d = devices
            .iter()
            .find(|d| d.id == id)
            .ok_or("That audio device isn't connected any more.")?;
        let channels = d.format.map_or(2, |f| f.channels);
        Ok([
            (44100, 16),
            (48000, 16),
            (48000, 24),
            (96000, 24),
            (192000, 24),
        ]
        .into_iter()
        .map(|(sample_rate, bits)| AudioFormat {
            sample_rate,
            bits,
            channels,
        })
        .collect())
    }
}

/// Balance from left and right channel levels (0.0 to 1.0).
pub fn balance_from(left: f32, right: f32) -> i8 {
    let loudest = left.max(right);
    if loudest <= 0.0 {
        return 0;
    }
    (((right - left) / loudest) * 100.0)
        .round()
        .clamp(-100.0, 100.0) as i8
}

/// Left and right channel levels for an overall level and a balance.
pub fn channels_for(level: f32, balance: i8) -> (f32, f32) {
    let b = f32::from(balance.clamp(-100, 100)) / 100.0;
    let left = if b > 0.0 { level * (1.0 - b) } else { level };
    let right = if b < 0.0 { level * (1.0 + b) } else { level };
    (left, right)
}

/// Reads a WAVEFORMATEX(TENSIBLE) byte blob: tag u16, channels u16, rate u32, ..., bits u16 at
/// 14, size u16 at 16, and for the extensible form the valid bits u16 at 18.
pub fn parse_wave_format(blob: &[u8]) -> Option<AudioFormat> {
    if blob.len() < 16 {
        return None;
    }
    let u16_at = |o: usize| u16::from_le_bytes([blob[o], blob[o + 1]]);
    let tag = u16_at(0);
    let mut bits = u16_at(14);
    if tag == 0xfffe && blob.len() >= 20 && u16_at(16) >= 22 {
        let valid = u16_at(18);
        if valid > 0 {
            bits = valid;
        }
    }
    Some(AudioFormat {
        channels: u16_at(2),
        sample_rate: u32::from_le_bytes([blob[4], blob[5], blob[6], blob[7]]),
        bits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_round_trips() {
        for b in [-100i8, -40, 0, 25, 100] {
            let (l, r) = channels_for(0.6, b);
            assert_eq!(balance_from(l, r), b, "balance {b}");
        }
        assert_eq!(balance_from(0.0, 0.0), 0, "silence has no balance");
        assert_eq!(channels_for(0.5, 0), (0.5, 0.5));
    }

    #[test]
    fn balance_keeps_the_louder_side_at_the_level() {
        let (l, r) = channels_for(0.8, 50);
        assert_eq!(r, 0.8);
        assert!((l - 0.4).abs() < 1e-6);
    }

    #[test]
    fn parses_plain_and_extensible_formats() {
        // 16-bit, 2 channels, 44100 Hz, plain PCM.
        let mut plain = vec![1, 0, 2, 0];
        plain.extend(44100u32.to_le_bytes());
        plain.extend([0u8; 6]);
        plain.extend(16u16.to_le_bytes());
        assert_eq!(
            parse_wave_format(&plain),
            Some(AudioFormat {
                sample_rate: 44100,
                bits: 16,
                channels: 2
            })
        );

        // Extensible: 32-bit container holding 24 valid bits, 48000 Hz.
        let mut ext = vec![0xfe, 0xff, 2, 0];
        ext.extend(48000u32.to_le_bytes());
        ext.extend([0u8; 6]);
        ext.extend(32u16.to_le_bytes());
        ext.extend(22u16.to_le_bytes());
        ext.extend(24u16.to_le_bytes());
        assert_eq!(
            parse_wave_format(&ext),
            Some(AudioFormat {
                sample_rate: 48000,
                bits: 24,
                channels: 2
            })
        );

        assert_eq!(parse_wave_format(&[1, 2, 3]), None);
    }

    #[test]
    fn mock_make_default_moves_the_default_within_a_direction() {
        let dev = |id: &str, direction, is_default| AudioDevice {
            id: id.into(),
            name: id.into(),
            direction,
            form_factor: None,
            is_default,
            volume: 50,
            muted: false,
            balance: Some(0),
            format: None,
            active: false,
            container: None,
        };
        let audio = MockAudio(std::sync::Mutex::new(vec![
            dev("a", Direction::Output, true),
            dev("b", Direction::Output, false),
            dev("m", Direction::Input, true),
        ]));
        audio.set("b", AudioValue::MakeDefault).unwrap();
        let list = audio.list().unwrap();
        assert!(!list[0].is_default && list[1].is_default && list[2].is_default);
    }
}
