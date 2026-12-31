//! Keyboards on ROYUAN's (RongYuan) firmware; so far the GamaKay LK67 (USB 0461:4002, or
//! 3151:4003 after GamaKay's October 2026 firmware update).
//!
//! Commands are 64-byte feature reports without a report ID, on the keyboard collection of
//! interface 0: the command first, then its values, and a checksum (255 minus the sum of the
//! bytes before it) at byte 7, or at byte 8 for a lighting write. The answer is the next
//! GET_FEATURE, which echoes the command. A command with bit 7 set only reads.
//!
//! Dozens of makers' keyboards share the USB IDs, so AnyGear first asks which model it is (`8F`,
//! answered with a 32-bit number) and only touches 149, an LK67, 71, which some LK67s report
//! (the HF68's number; the maker's software drives both the same way), and 290, an LK67 with the
//! October 2026 firmware.
//!
//! After a write the keyboard saves to its flash. A request in that time stalls its settings
//! until it is unplugged (it keeps typing), so nothing is sent for `COMMIT_WAIT`.
//!
//! Lighting (`07` writes, `87` reads): `[command, effect, 4 - speed, brightness 0-4, option in
//! the high half and colour choice in the low half, red, green, blue]`. The colour choice is 7
//! for the colour given, 6 for every colour, or 0 to 5 for one of the keyboard's own. White is
//! sent as FA FF FA. The October 2026 firmware takes 5 - speed, 8 for every colour, and white as
//! FA FA FA. The maker's software goes to brightness 6, but 5 turned a real LK67's lights off.
//!
//! Sources, facts only: the maker's own software (command numbers and value ranges), sharkfin
//! (GPL-3.0-or-later), whose issue 134 has a real LK67's answers, and lk67ctl
//! (GPL-3.0-or-later), whose author measured the flash wait, the brightness and the new firmware
//! on a real one. No firmware, reset, keymap or macro commands. Lighting changes haven't been
//! tried on a real one by AnyGear.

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
/// How long the keyboard is left alone after a write while it saves (lk67ctl's safe value).
const COMMIT_WAIT: Duration = Duration::from_millis(1500);

pub const BRIGHTNESS_MAX: u8 = 4;
pub const SPEED_MAX: u8 = 4;
const OWN_COLOR: u8 = 7;

/// How a firmware writes down its lighting.
#[derive(Debug, PartialEq)]
struct Firmware {
    /// The speed byte for speed 0; it counts down from there.
    slowest: u8,
    /// The colour choice for every colour.
    every_color: u8,
    white: [u8; 3],
    /// What the colour choices from 0 up are.
    presets: &'static [[u8; 3]],
}

const FIRST: Firmware = Firmware {
    slowest: 4,
    every_color: 6,
    white: [0xfa, 0xff, 0xfa],
    presets: &[
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255, 0x50, 0],
        [255, 0, 255],
        [255, 255, 0],
    ],
};

/// GamaKay's October 2026 update.
const OCTOBER_2026: Firmware = Firmware {
    slowest: 5,
    every_color: 8,
    white: [0xfa; 3],
    presets: &[
        [255, 0, 0],
        [255, 0x80, 0],
        [255, 255, 0],
        [0, 255, 0],
        [0, 255, 255],
        [0, 0, 255],
        [255, 0, 255],
    ],
};

/// The models AnyGear touches, by their own number.
fn firmware(model: u32) -> Option<&'static Firmware> {
    match model {
        149 | 71 => Some(&FIRST),
        290 => Some(&OCTOBER_2026),
        _ => None,
    }
}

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
            RoyuanError::Io(e) => write!(f, "couldn't talk to the keyboard ({e}). Unplug it, plug it back in and try again"),
            RoyuanError::Garbled => write!(f, "the keyboard's answer didn't make sense; if its maker's app is open, close it, then unplug the keyboard and plug it back in"),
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
    commit_wait: Duration,
}

impl<T: Transport> Royuan<T> {
    pub fn new(t: T) -> Self {
        Self {
            t,
            commit_wait: COMMIT_WAIT,
        }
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

    fn firmware(&self) -> Result<&'static Firmware, RoyuanError> {
        let id = self.identity()?;
        firmware(id).ok_or(RoyuanError::OtherModel(id))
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

fn zone(fw: &Firmware, light: [u8; 7]) -> LightZone {
    let [now, speed, brightness, choice, r, g, b] = light;
    let mut effects = vec![effect(OFF, "Off", false, false)];
    effects.extend(EFFECTS.iter().map(|(id, n, c, s)| effect(*id, n, *c, *s)));
    let known = EFFECTS.iter().any(|(id, ..)| *id == now);
    if !known && now != OFF {
        // Shown so the page tells the truth; AnyGear doesn't offer it.
        effects.push(effect(now, "Custom (set in the maker's app)", false, false));
    }
    let choice = choice & 0x0f;
    let color = match fw.presets.get(usize::from(choice)) {
        Some(preset) if known => *preset,
        _ if [r, g, b] == fw.white => [255, 255, 255],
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
        speed: fw.slowest.saturating_sub(speed).min(SPEED_MAX),
        speed_max: SPEED_MAX,
        color,
        colorful: known && choice == fw.every_color,
    }
}

pub fn read_all<T: Transport>(kb: &Royuan<T>) -> Result<Vec<CapabilityState>, RoyuanError> {
    let fw = kb.firmware()?;
    Ok(vec![CapabilityState::Lighting {
        zones: vec![zone(fw, kb.light()?)],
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
    if zone != "keys" || *speed > SPEED_MAX {
        return Err(RoyuanError::Invalid);
    }
    let known = EFFECTS.iter().find(|(id, ..)| id == effect);
    if known.is_none() && *effect != OFF {
        return Err(RoyuanError::Invalid);
    }
    let fw = kb.firmware()?;
    let now = kb.light()?;
    // The direction, kept while the effect stays the same.
    let option = if now[0] == *effect { now[3] & 0xf0 } else { 0 };
    let choice = match known {
        Some((LINE_WAVE, ..)) => fw.every_color,
        Some((_, _, true, _)) if *colorful => fw.every_color,
        _ => OWN_COLOR,
    };
    let [r, g, b] = match *color {
        [255, 255, 255] => fw.white,
        c => c,
    };
    // As the maker's software sends them: a still effect has speed 0, off has no brightness.
    let speed = if known.is_some_and(|(.., speed)| *speed) {
        *speed
    } else {
        0
    };
    let brightness = if *effect == OFF {
        0
    } else {
        // Profiles saved by AnyGear 0.8.10 to 0.8.12 can hold 5 or 6.
        (*brightness).min(BRIGHTNESS_MAX)
    };
    let light = [
        *effect,
        fw.slowest - speed,
        brightness,
        option | choice,
        r,
        g,
        b,
    ];
    let mut command = vec![SET_LIGHT];
    command.extend(light);
    kb.t.send_feature(&request(&command, 8))?;
    clock::sleep(kb.commit_wait);
    let kept = kb.light()?;
    if kept[0] != light[0] || (*effect != OFF && kept[2] != light[2]) {
        return Err(RoyuanError::NotKept);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Instant;

    use super::*;
    use crate::transport::MockTransport;

    fn reply(bytes: &[u8]) -> Vec<u8> {
        let mut r = bytes.to_vec();
        r.resize(LEN, 0);
        r
    }

    type Script = Vec<(Vec<u8>, Vec<Vec<u8>>)>;

    fn identify(id: u32) -> Script {
        let [a, b, c, d] = id.to_le_bytes();
        vec![(
            request(&[IDENTITY], 7),
            // A real LK67's answer (sharkfin issue 134), with the number swapped in.
            vec![reply(&[0x8f, a, b, c, d, 0, 0, 0x70])],
        )]
    }

    fn lit(light: [u8; 7]) -> Script {
        let mut r = vec![GET_LIGHT];
        r.extend(light);
        vec![(request(&[GET_LIGHT], 7), vec![reply(&r)])]
    }

    fn keyboard(scripts: Vec<Script>) -> Royuan<MockTransport> {
        Royuan {
            t: MockTransport::new(scripts.concat()),
            commit_wait: Duration::ZERO,
        }
    }

    fn lighting(effect: u8, color: [u8; 3], colorful: bool) -> CapabilityValue {
        CapabilityValue::Lighting {
            zone: "keys".into(),
            effect,
            brightness: 3,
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
        let z = zone(&FIRST, [2, 1, 3, 7, 0xfa, 0xff, 0xfa]);
        assert_eq!(
            (z.speed, z.brightness, z.color, z.colorful),
            (3, 3, [255; 3], false)
        );
        assert!(zone(&FIRST, [2, 1, 3, 6, 1, 2, 3]).colorful);
        assert_eq!(zone(&FIRST, [2, 1, 3, 3, 1, 2, 3]).color, [255, 0x50, 0]);
        assert_eq!(zone(&FIRST, [2, 9, 9, 7, 1, 2, 3]).speed, 0);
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
                [7, 1, 3, 0x17, 0xfa, 0xff, 0xfa],
            ),
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(2, [1, 2, 3], true),
                [2, 1, 3, 6, 1, 2, 3],
            ),
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(1, [1, 2, 3], false),
                [1, 4, 3, 7, 1, 2, 3],
            ),
            (
                [7, 0, 6, 0x17, 9, 9, 9],
                lighting(12, [1, 2, 3], false),
                [12, 1, 3, 6, 1, 2, 3],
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
        c.extend([2, 1, 3, 7, 1, 2, 3]);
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

    #[test]
    fn speaks_the_october_2026_firmware() {
        let before = [4, 2, 4, 0x18, 1, 2, 3];
        let z = zone(&OCTOBER_2026, before);
        assert_eq!((z.speed, z.brightness, z.colorful), (3, 4, true));
        assert_eq!(zone(&OCTOBER_2026, [1, 5, 4, 7, 0xfa, 0xfa, 0xfa]).speed, 0);
        for (value, sent) in [
            (lighting(2, [1, 2, 3], true), [2, 2, 3, 8, 1, 2, 3]),
            (lighting(1, [255; 3], false), [1, 5, 3, 7, 0xfa, 0xfa, 0xfa]),
        ] {
            let mut c = vec![SET_LIGHT];
            c.extend(sent);
            let kb = keyboard(vec![
                identify(290),
                lit(before),
                vec![(request(&c, 8), vec![])],
                lit(sent),
            ]);
            apply(&kb, &value).unwrap();
            assert!(kb.t.finished());
        }
    }

    #[test]
    fn never_sends_a_brightness_that_turns_the_lights_off() {
        // A real LK67 holds 5 when its lights are dark.
        assert_eq!(zone(&FIRST, [1, 4, 5, 7, 0x95, 7, 0xe1]).brightness, 4);
        let sent = [1, 4, 4, 7, 1, 2, 3];
        let mut c = vec![SET_LIGHT];
        c.extend(sent);
        let kb = keyboard(vec![
            identify(149),
            lit(sent),
            vec![(request(&c, 8), vec![])],
            lit(sent),
        ]);
        let CapabilityValue::Lighting { zone, .. } = lighting(1, [1, 2, 3], false) else {
            panic!()
        };
        let old_profile = CapabilityValue::Lighting {
            zone,
            effect: 1,
            brightness: 6,
            speed: 0,
            color: [1, 2, 3],
            colorful: false,
        };
        apply(&kb, &old_profile).unwrap();
        assert!(kb.t.finished());
    }

    /// Stalls for good when anything is asked while it saves a change, as a real LK67 does.
    struct Saving {
        light: Mutex<[u8; 7]>,
        asked: Mutex<u8>,
        wrote: Mutex<Option<Instant>>,
        stalled: Mutex<bool>,
    }

    impl Saving {
        fn check(&self) -> io::Result<()> {
            let saving = self
                .wrote
                .lock()
                .unwrap()
                .is_some_and(|at| at.elapsed() < Duration::from_millis(1000));
            let mut stalled = self.stalled.lock().unwrap();
            *stalled |= saving;
            if *stalled {
                return Err(io::Error::other("stalled"));
            }
            Ok(())
        }
    }

    impl Transport for Saving {
        fn write(&self, _: &[u8]) -> io::Result<()> {
            unreachable!()
        }
        fn read(&self, _: Duration) -> io::Result<Option<Vec<u8>>> {
            unreachable!()
        }
        fn send_feature(&self, r: &[u8]) -> io::Result<()> {
            self.check()?;
            *self.asked.lock().unwrap() = r[1];
            if r[1] == SET_LIGHT {
                self.light.lock().unwrap().copy_from_slice(&r[2..9]);
                *self.wrote.lock().unwrap() = Some(Instant::now());
            }
            Ok(())
        }
        fn get_feature(&self, _: u8, _: usize) -> io::Result<Vec<u8>> {
            self.check()?;
            let asked = *self.asked.lock().unwrap();
            let mut r = vec![asked];
            if asked == IDENTITY {
                r.push(149);
            } else {
                r.extend(*self.light.lock().unwrap());
            }
            Ok(reply(&r))
        }
    }

    #[test]
    fn leaves_the_keyboard_alone_while_it_saves() {
        let kb = Royuan::new(Saving {
            light: Mutex::new([1, 4, 4, 7, 9, 9, 9]),
            asked: Mutex::new(0),
            wrote: Mutex::new(None),
            stalled: Mutex::new(false),
        });
        apply(&kb, &lighting(2, [1, 2, 3], false)).unwrap();
        read_all(&kb).unwrap();
    }
}
