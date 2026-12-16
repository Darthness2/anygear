//! Aula keyboards on SONiX's HFD protocol over their USB cable (0C45:80A1, the MINI60HE MAX).
//!
//! Plain 64-byte output and input reports (no report ID) on the vendor collection (usage page
//! 0xFF68, usage 0x61). A request is `[AA, command, length, address (2 bytes, little-endian), 0,
//! last (1), 0, data]`; the keyboard answers `[55, command, length, address, 0, last, 0, data]`.
//! Reports starting with `FA` are the keyboard's own news (battery and the like) and are skipped.
//!
//! - `10`: about the keyboard, 56 bytes; its USB product ID is at 6-7 (little-endian). AnyGear
//!   only goes on when it is 80A1.
//! - `13` reads and `23` writes the lighting, 16 bytes: effect at 0 (0 off, 1-19, 20 the
//!   keyboard's own per-key colours), colour at 1-3, a second colour at 5-7, every colour (1) at
//!   8, brightness 0-5 at 9, speed 0-5 at 10, direction at 11, and `AA 55` at 14. AnyGear sets
//!   the effect, colour, every colour, brightness and speed and keeps the rest.
//!
//! There is no debounce setting in this protocol as far as is known.
//!
//! Source, facts only: OpenMouse-Project/keyboard-protocol (AGPL-3.0; no code taken), whose
//! authors read and wrote these blocks on a real MINI60HE MAX (firmware 1.53). Nobody has tried
//! AnyGear with one yet. No firmware, calibration, reset or macro commands, on purpose. The
//! 2.4 GHz receiver (0C45:FEFC) uses 32-byte reports and isn't supported yet.

use std::fmt;
use std::io;
use std::time::{Duration, Instant};

use crate::capability::{CapabilityState, CapabilityValue, LightEffect, LightZone};
use crate::transport::Transport;

pub const VENDOR: u16 = 0x0c45;
pub const PRODUCT: u16 = 0x80a1;
/// The configuration collection.
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff68, 0x61, None)];

const REPORT: usize = 64;
const HEADER: usize = 8;
const TX: u8 = 0xaa;
const RX: u8 = 0x55;
const NEWS: u8 = 0xfa;

const REPLY_WAIT: Duration = Duration::from_millis(500);

const ABOUT: u8 = 0x10;
const ABOUT_LEN: usize = 56;
const GET_LIGHT: u8 = 0x13;
const SET_LIGHT: u8 = 0x23;
const LIGHT_LEN: usize = 16;

const EFFECTS: [&str; 19] = [
    "Static",
    "Breathing",
    "Rainbow wave",
    "Spectrum cycle",
    "Ripple",
    "Reactive",
    "Trail",
    "Starlight",
    "Digital rain",
    "Neon",
    "Mixed flow",
    "Horizontal scan",
    "Vortex",
    "Laser",
    "Radial pulse",
    "Spiral",
    "Snake",
    "Reverse glow",
    "Aurora",
];
const OFF: u8 = 0;
const STATIC: u8 = 1;
/// The keyboard's own per-key colours, set in Aula's app. AnyGear shows it but doesn't offer it.
const CUSTOM: u8 = 20;
pub const BRIGHTNESS_MAX: u8 = 5;
pub const SPEED_MAX: u8 = 5;

#[derive(Debug)]
pub enum HfdError {
    Io(io::Error),
    NoReply,
    /// The answer wasn't what this keyboard sends.
    Garbled,
    /// The keyboard said it is another product on the same chip.
    Other(u16),
    NotKept,
    Invalid,
}

impl fmt::Display for HfdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HfdError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            HfdError::NoReply => write!(
                f,
                "the keyboard didn't answer; if Aula's app is open, close it and try again"
            ),
            HfdError::Garbled => write!(f, "the keyboard's answer didn't make sense"),
            HfdError::Other(pid) => write!(
                f,
                "this keyboard says it is another product ({pid:04x}), so AnyGear leaves it alone; ask for it with Report a bug"
            ),
            HfdError::NotKept => write!(f, "the keyboard didn't keep the change"),
            HfdError::Invalid => write!(f, "that isn't a setting this keyboard offers"),
        }
    }
}

impl From<io::Error> for HfdError {
    fn from(e: io::Error) -> Self {
        HfdError::Io(e)
    }
}

pub struct Hfd<T: Transport> {
    t: T,
}

impl<T: Transport> Hfd<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    /// Sends one request of at most 56 data bytes (`len` long) and returns the answer's data.
    fn exchange(&self, command: u8, len: usize, data: &[u8]) -> Result<Vec<u8>, HfdError> {
        let mut report = [0u8; REPORT + 1];
        let r = &mut report[1..];
        r[0] = TX;
        r[1] = command;
        r[2] = len as u8;
        r[6] = 1;
        r[HEADER..HEADER + data.len()].copy_from_slice(data);
        for _ in 0..2 {
            self.t.write(&report)?;
            let deadline = Instant::now() + REPLY_WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                let Some(reply) = self.t.read(left)? else {
                    break;
                };
                // Some systems hand the report back with its zero ID in front.
                let reply = match reply.first() {
                    Some(0) if reply.len() > REPORT => &reply[1..],
                    _ => &reply[..],
                };
                if reply.first() != Some(&NEWS)
                    && reply.len() >= HEADER + len
                    && reply[0] == RX
                    && reply[1] == command
                    && reply[3..5] == [0, 0]
                {
                    return Ok(reply[HEADER..HEADER + len].to_vec());
                }
                if left.is_zero() {
                    break;
                }
            }
        }
        Err(HfdError::NoReply)
    }

    /// Fails unless the keyboard says it is the MINI60HE MAX on its cable.
    pub fn check_product(&self) -> Result<(), HfdError> {
        let about = self.exchange(ABOUT, ABOUT_LEN, &[])?;
        match u16::from_le_bytes([about[6], about[7]]) {
            PRODUCT => Ok(()),
            other => Err(HfdError::Other(other)),
        }
    }

    fn light(&self) -> Result<Vec<u8>, HfdError> {
        let block = self.exchange(GET_LIGHT, LIGHT_LEN, &[])?;
        if block[14..16] != [0xaa, 0x55] {
            return Err(HfdError::Garbled);
        }
        Ok(block)
    }
}

fn zone(block: &[u8]) -> LightZone {
    let effect = block[0];
    let mut effects = vec![LightEffect {
        id: OFF,
        name: "Off".into(),
        color: false,
        speed: false,
        colorful: false,
        per_key: false,
    }];
    effects.extend(EFFECTS.iter().enumerate().map(|(i, name)| LightEffect {
        id: i as u8 + 1,
        name: (*name).into(),
        color: true,
        speed: i as u8 + 1 != STATIC,
        colorful: true,
        per_key: false,
    }));
    if effect == CUSTOM {
        // Shown so the page tells the truth; AnyGear doesn't offer it.
        effects.push(LightEffect {
            id: CUSTOM,
            name: "Custom (set in Aula's app)".into(),
            color: false,
            speed: false,
            colorful: false,
            per_key: false,
        });
    }
    LightZone {
        id: "keys".into(),
        effect,
        effects,
        brightness: block[9].min(BRIGHTNESS_MAX),
        brightness_max: BRIGHTNESS_MAX,
        speed: block[10].min(SPEED_MAX),
        speed_max: SPEED_MAX,
        color: [block[1], block[2], block[3]],
        colorful: block[8] != 0,
    }
}

pub fn read_all<T: Transport>(kb: &Hfd<T>) -> Result<Vec<CapabilityState>, HfdError> {
    kb.check_product()?;
    Ok(vec![CapabilityState::Lighting {
        zones: vec![zone(&kb.light()?)],
    }])
}

/// The block with this lighting, every byte AnyGear doesn't set kept.
fn with_lighting(
    block: &[u8],
    effect: u8,
    brightness: u8,
    speed: u8,
    color: [u8; 3],
    colorful: bool,
) -> Result<Vec<u8>, HfdError> {
    let known = effect == OFF || (1..=EFFECTS.len() as u8).contains(&effect);
    if !known || brightness > BRIGHTNESS_MAX || speed > SPEED_MAX {
        return Err(HfdError::Invalid);
    }
    let mut out = block.to_vec();
    out[0] = effect;
    if effect == OFF {
        return Ok(out);
    }
    out[1..4].copy_from_slice(&color);
    out[4] = 0xff;
    out[8] = u8::from(colorful);
    out[9] = brightness;
    if effect != STATIC {
        out[10] = speed;
    }
    Ok(out)
}

pub fn apply<T: Transport>(kb: &Hfd<T>, value: &CapabilityValue) -> Result<(), HfdError> {
    let CapabilityValue::Lighting {
        zone,
        effect,
        brightness,
        speed,
        color,
        colorful,
    } = value
    else {
        return Err(HfdError::Invalid);
    };
    if zone != "keys" {
        return Err(HfdError::Invalid);
    }
    kb.check_product()?;
    let block = kb.light()?;
    let new = with_lighting(&block, *effect, *brightness, *speed, *color, *colorful)?;
    kb.exchange(SET_LIGHT, LIGHT_LEN, &new)?;
    if kb.light()? != new {
        return Err(HfdError::NotKept);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn request(command: u8, len: usize, data: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; REPORT + 1];
        r[1..9].copy_from_slice(&[TX, command, len as u8, 0, 0, 0, 1, 0]);
        r[9..9 + data.len()].copy_from_slice(data);
        r
    }

    fn answer(command: u8, len: usize, data: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; REPORT];
        r[..8].copy_from_slice(&[RX, command, len as u8, 0, 0, 0, 1, 0]);
        r[8..8 + data.len()].copy_from_slice(data);
        r
    }

    fn about(pid: u16) -> Vec<u8> {
        let mut a = vec![0u8; ABOUT_LEN];
        a[4..6].copy_from_slice(&VENDOR.to_le_bytes());
        a[6..8].copy_from_slice(&pid.to_le_bytes());
        a
    }

    fn light() -> Vec<u8> {
        vec![2, 255, 0, 0, 0xff, 0, 0, 255, 0, 4, 3, 1, 0, 0, 0xaa, 0x55]
    }

    fn ask(command: u8, len: usize, data: &[u8], reply: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
        (
            request(command, len, data),
            vec![answer(command, len, reply)],
        )
    }

    #[test]
    fn reads_the_lighting_skipping_news() {
        let mut news = vec![0u8; REPORT];
        news[0] = NEWS;
        let kb = Hfd::new(MockTransport::new(vec![
            (
                request(ABOUT, ABOUT_LEN, &[]),
                vec![news, answer(ABOUT, ABOUT_LEN, &about(PRODUCT))],
            ),
            ask(GET_LIGHT, LIGHT_LEN, &[], &light()),
        ]));
        let caps = read_all(&kb).unwrap();
        let CapabilityState::Lighting { zones } = &caps[0] else {
            panic!()
        };
        let z = &zones[0];
        assert_eq!(
            (z.effect, z.brightness, z.speed, z.colorful),
            (2, 4, 3, false)
        );
        assert_eq!(z.color, [255, 0, 0]);
        assert_eq!(z.effects.len(), 20);
        assert!(kb.t.finished());
    }

    #[test]
    fn leaves_other_products_alone() {
        let kb = Hfd::new(MockTransport::new(vec![ask(
            ABOUT,
            ABOUT_LEN,
            &[],
            &about(0x1234),
        )]));
        assert!(matches!(read_all(&kb), Err(HfdError::Other(0x1234))));
        assert!(kb.t.finished());
    }

    #[test]
    fn sets_lighting_keeping_other_bytes_and_reads_back() {
        let mut new = light();
        new[0] = 5;
        new[1..4].copy_from_slice(&[0, 0, 255]);
        new[8] = 1;
        new[9] = 5;
        new[10] = 0;
        let kb = Hfd::new(MockTransport::new(vec![
            ask(ABOUT, ABOUT_LEN, &[], &about(PRODUCT)),
            ask(GET_LIGHT, LIGHT_LEN, &[], &light()),
            ask(SET_LIGHT, LIGHT_LEN, &new, &[]),
            ask(GET_LIGHT, LIGHT_LEN, &[], &new),
        ]));
        apply(
            &kb,
            &CapabilityValue::Lighting {
                zone: "keys".into(),
                effect: 5,
                brightness: 5,
                speed: 0,
                color: [0, 0, 255],
                colorful: true,
            },
        )
        .unwrap();
        assert!(kb.t.finished());
        // The second colour and direction stayed.
        assert_eq!(&new[5..8], &[0, 0, 255]);
        assert_eq!(new[11], 1);
    }

    #[test]
    fn refuses_custom_and_out_of_range() {
        assert!(with_lighting(&light(), CUSTOM, 1, 1, [0; 3], false).is_err());
        assert!(with_lighting(&light(), 2, 6, 1, [0; 3], false).is_err());
        assert!(with_lighting(&light(), 2, 1, 6, [0; 3], false).is_err());
        // Static keeps its speed; off changes nothing else.
        assert_eq!(
            with_lighting(&light(), STATIC, 1, 5, [0; 3], false).unwrap()[10],
            3
        );
        let off = with_lighting(&light(), OFF, 0, 0, [9; 3], true).unwrap();
        assert_eq!(off[1..], light()[1..]);
    }
}
