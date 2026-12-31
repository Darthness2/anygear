//! Razer's BlackShark V2 Pro (2023) headset, through its USB dongle: battery, sidetone, the
//! equaliser and turning off when unused.
//!
//! The dongle passes 64-byte reports (report ID 0x02, usage page 0xFF00) on to the headset.
//! Layouts follow blackshark-control, blackshark-v2-pro-linux and OpenRazer's pull request 2862
//! (all GPL-2.0-or-later; protocol facts only, no code copied):
//!
//! | Byte | Request | Answer |
//! | --- | --- | --- |
//! | 0 | 0x02 | 0x02 |
//! | 1 | 0x80 | |
//! | 2 | 8 + how many payload bytes | |
//! | 5-7 | 50 41 08 | |
//! | 9 | 03 ask, 04 set, 0D equaliser bands | |
//! | 10 | command | |
//! | 12 | how many payload bytes | command |
//! | 13 | payload | 01 when it worked |
//! | 14, 15 | | how many payload bytes, then the payload |
//!
//! | Ask / set | What it holds |
//! | --- | --- |
//! | 21 | battery percent |
//! | 2A | 0 on battery, 1 charging, 2 full |
//! | 18 / 98 | sidetone on |
//! | 19 / 99 | sidetone level, 0 to 10 |
//! | 2C / AC | minutes before turning off: 0 never, or 15 to 60 |
//! | 13 / 93 | equaliser preset; FF is the user's own |
//! | 1E | asked before the bands are set |
//! | 9D | which family of presets; 1 is the everyday one |
//! | 15 / 95 | the user's own equaliser: ten signed gains in dB |
//!
//! The headset only listens while it is told a computer is there (`remote`), so each request is
//! wrapped in that. A headset that is off or asleep doesn't answer. Nothing here reads the
//! serial number or touches firmware. Never tried by AnyGear on a real one.

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue, EqBand};
use crate::clock::{self, Instant};
use crate::transport::Transport;

/// The dongle's own collection.
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff00, 0x01, None)];

const REPORT_ID: u8 = 0x02;
const REPORT_LEN: usize = 64;

const ASK: u8 = 0x03;
const SET: u8 = 0x04;
const BANDS: u8 = 0x0d;

const BATTERY: u8 = 0x21;
const CHARGING: u8 = 0x2a;
const SIDETONE_ON: u8 = 0x18;
const SIDETONE_LEVEL: u8 = 0x19;
const AUTO_OFF: u8 = 0x2c;
const EQ_PRESET: u8 = 0x13;
const EQ_BANDS: u8 = 0x15;
const EQ_PREPARE: u8 = 0x1e;
const EQ_FAMILY: u8 = 0x1d;
/// Added to a command's number to set it.
const WRITE: u8 = 0x80;

const OWN_PRESET: u8 = 0xff;
const EVERYDAY: u8 = 0x01;

const SIDETONE_MAX: u8 = 10;
/// What Razer's software offers.
const AUTO_OFF_CHOICES: [u8; 5] = [0, 15, 30, 45, 60];
const EQ_HZ: [u16; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// The gains offered, either way. A curve already set beyond that widens it, up to the limit.
const EQ_RANGE: i8 = 5;
const EQ_LIMIT: i8 = 12;

/// How long the dongle needs after a `remote` report.
const REMOTE_WAIT: Duration = Duration::from_millis(35);
const ANSWER_WAIT: Duration = Duration::from_millis(150);
const SETTLE: Duration = Duration::from_millis(100);
const TRIES: usize = 3;

#[derive(Debug)]
pub enum BlacksharkError {
    Io(io::Error),
    /// Off, asleep or out of reach.
    NoReply,
    /// The headset said no.
    Refused,
    /// The headset took the change but still says something else.
    NotKept,
    Invalid,
}

impl fmt::Display for BlacksharkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "could not talk to the headset: {e}"),
            Self::NoReply => write!(f, "the headset didn't answer; turn it on and try again"),
            Self::Refused => write!(f, "the headset refused the change"),
            Self::NotKept => write!(f, "the headset didn't keep the change"),
            Self::Invalid => write!(f, "that value isn't one the headset takes"),
        }
    }
}

impl From<io::Error> for BlacksharkError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Tells the headset whether a computer is talking to it.
fn remote(on: bool) -> Vec<u8> {
    let mut r = vec![
        REPORT_ID,
        0x80,
        0x07,
        0,
        0,
        0x50,
        0x41,
        0x0e,
        0,
        0x02,
        0xe1,
        u8::from(on),
    ];
    r.resize(REPORT_LEN, 0);
    r
}

fn request(kind: u8, command: u8, payload: &[u8]) -> Vec<u8> {
    let n = payload.len() as u8;
    let mut r = vec![
        REPORT_ID,
        0x80,
        8 + n,
        0,
        0,
        0x50,
        0x41,
        0x08,
        0,
        kind,
        command,
        0,
        n,
    ];
    r.extend(payload);
    r.resize(REPORT_LEN, 0);
    r
}

pub struct Blackshark<T: Transport> {
    t: T,
}

impl<T: Transport> Blackshark<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    fn listen(&self, on: bool) -> Result<(), BlacksharkError> {
        self.t.write(&remote(on))?;
        clock::sleep(REMOTE_WAIT);
        Ok(())
    }

    /// The payload of the answer to `command`, if it comes in time.
    fn answer(&self, command: u8) -> Result<Option<Vec<u8>>, BlacksharkError> {
        let deadline = Instant::now() + ANSWER_WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(r) = self.t.read(left)? else {
                return Ok(None);
            };
            if r.len() > 15 && r[0] == REPORT_ID && r[12] == command {
                if r[13] != 0x01 {
                    return Err(BlacksharkError::Refused);
                }
                let end = (15 + usize::from(r[14])).min(r.len());
                return Ok(Some(r[15..end].to_vec()));
            }
            if left.is_zero() {
                return Ok(None);
            }
        }
    }

    fn ask(&self, command: u8) -> Result<Vec<u8>, BlacksharkError> {
        // Reports from before the question, such as a battery update, aren't its answer.
        while self.t.read(Duration::ZERO)?.is_some() {}
        let mut answer = Ok(None);
        for _ in 0..TRIES {
            self.listen(true)?;
            self.t.write(&request(ASK, command, &[]))?;
            answer = self.answer(command);
            if !matches!(answer, Ok(None)) {
                break;
            }
        }
        self.listen(false)?;
        answer?.ok_or(BlacksharkError::NoReply)
    }

    /// The first byte of the answer.
    fn ask_byte(&self, command: u8) -> Result<u8, BlacksharkError> {
        self.ask(command)?
            .first()
            .copied()
            .ok_or(BlacksharkError::NoReply)
    }

    fn set(&self, command: u8, value: u8) -> Result<(), BlacksharkError> {
        self.listen(true)?;
        self.listen(true)?;
        self.t.write(&request(SET, command | WRITE, &[value]))?;
        self.listen(false)?;
        clock::sleep(SETTLE);
        Ok(())
    }

    /// Sets a value and checks the headset has it.
    fn set_and_check(&self, command: u8, value: u8) -> Result<(), BlacksharkError> {
        self.set(command, value)?;
        if self.ask_byte(command)? == value {
            Ok(())
        } else {
            Err(BlacksharkError::NotKept)
        }
    }

    fn gains(&self) -> Result<[i8; 10], BlacksharkError> {
        let r = self.ask(EQ_BANDS)?;
        let mut gains = [0; 10];
        if r.len() < gains.len() {
            return Err(BlacksharkError::NoReply);
        }
        for (g, b) in gains.iter_mut().zip(&r) {
            *g = (*b as i8).clamp(-EQ_LIMIT, EQ_LIMIT);
        }
        Ok(gains)
    }

    /// Switches to the user's own equaliser, with `gains` when given.
    fn own_equalizer(&self, gains: Option<&[i8]>) -> Result<(), BlacksharkError> {
        self.listen(true)?;
        self.t.write(&request(ASK, EQ_PREPARE, &[]))?;
        self.t
            .write(&request(SET, EQ_PRESET | WRITE, &[OWN_PRESET]))?;
        self.t
            .write(&request(SET, EQ_FAMILY | WRITE, &[EVERYDAY]))?;
        if let Some(gains) = gains {
            let bytes: Vec<u8> = gains.iter().map(|g| *g as u8).collect();
            self.t.write(&request(BANDS, EQ_BANDS | WRITE, &bytes))?;
        }
        self.listen(false)
    }

    fn set_equalizer(&self, gains: &[i8]) -> Result<(), BlacksharkError> {
        let limit = range(&self.gains()?);
        if gains.len() != EQ_HZ.len() || gains.iter().any(|g| !(-limit..=limit).contains(g)) {
            return Err(BlacksharkError::Invalid);
        }
        if self.ask_byte(EQ_PRESET)? != OWN_PRESET {
            self.set(EQ_PRESET, OWN_PRESET)?;
        }
        self.own_equalizer(Some(gains))?;
        clock::sleep(SETTLE);
        // Once more without the bands: this is what makes the headset use them.
        self.own_equalizer(None)?;
        clock::sleep(SETTLE);
        if self.gains()? == gains {
            Ok(())
        } else {
            Err(BlacksharkError::NotKept)
        }
    }
}

/// How far the gains may go, either way, given those set now.
fn range(gains: &[i8]) -> i8 {
    gains
        .iter()
        .map(|g| g.abs())
        .max()
        .unwrap_or(0)
        .clamp(EQ_RANGE, EQ_LIMIT)
}

pub fn read_all<T: Transport>(
    headset: &Blackshark<T>,
) -> Result<Vec<CapabilityState>, BlacksharkError> {
    let percent = headset.ask_byte(BATTERY)?;
    let charging = headset.ask_byte(CHARGING)?;
    let level = if headset.ask_byte(SIDETONE_ON)? == 0 {
        0
    } else {
        headset.ask_byte(SIDETONE_LEVEL)?.min(SIDETONE_MAX)
    };
    let minutes = headset.ask_byte(AUTO_OFF)?;
    let gains = headset.gains()?;
    let limit = range(&gains);
    Ok(vec![
        CapabilityState::Battery {
            percent: (percent <= 100).then_some(percent),
            charging: charging == 1,
        },
        CapabilityState::Sidetone {
            percent: Some(level * (100 / SIDETONE_MAX)),
            levels: SIDETONE_MAX,
        },
        CapabilityState::Equalizer {
            bands: EQ_HZ
                .into_iter()
                .zip(gains)
                .map(|(hz, db)| EqBand { hz, db: Some(db) })
                .collect(),
            min: -limit,
            max: limit,
        },
        CapabilityState::AutoOff {
            minutes: Some(minutes),
            choices: AUTO_OFF_CHOICES.to_vec(),
        },
    ])
}

pub fn apply<T: Transport>(
    headset: &Blackshark<T>,
    value: &CapabilityValue,
) -> Result<(), BlacksharkError> {
    match value {
        CapabilityValue::Sidetone(percent) => {
            match crate::capability::level_of(*percent, SIDETONE_MAX) {
                0 => headset.set_and_check(SIDETONE_ON, 0),
                level => {
                    headset.set_and_check(SIDETONE_LEVEL, level)?;
                    headset.set_and_check(SIDETONE_ON, 1)
                }
            }
        }
        CapabilityValue::AutoOff(minutes) if AUTO_OFF_CHOICES.contains(minutes) => {
            headset.set_and_check(AUTO_OFF, *minutes)
        }
        CapabilityValue::Equalizer(gains) => headset.set_equalizer(gains),
        _ => Err(BlacksharkError::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Exchange, MockTransport};

    fn reply(command: u8, payload: &[u8]) -> Vec<u8> {
        let mut r = vec![0; 12];
        r[0] = REPORT_ID;
        r.extend([command, 1, payload.len() as u8]);
        r.extend(payload);
        r.resize(REPORT_LEN, 0);
        r
    }

    fn ask(command: u8, payload: &[u8]) -> Vec<Exchange> {
        vec![
            (remote(true), vec![]),
            (request(ASK, command, &[]), vec![reply(command, payload)]),
            (remote(false), vec![]),
        ]
    }

    fn set(command: u8, value: u8) -> Vec<Exchange> {
        vec![
            (remote(true), vec![]),
            (remote(true), vec![]),
            (request(SET, command, &[value]), vec![]),
            (remote(false), vec![]),
        ]
    }

    fn headset(parts: Vec<Vec<Exchange>>) -> Blackshark<MockTransport> {
        Blackshark::new(MockTransport::new(parts.concat()))
    }

    #[test]
    fn frames_match_the_documented_bytes() {
        assert_eq!(
            request(SET, 0x99, &[7])[..14],
            [2, 0x80, 9, 0, 0, 0x50, 0x41, 8, 0, 4, 0x99, 0, 1, 7]
        );
        assert_eq!(
            remote(true)[..12],
            [2, 0x80, 7, 0, 0, 0x50, 0x41, 0x0e, 0, 2, 0xe1, 1]
        );
        assert_eq!(request(ASK, 0x21, &[]).len(), 64);
    }

    #[test]
    fn reads_every_setting() {
        let h = headset(vec![
            ask(BATTERY, &[83]),
            ask(CHARGING, &[1]),
            ask(SIDETONE_ON, &[1]),
            ask(SIDETONE_LEVEL, &[4]),
            ask(AUTO_OFF, &[30]),
            ask(EQ_BANDS, &[0, 1, 0xfe, 0, 0, 0, 0, 0, 7, 0]),
        ]);
        let caps = read_all(&h).unwrap();
        assert!(h.t.finished());
        assert_eq!(
            caps[0],
            CapabilityState::Battery {
                percent: Some(83),
                charging: true
            }
        );
        assert_eq!(
            caps[1],
            CapabilityState::Sidetone {
                percent: Some(40),
                levels: 10
            }
        );
        // A gain past the usual 5 dB widens the range, so it can be shown and kept.
        assert!(
            matches!(&caps[2], CapabilityState::Equalizer { bands, min: -7, max: 7 }
                if bands[2] == EqBand { hz: 125, db: Some(-2) } && bands[8].db == Some(7))
        );
        assert!(matches!(
            caps[3],
            CapabilityState::AutoOff {
                minutes: Some(30),
                ..
            }
        ));
    }

    #[test]
    fn a_headset_that_is_off_does_not_answer() {
        let silent = || vec![(remote(true), vec![]), (request(ASK, BATTERY, &[]), vec![])];
        let h = headset(vec![
            silent(),
            silent(),
            silent(),
            vec![(remote(false), vec![])],
        ]);
        assert!(matches!(read_all(&h), Err(BlacksharkError::NoReply)));
        assert!(h.t.finished());
    }

    #[test]
    fn other_reports_are_not_taken_for_the_answer() {
        let h = headset(vec![vec![
            (remote(true), vec![]),
            (
                request(ASK, BATTERY, &[]),
                vec![reply(0x55, &[1]), reply(BATTERY, &[50])],
            ),
            (remote(false), vec![]),
        ]]);
        assert_eq!(h.ask_byte(BATTERY).unwrap(), 50);
    }

    #[test]
    fn sidetone_sets_the_level_then_turns_on() {
        let h = headset(vec![
            set(0x99, 4),
            ask(SIDETONE_LEVEL, &[4]),
            set(0x98, 1),
            ask(SIDETONE_ON, &[1]),
        ]);
        apply(&h, &CapabilityValue::Sidetone(40)).unwrap();
        assert!(h.t.finished());
        let h = headset(vec![set(0x98, 0), ask(SIDETONE_ON, &[1])]);
        assert!(matches!(
            apply(&h, &CapabilityValue::Sidetone(0)),
            Err(BlacksharkError::NotKept)
        ));
    }

    #[test]
    fn the_equaliser_switches_to_the_users_own_and_is_read_back() {
        let flat = [0u8; 10];
        let wanted: Vec<i8> = vec![3, 0, 0, 0, 0, 0, 0, 0, 0, -5];
        let bytes: Vec<u8> = wanted.iter().map(|g| *g as u8).collect();
        let own = |bands: bool| {
            let mut v = vec![
                (remote(true), vec![]),
                (request(ASK, 0x1e, &[]), vec![]),
                (request(SET, 0x93, &[0xff]), vec![]),
                (request(SET, 0x9d, &[1]), vec![]),
            ];
            if bands {
                v.push((request(BANDS, 0x95, &bytes), vec![]));
            }
            v.push((remote(false), vec![]));
            v
        };
        let h = headset(vec![
            ask(EQ_BANDS, &flat),
            ask(EQ_PRESET, &[7]),
            set(0x93, 0xff),
            own(true),
            own(false),
            ask(EQ_BANDS, &bytes),
        ]);
        apply(&h, &CapabilityValue::Equalizer(wanted)).unwrap();
        assert!(h.t.finished());
        // Out of range, or the wrong number of bands: nothing is sent but the reads.
        let h = headset(vec![ask(EQ_BANDS, &flat)]);
        assert!(matches!(
            apply(&h, &CapabilityValue::Equalizer(vec![6; 10])),
            Err(BlacksharkError::Invalid)
        ));
        assert!(h.t.finished());
    }

    #[test]
    fn odd_auto_off_times_are_refused() {
        let h = headset(vec![]);
        assert!(matches!(
            apply(&h, &CapabilityValue::AutoOff(7)),
            Err(BlacksharkError::Invalid)
        ));
    }
}
