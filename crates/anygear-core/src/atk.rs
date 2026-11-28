//! ATK Hall effect keyboards (vendor 0x373B: ATK, EDGE, RS and Velota boards).
//!
//! They answer on the raw HID collection VIA uses (usage page 0xFF60, usage 0x61) with 32-byte
//! reports, but with their own commands. Hall effect settings live under VIA's "custom value"
//! id (0x96) on a channel byte: read with 0x02, write with 0x03. Replies echo the command, the
//! 0x96 and the channel. Distances are big-endian micrometres.
//!
//! The layouts follow ATK's own web app as documented by the open-source atk68 and
//! keyboard-protocol projects, and were checked against a real RS7 Air (firmware 2.02). No
//! firmware, bootloader, flash-reset or restart commands are implemented, on purpose.

use std::fmt;
use std::io;
use std::time::{Duration, Instant};

use crate::capability::{
    CapabilityState, CapabilityValue, KeyDepth, KeyPair, KeyPos, KeyRapid, PairMode,
};
use crate::transport::Transport;

pub const VENDOR: u16 = 0x373b;
/// The configuration collection. Reports carry no report ID (0).
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff60, 0x61, None)];

const FRAME: usize = 32;
const GET: u8 = 0x02;
const SET: u8 = 0x03;
const CUSTOM: u8 = 0x96;
const KEYMAP: u8 = 0x12;
const KEYMAP_CHUNK: usize = 28;

const ACTUATION: u8 = 0x03;
const RAPID: u8 = 0x07;
const DEAD_ZONE: u8 = 0x0b;
const PAIRS: u8 = 0x20;
const TRAVEL: u8 = 0x24;

/// Sub-commands of the pairs channel.
const PAIR_READ: u8 = 1;
const PAIR_WRITE: u8 = 3;

const REPLY_WAIT: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub enum AtkError {
    Io(io::Error),
    NoReply,
    /// A write was answered, but reading it back showed something else.
    NotKept,
}

impl fmt::Display for AtkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtkError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            AtkError::NoReply => write!(f, "the keyboard didn't answer"),
            AtkError::NotKept => write!(f, "the keyboard didn't keep the change"),
        }
    }
}

impl From<io::Error> for AtkError {
    fn from(e: io::Error) -> Self {
        AtkError::Io(e)
    }
}

/// Rows and columns of the key matrix, from the device's definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Matrix {
    pub rows: u8,
    pub cols: u8,
}

/// The travel the keyboard itself says it supports, in micrometres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TravelLimits {
    pub actuation_min: u16,
    pub actuation_max: u16,
    pub rapid_min: u16,
    pub rapid_max: u16,
}

/// One pair slot as the keyboard stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawPair {
    pub mode: u8,
    /// Actuation point the pair uses, in micrometres.
    pub point: u16,
    pub rapid: bool,
    pub first: KeyPos,
    pub second: KeyPos,
    pub layer: u8,
}

fn mode_of(raw: u8) -> PairMode {
    match raw {
        1 => PairMode::Deeper,
        2 => PairMode::LastPressed,
        3 => PairMode::FirstWins,
        4 => PairMode::SecondWins,
        5 => PairMode::Neither,
        _ => PairMode::Other,
    }
}

fn raw_mode(mode: PairMode) -> Option<u8> {
    match mode {
        PairMode::Deeper => Some(1),
        PairMode::LastPressed => Some(2),
        PairMode::FirstWins => Some(3),
        PairMode::SecondWins => Some(4),
        PairMode::Neither => Some(5),
        PairMode::Other => None,
    }
}

fn be(r: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([r[i], r[i + 1]])
}

pub struct Atk<T: Transport> {
    t: T,
}

impl<T: Transport> Atk<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    /// Sends one request and waits for its reply, asking once more if none comes.
    fn exchange(&self, payload: &[u8]) -> Result<[u8; FRAME], AtkError> {
        let mut report = [0u8; FRAME + 1];
        report[1..=payload.len()].copy_from_slice(payload);
        for _ in 0..2 {
            self.t.write(&report)?;
            let deadline = Instant::now() + REPLY_WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                let Some(reply) = self.t.read(left)? else {
                    break;
                };
                if reply.len() >= FRAME && answers(payload, &reply) {
                    let mut out = [0u8; FRAME];
                    out.copy_from_slice(&reply[..FRAME]);
                    return Ok(out);
                }
                if left.is_zero() {
                    break;
                }
            }
        }
        Err(AtkError::NoReply)
    }

    pub fn travel_limits(&self) -> Result<TravelLimits, AtkError> {
        let r = self.exchange(&[GET, CUSTOM, TRAVEL])?;
        Ok(TravelLimits {
            actuation_max: be(&r, 3),
            actuation_min: be(&r, 5),
            rapid_max: be(&r, 9),
            rapid_min: be(&r, 11),
        })
    }

    /// What each matrix position types on the base layer, row by row (0 = no key there).
    pub fn keymap(&self, m: Matrix) -> Result<Vec<u16>, AtkError> {
        let total = usize::from(m.rows) * usize::from(m.cols) * 2;
        let mut bytes = Vec::with_capacity(total);
        while bytes.len() < total {
            let offset = bytes.len();
            let len = KEYMAP_CHUNK.min(total - offset);
            let r = self.exchange(&[KEYMAP, (offset >> 8) as u8, offset as u8, len as u8])?;
            bytes.extend_from_slice(&r[4..4 + len]);
        }
        Ok(bytes
            .chunks(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect())
    }

    pub fn depth(&self, k: KeyPos) -> Result<u16, AtkError> {
        let r = self.exchange(&[GET, CUSTOM, ACTUATION, k.row, k.col])?;
        Ok(be(&r, 5))
    }

    pub fn set_depth(&self, k: KeyPos, depth: u16) -> Result<(), AtkError> {
        let [hi, lo] = depth.to_be_bytes();
        self.exchange(&[SET, CUSTOM, ACTUATION, k.row, k.col, hi, lo])?;
        Ok(())
    }

    /// (enabled, press, release)
    pub fn rapid(&self, k: KeyPos) -> Result<(bool, u16, u16), AtkError> {
        let r = self.exchange(&[GET, CUSTOM, RAPID, k.row, k.col])?;
        Ok((r[5] != 0, be(&r, 8), be(&r, 6)))
    }

    pub fn set_rapid(
        &self,
        k: KeyPos,
        enabled: bool,
        press: u16,
        release: u16,
    ) -> Result<(), AtkError> {
        let [ph, pl] = press.to_be_bytes();
        let [rh, rl] = release.to_be_bytes();
        self.exchange(&[
            SET,
            CUSTOM,
            RAPID,
            k.row,
            k.col,
            u8::from(enabled),
            rh,
            rl,
            ph,
            pl,
        ])?;
        Ok(())
    }

    /// (top, bottom)
    pub fn dead_zone(&self) -> Result<(u16, u16), AtkError> {
        let r = self.exchange(&[GET, CUSTOM, DEAD_ZONE])?;
        Ok((be(&r, 3), be(&r, 5)))
    }

    pub fn set_dead_zone(&self, top: u16, bottom: u16) -> Result<(), AtkError> {
        let [th, tl] = top.to_be_bytes();
        let [bh, bl] = bottom.to_be_bytes();
        self.exchange(&[SET, CUSTOM, DEAD_ZONE, th, tl, bh, bl])?;
        Ok(())
    }

    pub fn pair(&self, slot: u8) -> Result<RawPair, AtkError> {
        let r = self.exchange(&[GET, CUSTOM, PAIRS, 0, 0, PAIR_READ, slot, 0, slot])?;
        Ok(RawPair {
            mode: r[7],
            point: be(&r, 9),
            rapid: r[12] != 0,
            first: KeyPos {
                row: r[13],
                col: r[14],
            },
            second: KeyPos {
                row: r[15],
                col: r[16],
            },
            layer: r[17],
        })
    }

    pub fn set_pair(&self, slot: u8, p: &RawPair) -> Result<(), AtkError> {
        let [ph, pl] = p.point.to_be_bytes();
        self.exchange(&[
            SET,
            CUSTOM,
            PAIRS,
            0,
            0,
            PAIR_WRITE,
            slot,
            p.mode,
            slot,
            ph,
            pl,
            0,
            u8::from(p.rapid),
            p.first.row,
            p.first.col,
            p.second.row,
            p.second.col,
            p.layer,
        ])?;
        Ok(())
    }
}

/// Whether `reply` answers `request`: same command, and for value commands the same id,
/// channel and (where there is one) key or slot.
fn answers(request: &[u8], reply: &[u8]) -> bool {
    if reply[0] != request[0] {
        return false;
    }
    let same = |i: usize| request.get(i).is_none_or(|b| reply[i] == *b);
    match request[0] {
        KEYMAP => same(1) && same(2),
        GET | SET => {
            if !same(1) || !same(2) {
                return false;
            }
            // Writes are serialised and each is read back, so the channel is enough there.
            if request[0] == SET {
                return true;
            }
            match request.get(2) {
                Some(&ACTUATION) | Some(&RAPID) => same(3) && same(4),
                Some(&PAIRS) => same(6),
                _ => true,
            }
        }
        _ => true,
    }
}

/// Everything the keyboard reports, as capabilities.
pub fn read_all<T: Transport>(
    atk: &Atk<T>,
    m: Matrix,
    pair_slots: u8,
) -> Result<Vec<CapabilityState>, AtkError> {
    let limits = atk.travel_limits()?;
    let keymap = atk.keymap(m)?;
    let mut depths = Vec::new();
    let mut rapids = Vec::new();
    for row in 0..m.rows {
        for col in 0..m.cols {
            let code = keymap[usize::from(row) * usize::from(m.cols) + usize::from(col)];
            if code == 0 {
                continue;
            }
            let k = KeyPos { row, col };
            depths.push(KeyDepth {
                row,
                col,
                code,
                depth: atk.depth(k)?,
            });
            let (enabled, press, release) = atk.rapid(k)?;
            rapids.push(KeyRapid {
                row,
                col,
                enabled,
                press,
                release,
            });
        }
    }
    let (top, bottom) = atk.dead_zone()?;
    let mut pairs = Vec::new();
    for slot in 0..pair_slots {
        let p = atk.pair(slot)?;
        if p.mode != 0 {
            pairs.push(KeyPair {
                slot,
                first: p.first,
                second: p.second,
                mode: mode_of(p.mode),
            });
        }
    }
    Ok(vec![
        CapabilityState::Actuation {
            keys: depths,
            min: limits.actuation_min,
            max: limits.actuation_max,
        },
        CapabilityState::RapidTrigger {
            keys: rapids,
            min: limits.rapid_min,
            max: limits.rapid_max,
        },
        CapabilityState::DeadZone {
            top,
            bottom,
            // The keyboard doesn't report a limit; the definition supplies it.
            max: 0,
        },
        CapabilityState::KeyPairs {
            pairs,
            slots: pair_slots,
        },
    ])
}

/// Applies one change and reads it back. The definition has already checked the values.
pub fn apply<T: Transport>(atk: &Atk<T>, value: &CapabilityValue) -> Result<(), AtkError> {
    match value {
        CapabilityValue::Actuation { keys, depth } => {
            for &k in keys {
                atk.set_depth(k, *depth)?;
                if atk.depth(k)? != *depth {
                    return Err(AtkError::NotKept);
                }
            }
        }
        CapabilityValue::RapidTrigger {
            keys,
            enabled,
            press,
            release,
        } => {
            for &k in keys {
                atk.set_rapid(k, *enabled, *press, *release)?;
                if atk.rapid(k)? != (*enabled, *press, *release) {
                    return Err(AtkError::NotKept);
                }
            }
        }
        CapabilityValue::DeadZone { top, bottom } => {
            atk.set_dead_zone(*top, *bottom)?;
            if atk.dead_zone()? != (*top, *bottom) {
                return Err(AtkError::NotKept);
            }
        }
        CapabilityValue::KeyPair(pair) => {
            let mode = raw_mode(pair.mode).ok_or(AtkError::NotKept)?;
            let old = atk.pair(pair.slot)?;
            // A slot in use keeps its own actuation point and rapid trigger setting. A new one
            // takes the shallower of the two keys' points, and rapid trigger if either has it.
            let (point, rapid, layer) = if old.mode != 0 {
                (old.point, old.rapid, old.layer)
            } else {
                let point = atk.depth(pair.first)?.min(atk.depth(pair.second)?);
                let rapid = atk.rapid(pair.first)?.0 || atk.rapid(pair.second)?.0;
                (point, rapid, 0)
            };
            let new = RawPair {
                mode,
                point,
                rapid,
                first: pair.first,
                second: pair.second,
                layer,
            };
            atk.set_pair(pair.slot, &new)?;
            let back = atk.pair(pair.slot)?;
            if (back.mode, back.first, back.second) != (mode, pair.first, pair.second) {
                return Err(AtkError::NotKept);
            }
        }
        CapabilityValue::ClearKeyPair(slot) => {
            let empty = RawPair {
                mode: 0,
                point: 0,
                rapid: false,
                first: KeyPos { row: 0, col: 0 },
                second: KeyPos { row: 0, col: 0 },
                layer: 0,
            };
            atk.set_pair(*slot, &empty)?;
            if atk.pair(*slot)?.mode != 0 {
                return Err(AtkError::NotKept);
            }
        }
        _ => return Err(AtkError::NotKept),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    /// A request as written: report ID 0, then the payload, zero padded to 33 bytes.
    fn req(payload: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; FRAME + 1];
        r[1..=payload.len()].copy_from_slice(payload);
        r
    }

    /// A reply: 32 bytes, zero padded.
    fn rep(bytes: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; FRAME];
        r[..bytes.len()].copy_from_slice(bytes);
        r
    }

    fn atk(script: Vec<(Vec<u8>, Vec<Vec<u8>>)>) -> Atk<MockTransport> {
        Atk::new(MockTransport::new(script))
    }

    // Replies below are copied from a real RS7 Air (firmware 2.02).

    #[test]
    fn reads_travel_limits() {
        let a = atk(vec![(
            req(&[0x02, 0x96, 0x24]),
            vec![rep(&[
                0x02, 0x96, 0x24, 0x0c, 0xe4, 0x00, 0x32, 0x00, 0x01, 0x0c, 0xe4, 0x00, 0x01, 0x00,
                0x01,
            ])],
        )]);
        assert_eq!(
            a.travel_limits().unwrap(),
            TravelLimits {
                actuation_min: 50,
                actuation_max: 3300,
                rapid_min: 1,
                rapid_max: 3300
            }
        );
    }

    #[test]
    fn reads_a_keys_depth_and_rapid_trigger() {
        let k = KeyPos { row: 0, col: 0 };
        let a = atk(vec![
            (
                req(&[0x02, 0x96, 0x03, 0, 0]),
                vec![rep(&[0x02, 0x96, 0x03, 0, 0, 0x01, 0xf4])],
            ),
            (
                req(&[0x02, 0x96, 0x07, 0, 0]),
                vec![rep(&[0x02, 0x96, 0x07, 0, 0, 0x01, 0x00, 0x01, 0x00, 0x01])],
            ),
        ]);
        assert_eq!(a.depth(k).unwrap(), 500);
        assert_eq!(a.rapid(k).unwrap(), (true, 1, 1));
    }

    #[test]
    fn ignores_replies_for_other_keys_and_unrelated_reports() {
        let a = atk(vec![(
            req(&[0x02, 0x96, 0x03, 2, 2]),
            vec![
                rep(&[0x01, 0x00, 0x01]),
                rep(&[0x02, 0x96, 0x03, 2, 1, 0x00, 0x32]),
                rep(&[0x02, 0x96, 0x03, 2, 2, 0x00, 0x32]),
            ],
        )]);
        assert_eq!(a.depth(KeyPos { row: 2, col: 2 }).unwrap(), 50);
    }

    #[test]
    fn decodes_an_socd_pair() {
        let a = atk(vec![(
            req(&[0x02, 0x96, 0x20, 0, 0, 1, 0, 0, 0]),
            vec![rep(&[
                0x02, 0x96, 0x20, 0, 0, 1, 0, 2, 0, 0x00, 0x32, 0, 1, 3, 1, 3, 3, 0,
            ])],
        )]);
        let p = a.pair(0).unwrap();
        assert_eq!(p.mode, 2);
        assert_eq!(mode_of(p.mode), PairMode::LastPressed);
        assert_eq!(p.point, 50);
        assert!(p.rapid);
        assert_eq!(p.first, KeyPos { row: 3, col: 1 });
        assert_eq!(p.second, KeyPos { row: 3, col: 3 });
    }

    #[test]
    fn reads_the_keymap_in_chunks() {
        let m = Matrix { rows: 1, cols: 16 };
        let mut first = vec![0x12, 0, 0, 28];
        let mut second = vec![0x12, 0, 28, 4];
        for i in 0..14u8 {
            first.extend_from_slice(&[0, 4 + i]);
        }
        second.extend_from_slice(&[0, 0, 0x52, 0x21]);
        let a = atk(vec![
            (req(&[0x12, 0, 0, 28]), vec![rep(&first)]),
            (req(&[0x12, 0, 28, 4]), vec![rep(&second)]),
        ]);
        let map = a.keymap(m).unwrap();
        assert_eq!(map.len(), 16);
        assert_eq!(map[0], 4);
        assert_eq!(map[14], 0);
        assert_eq!(map[15], 0x5221);
    }

    #[test]
    fn sets_depth_and_checks_it() {
        let k = KeyPos { row: 0, col: 13 };
        let a = atk(vec![
            (
                req(&[0x03, 0x96, 0x03, 0, 13, 0x02, 0x58]),
                vec![rep(&[0x03, 0x96, 0x03, 0, 13, 0x02, 0x58])],
            ),
            (
                req(&[0x02, 0x96, 0x03, 0, 13]),
                vec![rep(&[0x02, 0x96, 0x03, 0, 13, 0x02, 0x58])],
            ),
        ]);
        apply(
            &a,
            &CapabilityValue::Actuation {
                keys: vec![k],
                depth: 600,
            },
        )
        .unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn reports_a_change_the_keyboard_did_not_keep() {
        let k = KeyPos { row: 0, col: 13 };
        let a = atk(vec![
            (
                req(&[0x03, 0x96, 0x03, 0, 13, 0x02, 0x58]),
                vec![rep(&[0x03, 0x96, 0x03, 0, 13])],
            ),
            (
                req(&[0x02, 0x96, 0x03, 0, 13]),
                vec![rep(&[0x02, 0x96, 0x03, 0, 13, 0x01, 0xf4])],
            ),
        ]);
        let err = apply(
            &a,
            &CapabilityValue::Actuation {
                keys: vec![k],
                depth: 600,
            },
        )
        .unwrap_err();
        assert!(matches!(err, AtkError::NotKept));
    }

    #[test]
    fn sets_rapid_trigger_with_release_before_press() {
        let k = KeyPos { row: 0, col: 13 };
        let a = atk(vec![
            (
                req(&[0x03, 0x96, 0x07, 0, 13, 1, 0x00, 0xc8, 0x00, 0x64]),
                vec![rep(&[0x03, 0x96, 0x07, 0, 13])],
            ),
            (
                req(&[0x02, 0x96, 0x07, 0, 13]),
                vec![rep(&[0x02, 0x96, 0x07, 0, 13, 1, 0x00, 0xc8, 0x00, 0x64])],
            ),
        ]);
        let value = CapabilityValue::RapidTrigger {
            keys: vec![k],
            enabled: true,
            press: 100,
            release: 200,
        };
        apply(&a, &value).unwrap();
    }

    #[test]
    fn a_new_pair_takes_the_shallower_point() {
        let (w, s) = (KeyPos { row: 2, col: 2 }, KeyPos { row: 3, col: 2 });
        let empty = rep(&[0x02, 0x96, 0x20, 0, 0, 1, 5, 0, 5]);
        let written = [
            0x03, 0x96, 0x20, 0, 0, 3, 5, 2, 5, 0x00, 0x32, 0, 1, 2, 2, 3, 2, 0,
        ];
        let a = atk(vec![
            (req(&[0x02, 0x96, 0x20, 0, 0, 1, 5, 0, 5]), vec![empty]),
            (
                req(&[0x02, 0x96, 0x03, 2, 2]),
                vec![rep(&[0x02, 0x96, 0x03, 2, 2, 0x00, 0x32])],
            ),
            (
                req(&[0x02, 0x96, 0x03, 3, 2]),
                vec![rep(&[0x02, 0x96, 0x03, 3, 2, 0x01, 0xf4])],
            ),
            (
                req(&[0x02, 0x96, 0x07, 2, 2]),
                vec![rep(&[0x02, 0x96, 0x07, 2, 2, 1])],
            ),
            (req(&written), vec![rep(&written[..9])]),
            (
                req(&[0x02, 0x96, 0x20, 0, 0, 1, 5, 0, 5]),
                vec![rep(&[
                    0x02, 0x96, 0x20, 0, 0, 1, 5, 2, 5, 0x00, 0x32, 0, 1, 2, 2, 3, 2, 0,
                ])],
            ),
        ]);
        let pair = KeyPair {
            slot: 5,
            first: w,
            second: s,
            mode: PairMode::LastPressed,
        };
        apply(&a, &CapabilityValue::KeyPair(pair)).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn never_writes_a_mode_it_does_not_know() {
        let a = atk(vec![]);
        let pair = KeyPair {
            slot: 0,
            first: KeyPos { row: 0, col: 0 },
            second: KeyPos { row: 0, col: 1 },
            mode: PairMode::Other,
        };
        assert!(apply(&a, &CapabilityValue::KeyPair(pair)).is_err());
        assert!(a.t.writes.lock().unwrap().is_empty());
    }
}
