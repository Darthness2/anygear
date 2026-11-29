//! ATK Hall effect keyboards (vendor 0x373B: ATK, EDGE, RS and Velota boards).
//!
//! They answer on the raw HID collection VIA uses (usage page 0xFF60, usage 0x61) with 32-byte
//! reports, but with their own commands. Hall effect settings live under VIA's "custom value"
//! id (0x96) on a channel byte: read with 0x02, write with 0x03. Replies echo the command, the
//! 0x96 and the channel. Distances are big-endian micrometres.
//!
//! Mod-tap and toggle keys use the firmware's Vial tap-dance table (40 entries: 0 to 19
//! mod-tap, 20 to 39 toggle) and DKS its own table (20 entries); a key uses one by carrying the
//! keycode TD(n) (0x5700 + n) or DKS(n) (0x7E05 + n) in the keymap, set with VIA's
//! set-keycode command. Unreferenced entries mean nothing.
//!
//! The layouts follow ATK's own web app (ATK HUB 3.2.34), cross-checked with the open-source
//! atk68 and keyboard-protocol projects, and were checked against a real RS7 Air (firmware
//! 2.02). No firmware, bootloader, flash-reset or restart commands are implemented, on purpose.

use std::fmt;
use std::io;
use std::time::{Duration, Instant};

use crate::capability::{
    CapabilityState, CapabilityValue, DksAction, DksKey, KeyDepth, KeyPair, KeyPos, KeyRapid,
    PairMode, TapHoldKey, TapHoldKind,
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
/// VIA: read and write one key's keycode on a layer.
const KEY_GET: u8 = 0x04;
const KEY_SET: u8 = 0x05;
/// Vial: dynamic entries (tap dance).
const VIAL: u8 = 0xfe;
const ENTRY: u8 = 0x0d;
const TAP_DANCE_GET: u8 = 1;
const TAP_DANCE_SET: u8 = 2;

/// Tap-dance keycodes, TD(n).
pub const TD_BASE: u16 = 0x5700;
/// Mod-tap entries are 0..20, toggle entries 20..40.
pub const TAP_HOLD_SLOTS: u8 = 20;
/// DKS keycodes, DKS(n).
pub const DKS_BASE: u16 = 0x7e05;
pub const DKS_SLOTS: u8 = 20;
/// What an unused tap-dance entry holds: no keys, a 200 ms term.
const EMPTY_TERM: u16 = 200;

const ACTUATION: u8 = 0x03;
const RAPID: u8 = 0x07;
const DEAD_ZONE: u8 = 0x0b;
const PAIRS: u8 = 0x20;
const TRAVEL: u8 = 0x24;
const DKS: u8 = 0x0f;

/// Sub-commands of the pairs and DKS channels.
const PAIR_READ: u8 = 1;
const PAIR_WRITE: u8 = 3;

const REPLY_WAIT: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub enum AtkError {
    Io(io::Error),
    NoReply,
    /// A write was answered, but reading it back showed something else.
    NotKept,
    /// Every entry of this kind is in use.
    Full(&'static str),
    /// The key has no mod-tap, toggle or DKS to remove.
    NotSpecial,
}

impl fmt::Display for AtkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtkError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            AtkError::NoReply => write!(f, "the keyboard didn't answer"),
            AtkError::NotKept => write!(f, "the keyboard didn't keep the change"),
            AtkError::Full(what) => write!(f, "all 20 {what} slots are in use; remove one first"),
            AtkError::NotSpecial => write!(f, "that key has no mod-tap, toggle or DKS on it"),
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

/// One DKS entry as the keyboard stores it: four actions, then the two points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawDks {
    /// (status, keycode) per action; keycode 0 is an unused action.
    pub actions: [(u16, u16); 4],
    pub top: u16,
    pub bottom: u16,
}

impl<T: Transport> Atk<T> {
    /// A key's keycode on the base layer.
    pub fn keycode(&self, k: KeyPos) -> Result<u16, AtkError> {
        let r = self.exchange(&[KEY_GET, 0, k.row, k.col])?;
        Ok(be(&r, 4))
    }

    pub fn set_keycode(&self, k: KeyPos, code: u16) -> Result<(), AtkError> {
        let [hi, lo] = code.to_be_bytes();
        self.exchange(&[KEY_SET, 0, k.row, k.col, hi, lo])?;
        Ok(())
    }

    /// (tap, hold, term)
    pub fn tap_dance(&self, slot: u8) -> Result<(u16, u16, u16), AtkError> {
        let r = self.exchange(&[VIAL, ENTRY, TAP_DANCE_GET, slot])?;
        Ok((be(&r, 4), be(&r, 6), be(&r, 8)))
    }

    pub fn set_tap_dance(&self, slot: u8, tap: u16, hold: u16, term: u16) -> Result<(), AtkError> {
        let [th, tl] = tap.to_be_bytes();
        let [hh, hl] = hold.to_be_bytes();
        let [mh, ml] = term.to_be_bytes();
        self.exchange(&[VIAL, ENTRY, TAP_DANCE_SET, slot, th, tl, hh, hl, mh, ml])?;
        Ok(())
    }

    pub fn dks(&self, slot: u8) -> Result<RawDks, AtkError> {
        let r = self.exchange(&[GET, CUSTOM, DKS, 0, 0, PAIR_READ, slot])?;
        let mut d = RawDks {
            top: be(&r, 23),
            bottom: be(&r, 25),
            ..RawDks::default()
        };
        for (i, a) in d.actions.iter_mut().enumerate() {
            *a = (be(&r, 7 + i * 4), be(&r, 9 + i * 4));
        }
        Ok(d)
    }

    pub fn set_dks(&self, slot: u8, d: &RawDks) -> Result<(), AtkError> {
        let mut payload = vec![SET, CUSTOM, DKS, 0, 0, PAIR_WRITE, slot];
        for (status, code) in d.actions {
            payload.extend_from_slice(&status.to_be_bytes());
            payload.extend_from_slice(&code.to_be_bytes());
        }
        payload.extend_from_slice(&d.top.to_be_bytes());
        payload.extend_from_slice(&d.bottom.to_be_bytes());
        self.exchange(&payload)?;
        Ok(())
    }
}

/// The tap-dance entry a keycode points at, if it is TD(n).
fn td_slot(code: u16) -> Option<u8> {
    (code & 0xff00 == TD_BASE && (code & 0xff) < u16::from(TAP_HOLD_SLOTS) * 2)
        .then_some(code as u8)
}

/// The DKS entry a keycode points at, if it is DKS(n).
fn dks_slot(code: u16) -> Option<u8> {
    (DKS_BASE..DKS_BASE + u16::from(DKS_SLOTS))
        .contains(&code)
        .then(|| (code - DKS_BASE) as u8)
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
        // Layer, row and column.
        KEY_GET | KEY_SET => same(1) && same(2) && same(3),
        // Entry op, get or set, entry.
        VIAL => same(1) && same(2) && same(3),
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
                Some(&PAIRS) | Some(&DKS) => same(6),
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
    // Mod-tap, toggle and DKS keys are found through the keymap, as ATK's app does.
    let mut tap_hold = Vec::new();
    let mut dks = Vec::new();
    for row in 0..m.rows {
        for col in 0..m.cols {
            let code = keymap[usize::from(row) * usize::from(m.cols) + usize::from(col)];
            if let Some(slot) = td_slot(code) {
                let (tap, hold, term) = atk.tap_dance(slot)?;
                let kind = if slot < TAP_HOLD_SLOTS {
                    TapHoldKind::ModTap
                } else {
                    TapHoldKind::Toggle
                };
                tap_hold.push(TapHoldKey {
                    row,
                    col,
                    kind,
                    tap,
                    hold,
                    term,
                });
            } else if let Some(slot) = dks_slot(code) {
                let d = atk.dks(slot)?;
                dks.push(DksKey {
                    row,
                    col,
                    actions: d
                        .actions
                        .iter()
                        .filter(|(_, code)| *code != 0)
                        .map(|&(status, code)| DksAction { code, status })
                        .collect(),
                    top: d.top,
                    bottom: d.bottom,
                });
            }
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
        CapabilityState::TapHold {
            keys: tap_hold,
            slots: TAP_HOLD_SLOTS,
        },
        CapabilityState::Dks {
            keys: dks,
            slots: DKS_SLOTS,
        },
    ])
}

/// The first entry in `range` that no key on the keymap points at.
fn free_slot(
    keymap: &[u16],
    slot_of: fn(u16) -> Option<u8>,
    range: std::ops::Range<u8>,
) -> Option<u8> {
    let used: Vec<u8> = keymap.iter().filter_map(|c| slot_of(*c)).collect();
    range.into_iter().find(|s| !used.contains(s))
}

/// Points `key` at an entry: reuses the one it already has, or takes a free one.
fn slot_for<T: Transport>(
    atk: &Atk<T>,
    m: Matrix,
    key: KeyPos,
    slot_of: fn(u16) -> Option<u8>,
    range: std::ops::Range<u8>,
    what: &'static str,
) -> Result<u8, AtkError> {
    if let Some(s) = slot_of(atk.keycode(key)?).filter(|s| range.contains(s)) {
        return Ok(s);
    }
    free_slot(&atk.keymap(m)?, slot_of, range).ok_or(AtkError::Full(what))
}

/// Sets a key's keycode and reads it back.
fn bind<T: Transport>(atk: &Atk<T>, key: KeyPos, code: u16) -> Result<(), AtkError> {
    atk.set_keycode(key, code)?;
    if atk.keycode(key)? != code {
        return Err(AtkError::NotKept);
    }
    Ok(())
}

/// Applies one change and reads it back. The definition has already checked the values.
pub fn apply<T: Transport>(
    atk: &Atk<T>,
    m: Matrix,
    value: &CapabilityValue,
) -> Result<(), AtkError> {
    match value {
        CapabilityValue::TapHold {
            key,
            kind,
            tap,
            hold,
            term,
        } => {
            let (range, what) = match kind {
                TapHoldKind::ModTap => (0..TAP_HOLD_SLOTS, "mod-tap"),
                TapHoldKind::Toggle => (TAP_HOLD_SLOTS..TAP_HOLD_SLOTS * 2, "toggle"),
            };
            let hold = if *kind == TapHoldKind::Toggle {
                0
            } else {
                *hold
            };
            let slot = slot_for(atk, m, *key, td_slot, range, what)?;
            // The entry first, so the key never points at stale settings.
            atk.set_tap_dance(slot, *tap, hold, *term)?;
            if atk.tap_dance(slot)? != (*tap, hold, *term) {
                return Err(AtkError::NotKept);
            }
            bind(atk, *key, TD_BASE + u16::from(slot))?;
        }
        CapabilityValue::Dks { key, actions } => {
            let reused = dks_slot(atk.keycode(*key)?);
            let slot = match reused {
                Some(s) => s,
                None => free_slot(&atk.keymap(m)?, dks_slot, 0..DKS_SLOTS)
                    .ok_or(AtkError::Full("DKS"))?,
            };
            // Travel points: an entry being edited keeps its own; a new one uses the keyboard's
            // (0, 0). The RS7 Air ignores points written here and always uses its own.
            let (top, bottom) = match reused {
                Some(_) => {
                    let old = atk.dks(slot)?;
                    (old.top, old.bottom)
                }
                None => (0, 0),
            };
            let mut d = RawDks {
                top,
                bottom,
                ..RawDks::default()
            };
            for (raw, a) in d.actions.iter_mut().zip(actions) {
                *raw = (a.status, a.code);
            }
            atk.set_dks(slot, &d)?;
            if atk.dks(slot)?.actions != d.actions {
                return Err(AtkError::NotKept);
            }
            bind(atk, *key, DKS_BASE + u16::from(slot))?;
        }
        CapabilityValue::PlainKey { key, code } => {
            let current = atk.keycode(*key)?;
            if td_slot(current).is_none() && dks_slot(current).is_none() {
                return Err(AtkError::NotSpecial);
            }
            bind(atk, *key, *code)?;
            // Empty the entry it used, unless another key still points at it.
            if atk.keymap(m)?.contains(&current) {
                return Ok(());
            }
            if let Some(slot) = td_slot(current) {
                atk.set_tap_dance(slot, 0, 0, EMPTY_TERM)?;
            } else if let Some(slot) = dks_slot(current) {
                atk.set_dks(slot, &RawDks::default())?;
            }
        }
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

    /// The RS7 Air's matrix, for tests that don't depend on it.
    const M: Matrix = Matrix { rows: 6, cols: 15 };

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
            M,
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
            M,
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
        apply(&a, M, &value).unwrap();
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
        apply(&a, M, &CapabilityValue::KeyPair(pair)).unwrap();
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
        assert!(apply(&a, M, &CapabilityValue::KeyPair(pair)).is_err());
        assert!(a.t.writes.lock().unwrap().is_empty());
    }

    // Mod-tap, toggle and DKS. Reply shapes are from a real RS7 Air.

    #[test]
    fn reads_an_empty_tap_dance_entry() {
        let a = atk(vec![(
            req(&[0xfe, 0x0d, 0x01, 3]),
            vec![rep(&[0xfe, 0x0d, 0x01, 3, 0, 0, 0, 0, 0x00, 0xc8])],
        )]);
        assert_eq!(a.tap_dance(3).unwrap(), (0, 0, 200));
    }

    #[test]
    fn recognises_tap_dance_and_dks_keycodes() {
        assert_eq!(td_slot(0x5700), Some(0));
        assert_eq!(td_slot(0x5727), Some(39));
        assert_eq!(td_slot(0x5728), None);
        assert_eq!(dks_slot(0x7e05), Some(0));
        assert_eq!(dks_slot(0x7e18), Some(19));
        assert_eq!(dks_slot(0x7e19), None);
        assert_eq!(dks_slot(0x5221), None, "Fn is MO(1), not DKS");
    }

    #[test]
    fn makes_a_key_mod_tap_in_the_first_free_slot() {
        let insert = KeyPos { row: 0, col: 13 };
        let m = Matrix { rows: 1, cols: 14 };
        // Keymap: one key already uses TD(0), so the new key gets TD(1).
        let mut map = vec![0x12, 0, 0, 28];
        for c in 0..14u16 {
            let code = if c == 0 { 0x5700 } else { 0x04 + c };
            map.extend_from_slice(&code.to_be_bytes());
        }
        let entry = [0xfe, 0x0d, 0x02, 1, 0x00, 0x49, 0x00, 0xe1, 0x00, 0xc8];
        let a = atk(vec![
            (
                req(&[0x04, 0, 0, 13]),
                vec![rep(&[0x04, 0, 0, 13, 0x00, 0x49])],
            ),
            (req(&[0x12, 0, 0, 28]), vec![rep(&map)]),
            (req(&entry), vec![rep(&entry)]),
            (
                req(&[0xfe, 0x0d, 0x01, 1]),
                vec![rep(&[
                    0xfe, 0x0d, 0x01, 1, 0x00, 0x49, 0x00, 0xe1, 0x00, 0xc8,
                ])],
            ),
            (
                req(&[0x05, 0, 0, 13, 0x57, 0x01]),
                vec![rep(&[0x05, 0, 0, 13, 0x57, 0x01])],
            ),
            (
                req(&[0x04, 0, 0, 13]),
                vec![rep(&[0x04, 0, 0, 13, 0x57, 0x01])],
            ),
        ]);
        let value = CapabilityValue::TapHold {
            key: insert,
            kind: TapHoldKind::ModTap,
            tap: 0x49,
            hold: 0xe1,
            term: 200,
        };
        apply(&a, m, &value).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn writes_dks_actions_big_endian_and_binds_the_key() {
        let w = KeyPos { row: 2, col: 2 };
        let m = Matrix { rows: 3, cols: 15 };
        // Already DKS(4): reuse that entry, keeping its points, without reading the keymap.
        let mut old = vec![0x02, 0x96, 0x0f, 0, 0, 1, 4];
        old.extend_from_slice(&[0; 16]);
        old.extend_from_slice(&[0x01, 0xf4, 0x0b, 0xb8]);
        let mut written = vec![0x03, 0x96, 0x0f, 0, 0, 3, 4];
        written.extend_from_slice(&[0x00, 0xff, 0x00, 0x1a]); // W held from point 1 to point 4
        written.extend_from_slice(&[0x00, 0x01, 0x00, 0xe1]); // Shift tapped at point 1
        written.extend_from_slice(&[0; 8]);
        written.extend_from_slice(&[0x01, 0xf4, 0x0b, 0xb8]); // 0.5 mm and 3.0 mm
        let mut read_back = written.clone();
        read_back[0] = 0x02;
        read_back[5] = 1;
        let a = atk(vec![
            (
                req(&[0x04, 0, 2, 2]),
                vec![rep(&[0x04, 0, 2, 2, 0x7e, 0x09])],
            ),
            (req(&[0x02, 0x96, 0x0f, 0, 0, 1, 4]), vec![rep(&old)]),
            (req(&written), vec![rep(&written[..7])]),
            (req(&[0x02, 0x96, 0x0f, 0, 0, 1, 4]), vec![rep(&read_back)]),
            (
                req(&[0x05, 0, 2, 2, 0x7e, 0x09]),
                vec![rep(&[0x05, 0, 2, 2, 0x7e, 0x09])],
            ),
            (
                req(&[0x04, 0, 2, 2]),
                vec![rep(&[0x04, 0, 2, 2, 0x7e, 0x09])],
            ),
        ]);
        let value = CapabilityValue::Dks {
            key: w,
            actions: vec![
                DksAction {
                    code: 0x1a,
                    status: 0xff,
                },
                DksAction {
                    code: 0xe1,
                    status: 0x01,
                },
            ],
        };
        apply(&a, m, &value).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn a_plain_key_empties_the_entry_it_used() {
        let insert = KeyPos { row: 0, col: 1 };
        let m = Matrix { rows: 1, cols: 2 };
        let a = atk(vec![
            (
                req(&[0x04, 0, 0, 1]),
                vec![rep(&[0x04, 0, 0, 1, 0x57, 0x02])],
            ),
            (
                req(&[0x05, 0, 0, 1, 0x00, 0x49]),
                vec![rep(&[0x05, 0, 0, 1, 0x00, 0x49])],
            ),
            (
                req(&[0x04, 0, 0, 1]),
                vec![rep(&[0x04, 0, 0, 1, 0x00, 0x49])],
            ),
            (
                req(&[0x12, 0, 0, 4]),
                vec![rep(&[0x12, 0, 0, 4, 0x00, 0x29, 0x00, 0x49])],
            ),
            (
                req(&[0xfe, 0x0d, 0x02, 2, 0, 0, 0, 0, 0x00, 0xc8]),
                vec![rep(&[0xfe, 0x0d, 0x02, 2])],
            ),
        ]);
        apply(
            &a,
            m,
            &CapabilityValue::PlainKey {
                key: insert,
                code: 0x49,
            },
        )
        .unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn refuses_to_remap_a_plain_key() {
        let a = atk(vec![(
            req(&[0x04, 0, 0, 1]),
            vec![rep(&[0x04, 0, 0, 1, 0x00, 0x49])],
        )]);
        let err = apply(
            &a,
            Matrix { rows: 1, cols: 2 },
            &CapabilityValue::PlainKey {
                key: KeyPos { row: 0, col: 1 },
                code: 0x04,
            },
        )
        .unwrap_err();
        assert!(matches!(err, AtkError::NotSpecial));
        assert_eq!(a.t.writes.lock().unwrap().len(), 1, "only the read");
    }
}
