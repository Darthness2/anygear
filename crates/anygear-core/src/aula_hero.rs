//! Aula's Hall-effect keyboards on Bytech's "v3 wired" protocol (USB 372E:103E: the HERO 68 HE
//! and the boards that share its ID).
//!
//! Everything is report 9, 63 bytes after the ID, both ways, on the vendor collection (usage
//! page 0xFF60, usage 0x61): `[command, setting, 0, packets (1), packet (0), length, data (56
//! bytes), check]`, where `check` is 255 minus the low byte of 9 plus the 62 bytes before it. The
//! keyboard answers on input report 9 with the same first five bytes and its data from byte 6.
//!
//! - `82 01`: the model, 6 bytes (a 48-bit number). Several models share the USB ID, so AnyGear
//!   only touches the ones listed in `MODELS`.
//! - `04 id ...` writes a setting and `84 id` reads it back. `01` is the main lighting, 7 bytes:
//!   effect (0 off, 1-18, 19 the keyboard's own per-key colours), colour mode (7 every colour, 0
//!   the one colour), red, green, blue, brightness 0-20, speed 0-4. In every-colour mode the
//!   keyboard keeps the colour it had. `18` is the debounce filter, 0 or 1.
//!
//! Settings are kept as soon as they're written; there is no separate save.
//!
//! Source, facts only: b9rnardo/aula-hero68-webdriver (GPL-3.0), whose author read the official
//! web driver and tried these frames on a real HERO 68 HE, turning the debounce filter off and on
//! again. Nobody has tried AnyGear with one yet. No firmware, reset, calibration or macro
//! commands, on purpose.

use std::fmt;
use std::io;
use std::time::{Duration, Instant};

use crate::capability::{CapabilityState, CapabilityValue, LightEffect, LightZone};
use crate::transport::Transport;

pub const VENDOR: u16 = 0x372e;
/// The configuration collection.
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff60, 0x61, Some(REPORT))];

const REPORT: u8 = 9;
const FRAME: usize = 63;
const DATA: usize = 6;

const REPLY_WAIT: Duration = Duration::from_millis(500);

const INFO: u8 = 0x82;
const MODEL: u8 = 0x01;
const SET: u8 = 0x04;
const GET: u8 = 0x84;
const LIGHT: u8 = 0x01;
const DEBOUNCE: u8 = 0x18;

/// The models AnyGear knows on this USB ID, by what they answer to `82 01`.
pub const MODELS: [(u64, &str); 13] = [
    (0x1100_0000_0003, "HERO 68 HE"),
    (0x1100_0000_001a, "HERO 68 HE NEO"),
    (0x1100_0000_0028, "HERO 68 HE JIS"),
    (0x1100_0000_0014, "HERO 68 AIR"),
    (0x1100_0000_000f, "HERO 68 MINI"),
    (0x1100_0000_0015, "WIN68HE Ultra"),
    (0x1200_0000_0001, "HERO 68 HE wireless"),
    (0x1400_0000_0003, "HERO 68 HE wireless"),
    (0x1200_0000_0010, "HERO 68 XS"),
    (0x1100_0000_0005, "HERO 84 HE"),
    (0x1100_0000_0016, "HERO 87 HE"),
    (0x1100_0000_0012, "HERO 99"),
    (0x1100_0000_003f, "HERO 99 HE"),
];

const EFFECTS: [&str; 18] = [
    "Static",
    "Breathing",
    "Neon",
    "Burst",
    "Rain",
    "Rainbow roulette",
    "Key ripples",
    "Starry",
    "Snow trail",
    "Continuous flow",
    "Drift",
    "Shadow",
    "Sine wave",
    "Scan",
    "Windmill",
    "Colour waterfall",
    "Blossom",
    "Storm",
];
const OFF: u8 = 0;
const STATIC: u8 = 1;
/// The keyboard's own per-key colours, set in Aula's app. AnyGear shows it but doesn't offer it.
const CUSTOM: u8 = 19;
pub const BRIGHTNESS_MAX: u8 = 20;
pub const SPEED_MAX: u8 = 4;
const EVERY_COLOUR: u8 = 7;

#[derive(Debug)]
pub enum HeroError {
    Io(io::Error),
    NoReply,
    /// The keyboard said it is a model AnyGear doesn't know.
    Unknown(u64),
    NotKept,
    Invalid,
}

impl fmt::Display for HeroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeroError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            HeroError::NoReply => write!(
                f,
                "the keyboard didn't answer; if Aula's app or web driver is open, close it and try again"
            ),
            HeroError::Unknown(id) => write!(
                f,
                "this keyboard shares the HERO 68's chip but says it is a model AnyGear doesn't know yet ({id:012x}), so AnyGear leaves it alone; ask for it with Report a bug"
            ),
            HeroError::NotKept => write!(f, "the keyboard didn't keep the change"),
            HeroError::Invalid => write!(f, "that isn't a setting this keyboard offers"),
        }
    }
}

impl From<io::Error> for HeroError {
    fn from(e: io::Error) -> Self {
        HeroError::Io(e)
    }
}

/// One report 9, with its ID: `[9, command, setting, 0, 1, 0, length, data..., check]`.
fn frame(command: u8, setting: u8, length: u8, data: &[u8]) -> [u8; FRAME + 1] {
    let mut r = [0u8; FRAME + 1];
    r[0] = REPORT;
    r[1] = command;
    r[2] = setting;
    r[4] = 1;
    r[6] = length;
    r[1 + DATA..1 + DATA + data.len()].copy_from_slice(data);
    r[FRAME] = check(&r[..FRAME]);
    r
}

/// 255 minus the low byte of the sum of the report ID and the 62 bytes after it.
fn check(bytes: &[u8]) -> u8 {
    0xff - bytes.iter().fold(0u8, |s, b| s.wrapping_add(*b))
}

pub struct Hero<T: Transport> {
    t: T,
}

impl<T: Transport> Hero<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    /// Sends a frame and returns the 56 data bytes of its answer, asking once more if none comes.
    fn exchange(
        &self,
        command: u8,
        setting: u8,
        length: u8,
        data: &[u8],
    ) -> Result<Vec<u8>, HeroError> {
        let report = frame(command, setting, length, data);
        for _ in 0..2 {
            self.t.write(&report)?;
            let deadline = Instant::now() + REPLY_WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                let Some(reply) = self.t.read(left)? else {
                    break;
                };
                // Some systems hand the report back without its ID.
                let reply = match reply.first() {
                    Some(&REPORT) if reply.len() > FRAME - 1 => &reply[1..],
                    _ => &reply[..],
                };
                if reply.len() >= FRAME - 1 && reply[..5] == report[1..6] {
                    return Ok(reply[DATA..FRAME - 1].to_vec());
                }
                if left.is_zero() {
                    break;
                }
            }
        }
        Err(HeroError::NoReply)
    }

    /// The model number the keyboard gives.
    pub fn model(&self) -> Result<u64, HeroError> {
        let data = self.exchange(INFO, MODEL, 6, &[])?;
        Ok(data[..6].iter().fold(0u64, |n, b| n << 8 | u64::from(*b)))
    }

    /// Fails unless the keyboard is a model AnyGear knows.
    pub fn check_model(&self) -> Result<&'static str, HeroError> {
        let id = self.model()?;
        MODELS
            .iter()
            .find(|(m, _)| *m == id)
            .map(|(_, name)| *name)
            .ok_or(HeroError::Unknown(id))
    }

    fn get(&self, setting: u8, length: u8) -> Result<Vec<u8>, HeroError> {
        self.exchange(GET, setting, length, &[])
    }

    fn set(&self, setting: u8, data: &[u8]) -> Result<(), HeroError> {
        self.exchange(SET, setting, data.len() as u8, data)
            .map(|_| ())
    }
}

/// The main lighting as the keyboard keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Light {
    effect: u8,
    every_colour: bool,
    color: [u8; 3],
    brightness: u8,
    speed: u8,
}

impl Light {
    fn from_bytes(d: &[u8]) -> Self {
        Light {
            effect: d[0],
            every_colour: d[1] == EVERY_COLOUR,
            color: [d[2], d[3], d[4]],
            brightness: d[5],
            speed: d[6],
        }
    }

    fn bytes(&self) -> [u8; 7] {
        let mode = if self.every_colour { EVERY_COLOUR } else { 0 };
        let [r, g, b] = self.color;
        [self.effect, mode, r, g, b, self.brightness, self.speed]
    }

    /// The same as far as the keyboard is concerned: in every-colour mode it keeps its old colour.
    fn kept_as(&self, read: &Light) -> bool {
        Light {
            color: read.color,
            ..*self
        } == *read
            && (self.every_colour || self.color == read.color)
    }
}

fn zone(light: &Light) -> LightZone {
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
    if light.effect == CUSTOM {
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
        effect: light.effect,
        effects,
        brightness: light.brightness.min(BRIGHTNESS_MAX),
        brightness_max: BRIGHTNESS_MAX,
        speed: light.speed.min(SPEED_MAX),
        speed_max: SPEED_MAX,
        color: light.color,
        colorful: light.every_colour,
    }
}

pub fn read_all<T: Transport>(
    kb: &Hero<T>,
    debounce: bool,
) -> Result<Vec<CapabilityState>, HeroError> {
    kb.check_model()?;
    let light = Light::from_bytes(&kb.get(LIGHT, 0)?);
    let mut caps = vec![CapabilityState::Lighting {
        zones: vec![zone(&light)],
    }];
    if debounce {
        caps.push(CapabilityState::Debounce {
            enabled: kb.get(DEBOUNCE, 1)?[0] == 1,
        });
    }
    Ok(caps)
}

pub fn apply<T: Transport>(kb: &Hero<T>, value: &CapabilityValue) -> Result<(), HeroError> {
    match value {
        CapabilityValue::Lighting {
            zone,
            effect,
            brightness,
            speed,
            color,
            colorful,
        } => {
            let known = *effect == OFF || (1..=EFFECTS.len() as u8).contains(effect);
            if zone != "keys" || !known || *brightness > BRIGHTNESS_MAX || *speed > SPEED_MAX {
                return Err(HeroError::Invalid);
            }
            kb.check_model()?;
            let old = Light::from_bytes(&kb.get(LIGHT, 0)?);
            let new = Light {
                effect: *effect,
                every_colour: *colorful,
                color: *color,
                brightness: *brightness,
                // Static has no speed: keep what the keyboard had.
                speed: if *effect == STATIC { old.speed } else { *speed },
            };
            kb.set(LIGHT, &new.bytes())?;
            if !new.kept_as(&Light::from_bytes(&kb.get(LIGHT, 0)?)) {
                return Err(HeroError::NotKept);
            }
            Ok(())
        }
        CapabilityValue::Debounce(on) => {
            kb.check_model()?;
            kb.set(DEBOUNCE, &[u8::from(*on)])?;
            if (kb.get(DEBOUNCE, 1)?[0] == 1) != *on {
                return Err(HeroError::NotKept);
            }
            Ok(())
        }
        _ => Err(HeroError::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    /// What the keyboard sends back: the request's first five bytes, a length and the data.
    fn answer(request: &[u8], length: u8, data: &[u8]) -> Vec<u8> {
        let mut r = [0u8; FRAME + 1];
        r[..6].copy_from_slice(&request[..6]);
        r[6] = length;
        r[1 + DATA..1 + DATA + data.len()].copy_from_slice(data);
        r[FRAME] = check(&r[..FRAME]);
        r.to_vec()
    }

    fn ask(
        command: u8,
        setting: u8,
        length: u8,
        data: &[u8],
        reply: &[u8],
    ) -> (Vec<u8>, Vec<Vec<u8>>) {
        let req = frame(command, setting, length, data).to_vec();
        let a = answer(&req, reply.len() as u8, reply);
        (req, vec![a])
    }

    const HE: [u8; 6] = [0x11, 0, 0, 0, 0, 0x03];
    const LIGHT_NOW: [u8; 7] = [2, 0, 255, 0, 0, 12, 3];

    #[test]
    fn frames_match_the_official_driver() {
        // The model question as captured from Aula's web driver.
        let f = frame(INFO, MODEL, 6, &[]);
        assert_eq!(&f[..7], &[9, 0x82, 1, 0, 1, 0, 6]);
        assert_eq!(f[FRAME], 0x6c);
        let f = frame(SET, DEBOUNCE, 1, &[1]);
        assert_eq!(&f[1..8], &[4, 0x18, 0, 1, 0, 1, 1]);
    }

    #[test]
    fn reads_lighting_and_debounce() {
        let kb = Hero::new(MockTransport::new(vec![
            ask(INFO, MODEL, 6, &[], &HE),
            ask(GET, LIGHT, 0, &[], &LIGHT_NOW),
            ask(GET, DEBOUNCE, 1, &[], &[1]),
        ]));
        let caps = read_all(&kb, true).unwrap();
        let CapabilityState::Lighting { zones } = &caps[0] else {
            panic!()
        };
        let z = &zones[0];
        assert_eq!(
            (z.effect, z.brightness, z.speed, z.colorful),
            (2, 12, 3, false)
        );
        assert_eq!(z.color, [255, 0, 0]);
        assert_eq!(z.effects.len(), 19);
        assert_eq!(caps[1], CapabilityState::Debounce { enabled: true });
        assert!(kb.t.finished());
    }

    #[test]
    fn leaves_unknown_models_alone() {
        let kb = Hero::new(MockTransport::new(vec![ask(
            INFO,
            MODEL,
            6,
            &[],
            &[0x11, 0, 0, 0, 0, 0x77],
        )]));
        assert!(matches!(
            read_all(&kb, true),
            Err(HeroError::Unknown(0x1100_0000_0077))
        ));
        assert!(kb.t.finished());
    }

    #[test]
    fn sets_lighting_and_reads_it_back() {
        let new = [5, 7, 0, 0, 255, 20, 1];
        // In every-colour mode the keyboard keeps its old colour.
        let kept = [5, 7, 255, 0, 0, 20, 1];
        let kb = Hero::new(MockTransport::new(vec![
            ask(INFO, MODEL, 6, &[], &HE),
            ask(GET, LIGHT, 0, &[], &LIGHT_NOW),
            ask(SET, LIGHT, 7, &new, &new),
            ask(GET, LIGHT, 0, &[], &kept),
        ]));
        apply(
            &kb,
            &CapabilityValue::Lighting {
                zone: "keys".into(),
                effect: 5,
                brightness: 20,
                speed: 1,
                color: [0, 0, 255],
                colorful: true,
            },
        )
        .unwrap();
        assert!(kb.t.finished());
    }

    #[test]
    fn static_keeps_its_speed_and_bad_values_are_refused() {
        let new = [1, 0, 1, 2, 3, 4, 3];
        let kb = Hero::new(MockTransport::new(vec![
            ask(INFO, MODEL, 6, &[], &HE),
            ask(GET, LIGHT, 0, &[], &LIGHT_NOW),
            ask(SET, LIGHT, 7, &new, &new),
            ask(GET, LIGHT, 0, &[], &new),
        ]));
        let light = |effect, brightness| CapabilityValue::Lighting {
            zone: "keys".into(),
            effect,
            brightness,
            speed: 0,
            color: [1, 2, 3],
            colorful: false,
        };
        apply(&kb, &light(1, 4)).unwrap();
        assert!(kb.t.finished());
        assert!(matches!(apply(&kb, &light(19, 4)), Err(HeroError::Invalid)));
        assert!(matches!(apply(&kb, &light(1, 21)), Err(HeroError::Invalid)));
    }

    #[test]
    fn turns_debounce_off_and_notices_when_it_stays_on() {
        let kb = Hero::new(MockTransport::new(vec![
            ask(INFO, MODEL, 6, &[], &HE),
            ask(SET, DEBOUNCE, 1, &[0], &[0]),
            ask(GET, DEBOUNCE, 1, &[], &[0]),
            ask(INFO, MODEL, 6, &[], &HE),
            ask(SET, DEBOUNCE, 1, &[0], &[0]),
            ask(GET, DEBOUNCE, 1, &[], &[1]),
        ]));
        apply(&kb, &CapabilityValue::Debounce(false)).unwrap();
        assert!(matches!(
            apply(&kb, &CapabilityValue::Debounce(false)),
            Err(HeroError::NotKept)
        ));
        assert!(kb.t.finished());
    }
}
