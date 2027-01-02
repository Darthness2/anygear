//! Keyboards on EVision's newer firmware; so far the Redragon K708 Pro, over its USB cable
//! (320F:511B) and its 2.4 GHz receiver (320F:511C), which speak the same commands.
//!
//! 64-byte output and input reports with report ID 4 on the vendor collection (usage page 0xFF1C,
//! usage 0x92): `[4, checksum (2 bytes, little-endian: the sum of bytes 3 to 63), command, data
//! length, offset (2 bytes, little-endian), 0, data]`. The answer repeats the checksum, command,
//! length and offset, has a status at byte 7 (0 is fine) and the data from byte 8. Every program
//! with the collection open gets every answer, so answers that don't match are skipped.
//!
//! - `03`: about the keyboard, 7 bytes: `AA 55`, three unknown, 128 key slots, 24 macro blocks.
//!   Many makers' boards are on this firmware with other settings, so only that is accepted.
//! - `05` reads and `06` writes the settings; a write goes between `01` (begin) and `02` (end).
//!   Byte 0 is the profile in use (0 to 2). Each profile's settings are 64 bytes apart, and start
//!   with the lighting at 1: effect, brightness 0-5, speed 0-5 (0 is fastest), direction, every
//!   colour (1), red, green, blue.
//!
//! Only those eight bytes are ever written, which fits the receiver's packets (24 bytes of data
//! at most) and leaves the clock on the keyboard's screen, its keys and its macros alone. When
//! the receiver can't reach the keyboard, it repeats the request with `FF` for the command.
//!
//! Sources, facts only: hex-dump/perihub (MIT), whose `docs/protocols/redragon-k708.md` is from
//! USB captures of a real K708 Pro and whose recordings show both connections answering;
//! Hamza-ELAKLY/Redragon-K708-signalrgb-plugin, tried on a real one over both;
//! AbdoMoh96/redragon-keyboard (the effect list, and the receiver's packet size), tried on a real
//! one by cable; OpenRGB (GPL-2.0-or-later), which writes part of a profile as done here on other
//! keyboards with this firmware. Effects 1, 2, 3, 5, 10 and 19 were seen in the captures; the
//! others follow the order of the maker's own list. Nobody has tried AnyGear with one yet. No
//! firmware, reset, key, macro or screen commands, on purpose.

use std::fmt;
use std::io;
use std::time::{Duration, Instant};

use crate::capability::{CapabilityState, CapabilityValue, LightEffect, LightZone};
use crate::device::PhysicalDevice;
use crate::transport::Transport;

/// The K708 Pro's 2.4 GHz receiver.
const RECEIVER: (u16, u16) = (0x320f, 0x511c);

/// The configuration collection.
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff1c, 0x92, Some(REPORT))];

const REPORT: u8 = 4;
const LEN: usize = 64;
const HEADER: usize = 8;

const BEGIN: u8 = 0x01;
const END: u8 = 0x02;
const ABOUT: u8 = 0x03;
const READ: u8 = 0x05;
const WRITE: u8 = 0x06;
/// What the receiver puts in place of the command when it can't reach the keyboard.
const UNREACHED: u8 = 0xff;

const KEY_SLOTS: u8 = 128;
const MACRO_BLOCKS: u8 = 24;
const PROFILES: u8 = 3;
const PROFILE_SIZE: u16 = 0x40;
const LIGHT_AT: u16 = 1;
const LIGHT_LEN: usize = 8;

const REPLY_WAIT: Duration = Duration::from_millis(700);
const TRIES: usize = 2;

pub const BRIGHTNESS_MAX: u8 = 5;
pub const SPEED_MAX: u8 = 5;

/// Effects by the keyboard's own number, from 1. Left out: its own per-key colours (19), and the
/// two that Redragon's app feeds while it is open.
const EFFECTS: [&str; 18] = [
    "Static",
    "Breathing",
    "Spectrum",
    "Traverse",
    "Rain",
    "Ripples",
    "Stars",
    "Reaction",
    "Stream",
    "Corrugated",
    "Cartoon",
    "Wave",
    "Serpentine",
    "Roll",
    "Flowers",
    "Scan",
    "Surmount",
    "Speed",
];
const STATIC: u8 = 1;
const OFF: u8 = 20;

#[derive(Debug)]
pub enum EvisionError {
    Io(io::Error),
    NoReply,
    /// The receiver answered, but can't reach the keyboard: asleep, off, or on its cable.
    Unreached,
    /// The keyboard turned the request down.
    Refused(u8),
    Garbled,
    /// Another keyboard on the same firmware.
    Other,
    NotKept,
    Invalid,
}

impl fmt::Display for EvisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvisionError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            EvisionError::NoReply => write!(
                f,
                "the keyboard didn't answer. Press a key to wake it, close Redragon's app if it's open, and try again"
            ),
            EvisionError::Unreached => write!(
                f,
                "the receiver can't reach the keyboard. Press a key to wake it, and check that it's set to 2.4G"
            ),
            EvisionError::Refused(status) => {
                write!(f, "the keyboard refused (status {status:02x})")
            }
            EvisionError::Garbled => write!(f, "the keyboard's answer didn't make sense"),
            EvisionError::Other => write!(
                f,
                "this keyboard shares the K708 Pro's USB ID but isn't one, so AnyGear leaves it alone; ask for it with Report a bug"
            ),
            EvisionError::NotKept => write!(f, "the keyboard didn't keep the change"),
            EvisionError::Invalid => write!(f, "that isn't a setting this keyboard offers"),
        }
    }
}

impl From<io::Error> for EvisionError {
    fn from(e: io::Error) -> Self {
        EvisionError::Io(e)
    }
}

/// `len` is how much data is sent, or asked for.
fn request(command: u8, offset: u16, len: usize, data: &[u8]) -> [u8; LEN] {
    let mut r = [0u8; LEN];
    r[0] = REPORT;
    r[3] = command;
    r[4] = len as u8;
    r[5..7].copy_from_slice(&offset.to_le_bytes());
    r[HEADER..HEADER + data.len()].copy_from_slice(data);
    let sum: u16 = r[3..].iter().map(|b| u16::from(*b)).sum();
    r[1..3].copy_from_slice(&sum.to_le_bytes());
    r
}

/// Whether the keyboard can sleep or be out of reach behind this device.
pub fn through_receiver(device: &PhysicalDevice) -> bool {
    (device.vendor_id, device.product_id) == RECEIVER
}

pub struct Evision<T: Transport> {
    t: T,
}

impl<T: Transport> Evision<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    /// Sends one request and returns the data of its answer.
    fn exchange(
        &self,
        command: u8,
        offset: u16,
        len: usize,
        data: &[u8],
    ) -> Result<Vec<u8>, EvisionError> {
        let sent = request(command, offset, len, data);
        for _ in 0..TRIES {
            // Late answers to an earlier request.
            for _ in 0..32 {
                if self.t.read(Duration::ZERO)?.is_none() {
                    break;
                }
            }
            self.t.write(&sent)?;
            let deadline = Instant::now() + REPLY_WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                let Some(r) = self.t.read(left)? else {
                    break;
                };
                // On Linux the same handle also carries key presses, under other report IDs.
                if r.len() >= LEN && r[..3] == sent[..3] && r[4..7] == sent[4..7] {
                    match (r[3], r[7]) {
                        (UNREACHED, _) => return Err(EvisionError::Unreached),
                        (c, 0) if c == command => return Ok(r[HEADER..HEADER + len].to_vec()),
                        (c, status) if c == command => return Err(EvisionError::Refused(status)),
                        _ => {}
                    }
                }
                if left.is_zero() {
                    break;
                }
            }
        }
        Err(EvisionError::NoReply)
    }

    /// Fails unless the keyboard describes itself as a K708 Pro does.
    fn check_model(&self) -> Result<(), EvisionError> {
        let about = self.exchange(ABOUT, 0, 7, &[])?;
        if about[..2] != [0xaa, 0x55] {
            return Err(EvisionError::Garbled);
        }
        if about[5..7] != [KEY_SLOTS, MACRO_BLOCKS] {
            return Err(EvisionError::Other);
        }
        Ok(())
    }

    /// Where the lighting of the profile in use is.
    fn light_at(&self) -> Result<u16, EvisionError> {
        match self.exchange(READ, 0, 1, &[])?[0] {
            profile if profile < PROFILES => Ok(u16::from(profile) * PROFILE_SIZE + LIGHT_AT),
            _ => Err(EvisionError::Garbled),
        }
    }

    fn light(&self, at: u16) -> Result<Vec<u8>, EvisionError> {
        self.exchange(READ, at, LIGHT_LEN, &[])
    }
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

fn known(id: u8) -> bool {
    id == OFF || (1..=EFFECTS.len() as u8).contains(&id)
}

fn zone(light: &[u8]) -> LightZone {
    let now = light[0];
    let mut effects = vec![effect(OFF, "Off", false, false)];
    effects.extend(
        (1u8..)
            .zip(EFFECTS)
            .map(|(id, name)| effect(id, name, true, id != STATIC)),
    );
    if !known(now) {
        // Shown so the page tells the truth; AnyGear doesn't offer it.
        effects.push(effect(now, "Custom (set in Redragon's app)", false, false));
    }
    LightZone {
        id: "keys".into(),
        effect: now,
        effects,
        brightness: light[1].min(BRIGHTNESS_MAX),
        brightness_max: BRIGHTNESS_MAX,
        speed: SPEED_MAX - light[2].min(SPEED_MAX),
        speed_max: SPEED_MAX,
        color: [light[5], light[6], light[7]],
        colorful: light[4] != 0,
    }
}

pub fn read_all<T: Transport>(kb: &Evision<T>) -> Result<Vec<CapabilityState>, EvisionError> {
    kb.check_model()?;
    let light = kb.light(kb.light_at()?)?;
    Ok(vec![CapabilityState::Lighting {
        zones: vec![zone(&light)],
    }])
}

pub fn apply<T: Transport>(kb: &Evision<T>, value: &CapabilityValue) -> Result<(), EvisionError> {
    let CapabilityValue::Lighting {
        zone,
        effect,
        brightness,
        speed,
        color,
        colorful,
    } = value
    else {
        return Err(EvisionError::Invalid);
    };
    if zone != "keys" || !known(*effect) || *brightness > BRIGHTNESS_MAX || *speed > SPEED_MAX {
        return Err(EvisionError::Invalid);
    }
    kb.check_model()?;
    let at = kb.light_at()?;
    let now = kb.light(at)?;
    let mut new = now.clone();
    new[0] = *effect;
    if *effect != OFF {
        new[1] = *brightness;
        if *effect != STATIC {
            new[2] = SPEED_MAX - *speed;
        }
        new[4] = u8::from(*colorful);
        new[5..8].copy_from_slice(color);
    }
    if new == now {
        return Ok(());
    }
    kb.exchange(BEGIN, 0, 0, &[])?;
    let wrote = kb.exchange(WRITE, at, LIGHT_LEN, &new);
    // Even after a failed write, so the keyboard isn't left waiting for more.
    let ended = kb.exchange(END, 0, 0, &[]);
    wrote?;
    ended?;
    if kb.light(at)? != new {
        return Err(EvisionError::NotKept);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Exchange, MockTransport};

    /// A real K708 Pro's answers, the same through its receiver and its cable (perihub's
    /// recordings, issues 429 and 456).
    const REAL_ABOUT: [u8; 7] = [0xaa, 0x55, 0, 0, 3, 0x80, 0x18];
    const REAL_LIGHT: [u8; 8] = [0x0a, 5, 3, 0, 1, 255, 255, 255];

    fn answer(sent: &[u8; LEN], data: &[u8]) -> Vec<u8> {
        let mut r = sent.to_vec();
        r[HEADER..HEADER + data.len()].copy_from_slice(data);
        r
    }

    fn ask(command: u8, offset: u16, reply: &[u8]) -> Exchange {
        let sent = request(command, offset, reply.len(), &[]);
        (sent.to_vec(), vec![answer(&sent, reply)])
    }

    fn write(offset: u16, data: &[u8]) -> Exchange {
        let sent = request(WRITE, offset, data.len(), data);
        (sent.to_vec(), vec![sent.to_vec()])
    }

    fn keyboard(script: Vec<Exchange>) -> Evision<MockTransport> {
        Evision::new(MockTransport::new(script))
    }

    fn lighting(effect: u8, color: [u8; 3], colorful: bool) -> CapabilityValue {
        CapabilityValue::Lighting {
            zone: "keys".into(),
            effect,
            brightness: 4,
            speed: 4,
            color,
            colorful,
        }
    }

    #[test]
    fn requests_as_recorded_from_a_real_one() {
        for (r, start) in [
            (request(BEGIN, 0, 0, &[]), &[4u8, 1, 0, 1, 0, 0, 0, 0][..]),
            (request(END, 0, 0, &[]), &[4, 2, 0, 2, 0, 0, 0, 0]),
            (request(ABOUT, 0, 7, &[]), &[4, 0x0a, 0, 3, 7, 0, 0, 0]),
            (request(READ, 0, 1, &[]), &[4, 6, 0, 5, 1, 0, 0, 0]),
            (request(READ, 1, 8, &[]), &[4, 0x0e, 0, 5, 8, 1, 0, 0]),
        ] {
            assert_eq!(&r[..8], start);
            assert!(r[8..].iter().all(|b| *b == 0));
        }
    }

    #[test]
    fn checksums_past_one_byte() {
        let r = request(WRITE, 1, 8, &[255; 8]);
        assert_eq!(u16::from_le_bytes([r[1], r[2]]), 6 + 8 + 1 + 8 * 255);
    }

    #[test]
    fn reads_a_real_one_skipping_keys_and_other_answers() {
        let (sent, mut replies) = ask(ABOUT, 0, &REAL_ABOUT);
        // A key press, and an answer to another program.
        replies.insert(0, vec![1, 0, 0, 4, 0, 0, 0, 0]);
        replies.insert(1, request(READ, 1, 8, &[]).to_vec());
        let kb = keyboard(vec![
            (sent, replies),
            ask(READ, 0, &[0]),
            ask(READ, 1, &REAL_LIGHT),
        ]);
        let caps = read_all(&kb).unwrap();
        let CapabilityState::Lighting { zones } = &caps[0] else {
            panic!()
        };
        let z = &zones[0];
        let name = &z.effects.iter().find(|e| e.id == z.effect).unwrap().name;
        assert_eq!(name, "Corrugated");
        assert_eq!((z.brightness, z.speed, z.colorful), (5, 2, true));
        assert_eq!(z.color, [255; 3]);
        assert!(kb.t.finished());
    }

    #[test]
    fn says_when_the_receiver_cannot_reach_the_keyboard() {
        let sent = request(ABOUT, 0, 7, &[]);
        let mut alone = sent.to_vec();
        alone[3] = UNREACHED;
        let kb = keyboard(vec![(sent.to_vec(), vec![alone])]);
        assert!(matches!(read_all(&kb), Err(EvisionError::Unreached)));
    }

    #[test]
    fn asks_twice_then_says_there_is_no_answer() {
        let sent = request(ABOUT, 0, 7, &[]).to_vec();
        let kb = keyboard(vec![(sent.clone(), vec![]), (sent, vec![])]);
        assert!(matches!(read_all(&kb), Err(EvisionError::NoReply)));
        assert!(kb.t.finished());
    }

    #[test]
    fn leaves_other_keyboards_alone() {
        let other = [0xaa, 0x55, 0, 0, 3, 0x7e, 0x18];
        let kb = keyboard(vec![ask(ABOUT, 0, &other)]);
        assert!(matches!(
            apply(&kb, &lighting(1, [1, 2, 3], false)),
            Err(EvisionError::Other)
        ));
        assert!(kb.t.finished());
    }

    #[test]
    fn changes_only_the_lighting_of_the_profile_in_use() {
        for (value, new) in [
            (lighting(2, [1, 2, 3], false), [2, 4, 1, 0, 0, 1, 2, 3]),
            (lighting(12, [1, 2, 3], true), [12, 4, 1, 0, 1, 1, 2, 3]),
            // Static has no speed, and off keeps everything for when it's turned on again.
            (lighting(1, [1, 2, 3], false), [1, 4, 3, 0, 0, 1, 2, 3]),
            (
                lighting(OFF, [1, 2, 3], false),
                [OFF, 5, 3, 0, 1, 255, 255, 255],
            ),
        ] {
            let kb = keyboard(vec![
                ask(ABOUT, 0, &REAL_ABOUT),
                ask(READ, 0, &[1]),
                ask(READ, 0x41, &REAL_LIGHT),
                ask(BEGIN, 0, &[]),
                write(0x41, &new),
                ask(END, 0, &[]),
                ask(READ, 0x41, &new),
            ]);
            apply(&kb, &value).unwrap();
            assert!(kb.t.finished());
        }
    }

    #[test]
    fn writes_nothing_when_nothing_changes() {
        let kb = keyboard(vec![
            ask(ABOUT, 0, &REAL_ABOUT),
            ask(READ, 0, &[0]),
            ask(READ, 1, &[2, 4, 1, 0, 0, 1, 2, 3]),
        ]);
        apply(&kb, &lighting(2, [1, 2, 3], false)).unwrap();
        assert!(kb.t.finished());
    }

    #[test]
    fn says_when_a_change_was_refused_or_not_kept() {
        let new = [2, 4, 1, 0, 0, 1, 2, 3];
        let start = || {
            vec![
                ask(ABOUT, 0, &REAL_ABOUT),
                ask(READ, 0, &[0]),
                ask(READ, 1, &REAL_LIGHT),
                ask(BEGIN, 0, &[]),
            ]
        };
        let (sent, mut refused) = write(1, &new);
        refused[0][7] = 0xfe;
        let mut script = start();
        script.extend([(sent, refused), ask(END, 0, &[])]);
        let kb = keyboard(script);
        assert!(matches!(
            apply(&kb, &lighting(2, [1, 2, 3], false)),
            Err(EvisionError::Refused(0xfe))
        ));
        assert!(kb.t.finished());

        let mut script = start();
        script.extend([write(1, &new), ask(END, 0, &[]), ask(READ, 1, &REAL_LIGHT)]);
        let kb = keyboard(script);
        assert!(matches!(
            apply(&kb, &lighting(2, [1, 2, 3], false)),
            Err(EvisionError::NotKept)
        ));
    }

    #[test]
    fn shows_its_own_colours_without_offering_them() {
        let z = zone(&[19, 5, 3, 0, 0, 1, 2, 3]);
        assert_eq!(z.effects.last().unwrap().id, 19);
        for bad in [0, 19, 21, 0xfe] {
            let kb = keyboard(vec![]);
            assert!(matches!(
                apply(&kb, &lighting(bad, [0; 3], false)),
                Err(EvisionError::Invalid)
            ));
        }
    }
}
