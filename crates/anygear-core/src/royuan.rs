//! Keyboards on ROYUAN's (RongYuan) firmware; so far the GamaKay LK67 (USB 0461:4002).
//!
//! Commands are 64-byte feature reports without a report ID, on the keyboard collection of
//! interface 0: the command first, then its values, and a checksum (255 minus the sum of the
//! bytes before it) at byte 7, or at byte 8 for a lighting write. The answer is the next
//! GET_FEATURE, which echoes the command. A command with bit 7 set only reads.
//!
//! Dozens of makers' keyboards share the USB ID, so AnyGear first asks which model it is (`8F`,
//! answered with a 32-bit number) and only touches 149, an LK67, and 71, which some LK67s report
//! (the HF68's number; the maker's software drives both the same way).
//!
//! Lighting (`07` writes, `87` reads): `[command, effect, 4 - speed, brightness 0-6, option in
//! the high half and colour choice in the low half, red, green, blue]`. The colour choice is 7
//! for the colour given, 6 for every colour, or 0 to 5 for one of the keyboard's own. White is
//! sent as FA FF FA.
//!
//! Sources, facts only: the maker's own software (command numbers and value ranges), and
//! sharkfin (GPL-3.0-or-later), whose issue 134 has a real LK67's answers. No firmware, reset,
//! keymap or macro commands. Lighting changes haven't been tried on a real one by AnyGear.

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue, LightEffect, LightZone};
use crate::clock;
use crate::device::DeviceInterface;
use crate::transport::Transport;

const LEN: usize = 64;
const IDENTITY: u8 = 0x8f;
const SET_LIGHT: u8 = 0x07;
const GET_LIGHT: u8 = 0x87;

const ANSWER_WAIT: Duration = Duration::from_millis(15);
/// The maker's software waits this long after a lighting write, longer on a Mac.
const WRITE_WAIT: Duration =
    Duration::from_millis(if cfg!(target_os = "macos") { 1000 } else { 100 });

/// The models AnyGear touches, by their own number.
pub const LK67: [u32; 2] = [149, 71];

pub const BRIGHTNESS_MAX: u8 = 6;
pub const SPEED_MAX: u8 = 4;
const EVERY_COLOR: u8 = 6;
const OWN_COLOR: u8 = 7;
/// What the colour choices 0 to 5 are.
const PRESETS: [[u8; 3]; 6] = [
    [255, 0, 0],
    [0, 255, 0],
    [0, 0, 255],
    [255, 0x50, 0],
    [255, 0, 255],
    [255, 255, 0],
];

const OFF: u8 = 0;
/// Effects by the keyboard's own number: name, takes a colour, takes a speed. Left out: per-key
/// colours (13) and the music and screen modes (17 to 19), which the maker's software feeds.
const EFFECTS: [(u8, &str, bool, bool); 15] = [
    (1, "Static", true, false),
    (2, "Breathing", true, true),
    (3, "Neon", false, true),
    (4, "Wave", false, true),
    (5, "Ripple", true, true),
    (6, "Raindrops", true, true),
    (7, "Snake", true, true),
    (8, "Reaction", true, true),
    (9, "Converge", true, true),
    (10, "Sine wave", true, true),
    (11, "Kaleidoscope", true, true),
    (12, "Line wave", false, true),
    (14, "Laser", true, true),
    (15, "Circle wave", true, true),
    (16, "Dazzle", true, true),
];
const LINE_WAVE: u8 = 12;

#[derive(Debug)]
pub enum RoyuanError {
    Io(io::Error),
    Garbled,
    /// Another keyboard on the same USB ID.
    OtherModel(u32),
    NotKept,
    Invalid,
}

impl fmt::Display for RoyuanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoyuanError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            RoyuanError::Garbled => write!(f, "the keyboard's answer didn't make sense; if its maker's app is open, close it and try again"),
            RoyuanError::OtherModel(id) => write!(
                f,
                "this keyboard shares the LK67's USB ID but says it is another model (number {id}), so AnyGear leaves it alone; ask for it with Report a bug"
            ),
            RoyuanError::NotKept => write!(f, "the keyboard didn't keep the change"),
            RoyuanError::Invalid => write!(f, "that isn't a setting this keyboard offers"),
        }
    }
}

impl From<io::Error> for RoyuanError {
    fn from(e: io::Error) -> Self {
        RoyuanError::Io(e)
    }
}

/// A command with its checksum at `at`, after the empty report ID.
fn request(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut r = vec![0u8; LEN + 1];
    r[1..=bytes.len()].copy_from_slice(bytes);
    let sum = r[1..=at].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    r[at + 1] = 0xff - sum;
    r
}

pub struct Royuan<T: Transport> {
    t: T,
}

impl<T: Transport> Royuan<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    fn ask(&self, command: u8) -> Result<Vec<u8>, RoyuanError> {
        self.t.send_feature(&request(&[command], 7))?;
        clock::sleep(ANSWER_WAIT);
        let reply = self.t.get_feature(0, LEN)?;
        if reply.len() < 8 || reply[0] != command {
            return Err(RoyuanError::Garbled);
        }
        Ok(reply)
    }

    pub fn identity(&self) -> Result<u32, RoyuanError> {
        let r = self.ask(IDENTITY)?;
        Ok(u32::from_le_bytes([r[1], r[2], r[3], r[4]]))
    }

    fn check_model(&self) -> Result<(), RoyuanError> {
        match self.identity()? {
            id if LK67.contains(&id) => Ok(()),
            id => Err(RoyuanError::OtherModel(id)),
        }
    }

    /// Effect, speed as sent, brightness, option and colour choice, colour.
    fn light(&self) -> Result<[u8; 7], RoyuanError> {
        let r = self.ask(GET_LIGHT)?;
        let mut out = [0u8; 7];
        out.copy_from_slice(&r[1..8]);
        Ok(out)
    }
}

/// The keyboard collection of interface 0, or of whichever interface has one.
pub fn collection(interfaces: &[DeviceInterface]) -> Option<&DeviceInterface> {
    interfaces
        .iter()
        .filter(|i| (i.usage_page, i.usage) == (0x01, 0x06))
        .min_by_key(|i| i.interface_number)
}

fn effect(id: u8, name: &str, color: bool, speed: bool) -> LightEffect {
    LightEffect {
        id,
        name: name.into(),
        color,
        speed,
        colorful: color,
        per_key: false,
    }
}

fn zone(light: [u8; 7]) -> LightZone {
    let [now, speed, brightness, choice, r, g, b] = light;
    let mut effects = vec![effect(OFF, "Off", false, false)];
    effects.extend(EFFECTS.iter().map(|(id, n, c, s)| effect(*id, n, *c, *s)));
    let known = EFFECTS.iter().any(|(id, ..)| *id == now);
    if !known && now != OFF {
        // Shown so the page tells the truth; AnyGear doesn't offer it.
        effects.push(effect(now, "Custom (set in the maker's app)", false, false));
    }
    let choice = choice & 0x0f;
    let color = match PRESETS.get(usize::from(choice)) {
        Some(preset) if known => *preset,
        _ if [r, g, b] == [0xfa, 0xff, 0xfa] => [255, 255, 255],
        _ => [r, g, b],
    };
    LightZone {
        id: "keys".into(),
        effect: now,
        effects,
        // Off has no brightness of its own: turning the lights on starts at full.
        brightness: if known {
            brightness.min(BRIGHTNESS_MAX)
        } else {
            BRIGHTNESS_MAX
        },
        brightness_max: BRIGHTNESS_MAX,
        speed: SPEED_MAX.saturating_sub(speed),
        speed_max: SPEED_MAX,
        color,
        colorful: known && choice == EVERY_COLOR,
    }
}

pub fn read_all<T: Transport>(kb: &Royuan<T>) -> Result<Vec<CapabilityState>, RoyuanError> {
    kb.check_model()?;
    Ok(vec![CapabilityState::Lighting {
        zones: vec![zone(kb.light()?)],
    }])
}

pub fn apply<T: Transport>(kb: &Royuan<T>, value: &CapabilityValue) -> Result<(), RoyuanError> {
    let CapabilityValue::Lighting {
        zone,
        effect,
        brightness,
        speed,
        color,
        colorful,
    } = value
    else {
        return Err(RoyuanError::Invalid);
    };
    if zone != "keys" || *brightness > BRIGHTNESS_MAX || *speed > SPEED_MAX {
        return Err(RoyuanError::Invalid);
    }
    let known = EFFECTS.iter().find(|(id, ..)| id == effect);
    if known.is_none() && *effect != OFF {
        return Err(RoyuanError::Invalid);
    }
    kb.check_model()?;
    let now = kb.light()?;
    // The direction, kept while the effect stays the same.
    let option = if now[0] == *effect { now[3] & 0xf0 } else { 0 };
    let choice = match known {
        Some((LINE_WAVE, ..)) => EVERY_COLOR,
        Some((_, _, true, _)) if *colorful => EVERY_COLOR,
        _ => OWN_COLOR,
    };
    let [r, g, b] = match *color {
        [255, 255, 255] => [0xfa, 0xff, 0xfa],
        c => c,
    };
    // As the maker's software sends them: a still effect has speed 0, off has no brightness.
    let speed = if known.is_some_and(|(.., speed)| *speed) {
        *speed
    } else {
        0
    };
    let brightness = if *effect == OFF { 0 } else { *brightness };
    let light = [
        *effect,
        SPEED_MAX - speed,
        brightness,
        option | choice,
        r,
        g,
        b,
    ];
    let mut command = vec![SET_LIGHT];
    command.extend(light);
    kb.t.send_feature(&request(&command, 8))?;
    clock::sleep(WRITE_WAIT);
    let kept = kb.light()?;
    if kept[0] != light[0] || (*effect != OFF && kept[2] != light[2]) {
        return Err(RoyuanError::NotKept);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn reply(bytes: &[u8]) -> Vec<u8> {
        let mut r = bytes.to_vec();
        r.resize(LEN, 0);
        r
    }

    type Script = Vec<(Vec<u8>, Vec<Vec<u8>>)>;

    fn identify(id: u8) -> Script {
        vec![(
            request(&[IDENTITY], 7),
            // A real LK67's answer (sharkfin issue 134), with the number swapped in.
            vec![reply(&[0x8f, id, 0, 0, 0, 0, 0, 0x70])],
        )]
    }

    fn lit(light: [u8; 7]) -> Script {
        let mut r = vec![GET_LIGHT];
        r.extend(light);
        vec![(request(&[GET_LIGHT], 7), vec![reply(&r)])]
    }

    fn keyboard(scripts: Vec<Script>) -> Royuan<MockTransport> {
        Royuan::new(MockTransport::new(scripts.concat()))
    }

    fn lighting(effect: u8, color: [u8; 3], colorful: bool) -> CapabilityValue {
        CapabilityValue::Lighting {
            zone: "keys".into(),
            effect,
            brightness: 5,
            speed: 3,
            color,
            colorful,
        }
    }

    #[test]
    fn checksums_as_the_keyboard_expects() {
        let r = request(&[0x8f], 7);
        assert_eq!((r.len(), r[1], r[8]), (65, 0x8f, 0x70));
        let r = request(&[7, 1, 4, 6, 7, 255, 0, 0], 8);
        assert_eq!(r[9], 0xff - (7u8 + 1 + 4 + 6 + 7).wrapping_add(255));
    }

    #[test]
    fn reads_a_real_lk67() {
        let kb = keyboard(vec![
            identify(149),
            lit([0x0d, 0x03, 0x04, 0, 0, 0xc8, 0xc8]),
        ]);
        let caps = read_all(&kb).unwrap();
        let CapabilityState::Lighting { zones } = &caps[0] else {
            panic!()
        };
        // Its own per-key colours: named, not offered otherwise.
        assert_eq!(zones[0].effect, 13);
        assert_eq!(zones[0].effects.last().unwrap().id, 13);
        assert_eq!(zones[0].color, [0, 0xc8, 0xc8]);
        assert!(kb.t.finished());
    }

    #[test]
    fn reads_colours_and_speed() {
        let z = zone([2, 1, 5, 7, 0xfa, 0xff, 0xfa]);
        assert_eq!(
            (z.speed, z.brightness, z.color, z.colorful),
            (3, 5, [255; 3], false)
        );
        assert!(zone([2, 1, 5, 6, 1, 2, 3]).colorful);
        assert_eq!(zone([2, 1, 5, 3, 1, 2, 3]).color, [255, 0x50, 0]);
        assert_eq!(zone([2, 9, 9, 7, 1, 2, 3]).speed, 0);
    }

    #[test]
    fn leaves_other_keyboards_alone() {
        let kb = keyboard(vec![identify(50)]);
        assert!(matches!(read_all(&kb), Err(RoyuanError::OtherModel(50))));
        let kb = keyboard(vec![identify(50)]);
        assert!(matches!(
            apply(&kb, &lighting(1, [1, 2, 3], false)),
            Err(RoyuanError::OtherModel(50))
        ));
        assert!(kb.t.finished());
    }

    #[test]
    fn sets_the_lighting_and_keeps_the_direction() {
        let write = |light: [u8; 7]| {
            let mut c = vec![SET_LIGHT];
            c.extend(light);
            vec![(request(&c, 8), vec![])]
        };
        for (before, value, sent) in [
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(7, [255; 3], false),
                [7, 1, 5, 0x17, 0xfa, 0xff, 0xfa],
            ),
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(2, [1, 2, 3], true),
                [2, 1, 5, 6, 1, 2, 3],
            ),
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(1, [1, 2, 3], false),
                [1, 4, 5, 7, 1, 2, 3],
            ),
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(12, [1, 2, 3], false),
                [12, 1, 5, 6, 1, 2, 3],
            ),
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(0, [1, 2, 3], false),
                [0, 4, 0, 7, 1, 2, 3],
            ),
        ] {
            let kb = keyboard(vec![identify(71), lit(before), write(sent), lit(sent)]);
            apply(&kb, &value).unwrap();
            assert!(kb.t.finished());
        }
    }

    #[test]
    fn says_when_a_change_was_not_kept() {
        let before = [1, 4, 6, 7, 1, 2, 3];
        let mut c = vec![SET_LIGHT];
        c.extend([2, 1, 5, 7, 1, 2, 3]);
        let kb = keyboard(vec![
            identify(149),
            lit(before),
            vec![(request(&c, 8), vec![])],
            lit(before),
        ]);
        assert!(matches!(
            apply(&kb, &lighting(2, [1, 2, 3], false)),
            Err(RoyuanError::NotKept)
        ));
    }

    #[test]
    fn refuses_what_it_does_not_offer() {
        for bad in [13, 17, 19, 200] {
            let kb = keyboard(vec![]);
            assert!(matches!(
                apply(&kb, &lighting(bad, [0; 3], false)),
                Err(RoyuanError::Invalid)
            ));
        }
    }

    #[test]
    fn picks_the_first_interface_with_a_keyboard() {
        let i = |usage_page, usage, interface_number| DeviceInterface {
            usage_page,
            usage,
            interface_number,
            path: String::new(),
        };
        let all = [i(1, 6, 1), i(0xffff, 1, 0), i(1, 6, 0)];
        assert_eq!(collection(&all).unwrap().interface_number, 0);
        assert!(collection(&all[1..2]).is_none());
    }
}
