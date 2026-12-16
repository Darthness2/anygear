//! Wooting Hall effect keyboards with ARM firmware (vendor 0x31E3: Two HE (ARM), 60HE (ARM),
//! 60HE+, 60HE v2, 80HE, 80HE+).
//!
//! They take settings on a vendor collection (usage page 0xFF55, usage 1). A command is an
//! 8-byte feature report, `[1, D1, DA, command, p3, p2, p1, p0]`; the answer comes back as an
//! input report, `[report ID, D1, DA, command, status, length (2 bytes, little-endian), data]`,
//! with status 0x88 for done. Settings are protobuf messages: read with a command, written as an
//! output report `[report ID, D1, DA, type, flags, length (2 bytes), message]`, padded to the
//! smallest of the interface's six output reports (32, 62, 254, 510, 1022 or 2046 bytes) that
//! fits. `flags` is 0 for the profile in use (live, until the keyboard reloads its profile) or
//! `slot << 1 | 1` to save into a profile slot; AnyGear writes both, so a change works at once
//! and stays.
//!
//! Distances are `0x4000 + mm × 4096`. A key is `row << 5 | column` on the matrix Wooting's RGB
//! SDK documents. Messages are edited field by field, so fields AnyGear doesn't know keep their
//! values: the firmware refuses messages that leave fields out.
//!
//! Sources, facts only: Wooting's own wooting-rgb-sdk (MPL-2.0) for the command framing and the
//! matrix, eng1n88r/wooting (MIT) for the commands, message layouts and distances, checked on a
//! 60HE+, and the OpenMouse keyboard-protocol notes for Wootility's own writes (per-key
//! actuation, per-key rapid trigger and the debounce switch, captured from Wootility 5.4).
//! Nobody has tried AnyGear with a Wooting yet. The older AVR boards (One, Two, Two HE and 60HE
//! before ARM) speak another variant and are left out, and so are firmware updates, factory
//! reset and profile creation, on purpose.

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue, KeyDepth, KeyPos, KeyRapid};
use crate::clock::{self, Instant};
use crate::transport::Transport;

pub const VENDOR: u16 = 0x31e3;
/// The configuration collection.
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff55, 0x01, None)];

const MAGIC: [u8; 2] = [0xd1, 0xda];
const STATUS_OK: u8 = 0x88;
const REPLY_WAIT: Duration = Duration::from_millis(1000);

/// Read commands.
const GET_ACTIVE_PROFILE: u8 = 11;
const GET_KEYBOARD_PROFILE: u8 = 39;
const GET_ACTUATION: u8 = 49;
const GET_GLOBAL_SETTINGS: u8 = 51;
const GET_RAPID_TRIGGER: u8 = 61;

/// Output report types (a separate numbering from the commands).
const SET_KEYBOARD_PROFILE: u8 = 0x11;
const SET_ACTUATION: u8 = 0x15;
const SET_GLOBAL_SETTINGS: u8 = 0x17;
const SET_RAPID_TRIGGER: u8 = 0x1d;

/// Output report IDs and their sizes without the ID.
const OUTPUT_REPORTS: [(u8, usize); 6] =
    [(1, 32), (2, 62), (3, 254), (4, 510), (5, 1022), (6, 2046)];

/// Wootility's limits for per-key rapid trigger groups.
const GROUP_KEYS: usize = 10;
const GROUPS: usize = 30;

/// What the switches and AnyGear allow, in micrometres.
pub const TRAVEL_MIN: u16 = 100;
pub const TRAVEL_MAX: u16 = 4000;

#[derive(Debug)]
pub enum WootingError {
    Io(io::Error),
    NoReply,
    /// The keyboard answered the command with this status instead of done.
    Refused(u8),
    /// A message that doesn't parse.
    Garbled,
    /// A write was taken, but reading it back showed something else.
    NotKept,
    /// More different rapid trigger settings than the keyboard can hold.
    TooManyGroups,
    Invalid,
}

impl fmt::Display for WootingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WootingError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            WootingError::NoReply => write!(f, "the keyboard didn't answer; if Wootility is open, close it and try again"),
            WootingError::Refused(s) => write!(f, "the keyboard refused the request (status {s:#04x}); its firmware may be too old, so update it with Wootility"),
            WootingError::Garbled => write!(f, "the keyboard's answer didn't make sense"),
            WootingError::NotKept => write!(f, "the keyboard didn't keep the change"),
            WootingError::TooManyGroups => write!(f, "the keyboard holds at most {GROUPS} groups of {GROUP_KEYS} keys with their own rapid trigger; give more keys the same setting"),
            WootingError::Invalid => write!(f, "that isn't a setting this keyboard offers"),
        }
    }
}

impl From<io::Error> for WootingError {
    fn from(e: io::Error) -> Self {
        WootingError::Io(e)
    }
}

/// Micrometres as the keyboard counts them.
pub fn to_raw(um: u16) -> u32 {
    0x4000 + ((u32::from(um) * 4096 + 500) / 1000).min(0x3fff)
}

/// The keyboard's count as micrometres.
pub fn from_raw(raw: u32) -> u16 {
    let steps = raw.saturating_sub(0x4000).min(0x3fff);
    ((steps * 1000 + 2048) / 4096) as u16
}

/// A key's number on the matrix.
pub fn matrix_id(k: KeyPos) -> u32 {
    u32::from(k.row) << 5 | u32::from(k.col)
}

// ----- protobuf, just enough to edit fields in place ------------------------------------------

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn get_varint(bytes: &[u8], at: &mut usize) -> Result<u64, WootingError> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *bytes.get(*at).ok_or(WootingError::Garbled)?;
        *at += 1;
        v |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err(WootingError::Garbled)
}

/// One field of a message, kept as its bytes so it can be written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    number: u32,
    /// 0 varint, 2 bytes (others are kept but never read).
    wire: u8,
    /// The varint's value, for wire type 0.
    value: u64,
    /// The contents, for wire type 2.
    body: Vec<u8>,
    /// The whole field as it was sent, tag included.
    raw: Vec<u8>,
}

fn fields(message: &[u8]) -> Result<Vec<Field>, WootingError> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < message.len() {
        let start = at;
        let tag = get_varint(message, &mut at)?;
        let number = (tag >> 3) as u32;
        let wire = (tag & 7) as u8;
        if number == 0 {
            return Err(WootingError::Garbled);
        }
        let (mut value, mut body) = (0, Vec::new());
        match wire {
            0 => value = get_varint(message, &mut at)?,
            1 => at += 8,
            2 => {
                let len = get_varint(message, &mut at)? as usize;
                let end = at.checked_add(len).ok_or(WootingError::Garbled)?;
                body = message.get(at..end).ok_or(WootingError::Garbled)?.to_vec();
                at = end;
            }
            5 => at += 4,
            _ => return Err(WootingError::Garbled),
        }
        let raw = message
            .get(start..at)
            .ok_or(WootingError::Garbled)?
            .to_vec();
        out.push(Field {
            number,
            wire,
            value,
            body,
            raw,
        });
    }
    Ok(out)
}

fn varint_field(number: u32, value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    put_varint(&mut out, u64::from(number) << 3);
    put_varint(&mut out, value);
    out
}

fn bytes_field(number: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    put_varint(&mut out, u64::from(number) << 3 | 2);
    put_varint(&mut out, body.len() as u64);
    out.extend_from_slice(body);
    out
}

/// The varints of a repeated field, whether sent one by one or packed.
fn repeated(fs: &[Field], number: u32) -> Result<Vec<u64>, WootingError> {
    let mut out = Vec::new();
    for f in fs.iter().filter(|f| f.number == number) {
        match f.wire {
            0 => out.push(f.value),
            2 => {
                let mut at = 0;
                while at < f.body.len() {
                    out.push(get_varint(&f.body, &mut at)?);
                }
            }
            _ => return Err(WootingError::Garbled),
        }
    }
    Ok(out)
}

fn varint_of(fs: &[Field], number: u32) -> Option<u64> {
    fs.iter()
        .find(|f| f.number == number && f.wire == 0)
        .map(|f| f.value)
}

/// The message with these varint fields set (`None` removes one), every other field kept.
fn with_varints(message: &[u8], changes: &[(u32, Option<u64>)]) -> Result<Vec<u8>, WootingError> {
    // Changed fields stay where they were; new ones go at the end.
    let mut out = Vec::new();
    let mut done = Vec::new();
    for f in fields(message)? {
        match changes.iter().find(|(n, _)| *n == f.number) {
            None => out.extend_from_slice(&f.raw),
            Some((number, value)) => {
                if let (Some(v), false) = (value, done.contains(number)) {
                    out.extend(varint_field(*number, *v));
                }
                done.push(*number);
            }
        }
    }
    for (number, value) in changes {
        if let (Some(v), false) = (value, done.contains(number)) {
            out.extend(varint_field(*number, *v));
        }
    }
    Ok(out)
}

// ----- the settings, as AnyGear reads them -----------------------------------------------------

/// The profile's settings for every key without its own (KeyboardProfile, field 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base {
    pub actuation: u16,
    pub rapid: bool,
    pub press: u16,
    pub release: u16,
}

fn base_of(message: &[u8]) -> Result<Base, WootingError> {
    let outer = fields(message)?;
    let payload = outer
        .iter()
        .find(|f| f.number == 1 && f.wire == 2)
        .ok_or(WootingError::Garbled)?;
    let p = fields(&payload.body)?;
    let distance = |n| varint_of(&p, n).map(|v| from_raw(v as u32));
    let press = distance(4).unwrap_or(TRAVEL_MIN);
    Ok(Base {
        actuation: distance(1).ok_or(WootingError::Garbled)?,
        rapid: varint_of(&p, 3).unwrap_or(0) != 0,
        press,
        // Only sent while the release distance differs (split sensitivity).
        release: distance(8).filter(|r| *r != 0).unwrap_or(press),
    })
}

fn with_base(message: &[u8], base: &Base) -> Result<Vec<u8>, WootingError> {
    let outer = fields(message)?;
    let payload = outer
        .iter()
        .find(|f| f.number == 1 && f.wire == 2)
        .ok_or(WootingError::Garbled)?;
    let edited = with_varints(
        &payload.body,
        &[
            (1, Some(u64::from(to_raw(base.actuation)))),
            (3, Some(u64::from(base.rapid))),
            (4, Some(u64::from(to_raw(base.press)))),
            (
                8,
                (base.release != base.press).then(|| u64::from(to_raw(base.release))),
            ),
        ],
    )?;
    let mut out = Vec::new();
    for f in outer {
        if f.number == 1 {
            out.extend(bytes_field(1, &edited));
        } else {
            out.extend_from_slice(&f.raw);
        }
    }
    Ok(out)
}

/// Keys with their own actuation point: matrix ID to micrometres, in the keyboard's order.
fn overrides_of(message: &[u8]) -> Result<Vec<(u32, u16)>, WootingError> {
    let outer = fields(message)?;
    let mut out = Vec::new();
    for f in outer.iter().filter(|f| f.number == 4 && f.wire == 2) {
        for packed in repeated(&fields(&f.body)?, 1)? {
            out.push(((packed & 0xffff) as u32, from_raw((packed >> 16) as u32)));
        }
    }
    Ok(out)
}

fn with_overrides(message: &[u8], overrides: &[(u32, u16)]) -> Result<Vec<u8>, WootingError> {
    let outer = fields(message)?;
    let mut inner_rest = Vec::new();
    for f in outer.iter().filter(|f| f.number == 4 && f.wire == 2) {
        for g in fields(&f.body)? {
            if g.number != 1 {
                inner_rest.extend_from_slice(&g.raw);
            }
        }
    }
    let mut out = Vec::new();
    for f in &outer {
        if f.number != 4 {
            out.extend_from_slice(&f.raw);
        }
    }
    if !overrides.is_empty() || !inner_rest.is_empty() {
        let mut inner = inner_rest;
        for (id, um) in overrides {
            inner.extend(varint_field(
                1,
                u64::from(to_raw(*um)) << 16 | u64::from(*id),
            ));
        }
        out.extend(bytes_field(4, &inner));
    }
    Ok(out)
}

/// What a group of keys has for rapid trigger: their own distances (on), or just on or off with
/// the profile's distances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rapid {
    Own {
        press: u16,
        release: u16,
        /// Wootility's "continuous" switch, kept as it was.
        continuous: Option<bool>,
    },
    Switch(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    keys: Vec<u32>,
    rapid: Rapid,
}

fn groups_of(message: &[u8]) -> Result<Vec<Group>, WootingError> {
    let mut out = Vec::new();
    for f in fields(message)?
        .iter()
        .filter(|f| f.number == 1 && f.wire == 2)
    {
        let g = fields(&f.body)?;
        let keys = repeated(&g, 1)?.into_iter().map(|k| k as u32).collect();
        let rapid = match g.iter().find(|f| f.number == 2 && f.wire == 2) {
            Some(config) => {
                let c = fields(&config.body)?;
                let press = varint_of(&c, 1).map_or(TRAVEL_MIN, |v| from_raw(v as u32));
                Rapid::Own {
                    press,
                    release: varint_of(&c, 2).map_or(press, |v| from_raw(v as u32)),
                    continuous: varint_of(&c, 3).map(|v| v != 0),
                }
            }
            None => Rapid::Switch(varint_of(&g, 3).unwrap_or(0) != 0),
        };
        out.push(Group { keys, rapid });
    }
    Ok(out)
}

fn groups_message(groups: &[Group]) -> Vec<u8> {
    let mut out = Vec::new();
    for group in groups {
        let mut g = Vec::new();
        for k in &group.keys {
            g.extend(varint_field(1, u64::from(*k)));
        }
        match group.rapid {
            Rapid::Own {
                press,
                release,
                continuous,
            } => {
                let mut c = varint_field(1, u64::from(to_raw(press)));
                if release != press {
                    c.extend(varint_field(2, u64::from(to_raw(release))));
                }
                if let Some(on) = continuous {
                    c.extend(varint_field(3, u64::from(on)));
                }
                g.extend(bytes_field(2, &c));
            }
            Rapid::Switch(on) => g.extend(varint_field(3, u64::from(on))),
        }
        out.extend(bytes_field(1, &g));
    }
    out
}

fn debounce_of(message: &[u8]) -> Result<bool, WootingError> {
    Ok(varint_of(&fields(message)?, 3).unwrap_or(0) != 0)
}

// ----- talking to the keyboard -----------------------------------------------------------------

pub struct Wooting<T: Transport> {
    t: T,
}

impl<T: Transport> Wooting<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    /// Sends a command and returns the data of its answer.
    fn command(&self, command: u8, p3: u8) -> Result<Vec<u8>, WootingError> {
        let report = [1, MAGIC[0], MAGIC[1], command, p3, 0, 0, 0];
        for _ in 0..2 {
            self.t.send_feature(&report)?;
            let deadline = Instant::now() + REPLY_WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                let Some(reply) = self.t.read(left)? else {
                    break;
                };
                if reply.len() >= 7 && reply[1..3] == MAGIC && reply[3] == command {
                    if reply[4] != STATUS_OK {
                        return Err(WootingError::Refused(reply[4]));
                    }
                    let len = usize::from(u16::from_le_bytes([reply[5], reply[6]]));
                    return reply
                        .get(7..7 + len)
                        .map(<[u8]>::to_vec)
                        .ok_or(WootingError::Garbled);
                }
                if left.is_zero() {
                    break;
                }
            }
        }
        Err(WootingError::NoReply)
    }

    /// Writes a message as an output report.
    fn send(&self, kind: u8, flags: u8, message: &[u8]) -> Result<(), WootingError> {
        let needed = 6 + message.len();
        let (id, size) = OUTPUT_REPORTS
            .into_iter()
            .find(|(_, size)| *size >= needed)
            .ok_or(WootingError::Invalid)?;
        let len = (message.len() as u16).to_le_bytes();
        let mut report = vec![id, MAGIC[0], MAGIC[1], kind, flags, len[0], len[1]];
        report.extend_from_slice(message);
        report.resize(size + 1, 0);
        self.t.write(&report)?;
        Ok(())
    }

    /// Writes to the profile in use and saves it to its slot.
    fn send_live_and_saved(&self, kind: u8, slot: u8, message: &[u8]) -> Result<(), WootingError> {
        self.send(kind, 0, message)?;
        self.send(kind, slot << 1 | 1, message)?;
        // Give the keyboard a moment to write its flash before the next read.
        clock::sleep(Duration::from_millis(30));
        Ok(())
    }

    /// The profile slot in use, 0 to 3.
    pub fn active_slot(&self) -> Result<u8, WootingError> {
        let slot = *self
            .command(GET_ACTIVE_PROFILE, 0)?
            .first()
            .ok_or(WootingError::Garbled)?;
        if slot > 15 {
            return Err(WootingError::Garbled);
        }
        Ok(slot)
    }

    fn keyboard_profile(&self, slot: u8) -> Result<Vec<u8>, WootingError> {
        self.command(GET_KEYBOARD_PROFILE, slot)
    }

    fn actuation_profile(&self, slot: u8) -> Result<Vec<u8>, WootingError> {
        self.command(GET_ACTUATION, slot)
    }

    fn rapid_profile(&self, slot: u8) -> Result<Vec<u8>, WootingError> {
        self.command(GET_RAPID_TRIGGER, slot)
    }

    fn global_settings(&self) -> Result<Vec<u8>, WootingError> {
        self.command(GET_GLOBAL_SETTINGS, 0)
    }
}

/// The keys of one keyboard: each matrix position with what it types, and positions that are
/// part of another key (a long space bar has several sensors) and follow it.
pub struct Layout {
    pub keys: Vec<(KeyPos, u16)>,
    /// (key, a position that follows it)
    pub linked: Vec<(KeyPos, KeyPos)>,
}

impl Layout {
    /// The matrix IDs a change to these keys goes to.
    fn ids(&self, keys: &[KeyPos]) -> Vec<u32> {
        let mut out = Vec::new();
        for k in keys {
            out.push(matrix_id(*k));
            out.extend(
                self.linked
                    .iter()
                    .filter(|(main, _)| main == k)
                    .map(|(_, twin)| matrix_id(*twin)),
            );
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    fn is_all(&self, keys: &[KeyPos]) -> bool {
        self.keys.iter().all(|(k, _)| keys.contains(k))
    }
}

/// Every setting AnyGear shows for the keyboard.
pub fn read_all<T: Transport>(
    kb: &Wooting<T>,
    layout: &Layout,
    debounce: bool,
) -> Result<Vec<CapabilityState>, WootingError> {
    let slot = kb.active_slot()?;
    let base = base_of(&kb.keyboard_profile(slot)?)?;
    let overrides = overrides_of(&kb.actuation_profile(slot)?)?;
    let groups = groups_of(&kb.rapid_profile(slot)?)?;
    let depth_of = |k: KeyPos| {
        let id = matrix_id(k);
        overrides
            .iter()
            .rev()
            .find(|(o, _)| *o == id)
            .map_or(base.actuation, |(_, um)| *um)
    };
    let rapid_of = |k: KeyPos| {
        let id = matrix_id(k);
        let (enabled, press, release) = match groups.iter().find(|g| g.keys.contains(&id)) {
            Some(Group {
                rapid: Rapid::Own { press, release, .. },
                ..
            }) => (true, *press, *release),
            Some(Group {
                rapid: Rapid::Switch(on),
                ..
            }) => (*on, base.press, base.release),
            None => (base.rapid, base.press, base.release),
        };
        KeyRapid {
            row: k.row,
            col: k.col,
            enabled,
            press,
            release,
        }
    };
    let mut caps = vec![
        CapabilityState::Actuation {
            keys: layout
                .keys
                .iter()
                .map(|(k, code)| KeyDepth {
                    row: k.row,
                    col: k.col,
                    code: *code,
                    depth: depth_of(*k),
                })
                .collect(),
            min: TRAVEL_MIN,
            max: TRAVEL_MAX,
        },
        CapabilityState::RapidTrigger {
            keys: layout.keys.iter().map(|(k, _)| rapid_of(*k)).collect(),
            min: TRAVEL_MIN,
            max: TRAVEL_MAX,
        },
    ];
    if debounce {
        caps.push(CapabilityState::Debounce {
            enabled: debounce_of(&kb.global_settings()?)?,
        });
    }
    Ok(caps)
}

/// Makes one change and reads it back.
pub fn apply<T: Transport>(
    kb: &Wooting<T>,
    layout: &Layout,
    value: &CapabilityValue,
) -> Result<(), WootingError> {
    match value {
        CapabilityValue::Actuation { keys, depth } => set_actuation(kb, layout, keys, *depth),
        CapabilityValue::RapidTrigger {
            keys,
            enabled,
            press,
            release,
        } => set_rapid(kb, layout, keys, *enabled, *press, *release),
        CapabilityValue::Debounce(on) => set_debounce(kb, *on),
        _ => Err(WootingError::Invalid),
    }
}

fn in_range(um: u16) -> bool {
    (TRAVEL_MIN..=TRAVEL_MAX).contains(&um)
}

/// Whether two distances are the same as the keyboard stores them.
fn same(a: u16, b: u16) -> bool {
    to_raw(a) == to_raw(b)
}

fn set_actuation<T: Transport>(
    kb: &Wooting<T>,
    layout: &Layout,
    keys: &[KeyPos],
    depth: u16,
) -> Result<(), WootingError> {
    if keys.is_empty() || !in_range(depth) {
        return Err(WootingError::Invalid);
    }
    let slot = kb.active_slot()?;
    let profile = kb.keyboard_profile(slot)?;
    let base = base_of(&profile)?;
    let current = kb.actuation_profile(slot)?;
    let mut overrides = overrides_of(&current)?;
    let ids = layout.ids(keys);
    overrides.retain(|(id, _)| !ids.contains(id));
    if layout.is_all(keys) {
        // Every key: the profile's own actuation point, and no key keeps its own.
        let edited = with_base(
            &profile,
            &Base {
                actuation: depth,
                ..base
            },
        )?;
        let rapid = kb.rapid_profile(slot)?;
        kb.send_live_and_saved(SET_RAPID_TRIGGER, slot, &rapid)?;
        kb.send_live_and_saved(SET_KEYBOARD_PROFILE, slot, &edited)?;
        kb.send_live_and_saved(SET_ACTUATION, slot, &with_overrides(&current, &[])?)?;
    } else {
        if !same(depth, base.actuation) {
            overrides.extend(ids.iter().map(|id| (*id, depth)));
        }
        kb.send_live_and_saved(SET_ACTUATION, slot, &with_overrides(&current, &overrides)?)?;
    }
    // Read back what was saved.
    let base = base_of(&kb.keyboard_profile(slot)?)?;
    let overrides = overrides_of(&kb.actuation_profile(slot)?)?;
    let kept = ids.iter().all(|id| {
        let now = overrides
            .iter()
            .rev()
            .find(|(o, _)| o == id)
            .map_or(base.actuation, |(_, um)| *um);
        same(now, depth)
    });
    if kept {
        Ok(())
    } else {
        Err(WootingError::NotKept)
    }
}

fn set_rapid<T: Transport>(
    kb: &Wooting<T>,
    layout: &Layout,
    keys: &[KeyPos],
    enabled: bool,
    press: u16,
    release: u16,
) -> Result<(), WootingError> {
    if keys.is_empty() || !in_range(press) || !in_range(release) {
        return Err(WootingError::Invalid);
    }
    let slot = kb.active_slot()?;
    let profile = kb.keyboard_profile(slot)?;
    let base = base_of(&profile)?;
    let mut groups = groups_of(&kb.rapid_profile(slot)?)?;
    let ids = layout.ids(keys);
    for g in &mut groups {
        g.keys.retain(|k| !ids.contains(k));
    }
    groups.retain(|g| !g.keys.is_empty());
    let all = layout.is_all(keys);
    if all {
        // Every key: the profile's own switch and distances, and no key keeps its own.
        groups.clear();
        let edited = with_base(
            &profile,
            &Base {
                rapid: enabled,
                press,
                release,
                ..base
            },
        )?;
        kb.send_live_and_saved(SET_RAPID_TRIGGER, slot, &groups_message(&groups))?;
        kb.send_live_and_saved(SET_KEYBOARD_PROFILE, slot, &edited)?;
    } else {
        let rapid = if !enabled {
            Rapid::Switch(false)
        } else if same(press, base.press) && same(release, base.release) {
            Rapid::Switch(true)
        } else {
            Rapid::Own {
                press,
                release,
                continuous: None,
            }
        };
        let follows_profile = rapid == Rapid::Switch(base.rapid)
            && (!enabled || (same(press, base.press) && same(release, base.release)));
        if !follows_profile {
            for chunk in ids.chunks(GROUP_KEYS) {
                groups.push(Group {
                    keys: chunk.to_vec(),
                    rapid,
                });
            }
        }
        let message = groups_message(&regroup(groups));
        if fields(&message)?.len() > GROUPS {
            return Err(WootingError::TooManyGroups);
        }
        kb.send_live_and_saved(SET_RAPID_TRIGGER, slot, &message)?;
    }
    // Read back what was saved.
    let base = base_of(&kb.keyboard_profile(slot)?)?;
    let groups = groups_of(&kb.rapid_profile(slot)?)?;
    let kept = ids.iter().all(|id| {
        let (on, p, r) = match groups.iter().find(|g| g.keys.contains(id)).map(|g| g.rapid) {
            Some(Rapid::Own { press, release, .. }) => (true, press, release),
            Some(Rapid::Switch(on)) => (on, base.press, base.release),
            None => (base.rapid, base.press, base.release),
        };
        on == enabled && (!enabled || (same(p, press) && same(r, release)))
    });
    if kept {
        Ok(())
    } else {
        Err(WootingError::NotKept)
    }
}

/// Merges groups with the same setting, at most 10 keys each, so they fit the keyboard's 30.
fn regroup(groups: Vec<Group>) -> Vec<Group> {
    let mut merged: Vec<(Rapid, Vec<u32>)> = Vec::new();
    for g in groups {
        match merged.iter_mut().find(|(r, _)| *r == g.rapid) {
            Some((_, keys)) => keys.extend(g.keys),
            None => merged.push((g.rapid, g.keys)),
        }
    }
    let mut out = Vec::new();
    for (rapid, mut keys) in merged {
        keys.sort_unstable();
        keys.dedup();
        for chunk in keys.chunks(GROUP_KEYS) {
            out.push(Group {
                keys: chunk.to_vec(),
                rapid,
            });
        }
    }
    out
}

fn set_debounce<T: Transport>(kb: &Wooting<T>, on: bool) -> Result<(), WootingError> {
    let current = kb.global_settings()?;
    if debounce_of(&current)? == on {
        return Ok(());
    }
    let edited = with_varints(&current, &[(3, Some(u64::from(on)))])?;
    // Wootility 5.4 sent this with flags 0; one other project found flags 1. Try 0 first and read
    // back, then 1: it is the same whole message either way.
    for flags in [0, 1] {
        kb.send(SET_GLOBAL_SETTINGS, flags, &edited)?;
        clock::sleep(Duration::from_millis(30));
        if debounce_of(&kb.global_settings()?)? == on {
            return Ok(());
        }
    }
    Err(WootingError::NotKept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn reply(command: u8, data: &[u8]) -> Vec<u8> {
        let len = (data.len() as u16).to_le_bytes();
        let mut r = vec![1, 0xd1, 0xda, command, STATUS_OK, len[0], len[1]];
        r.extend_from_slice(data);
        r.resize(33, 0);
        r
    }

    fn ask(command: u8, slot: u8) -> Vec<u8> {
        vec![1, 0xd1, 0xda, command, slot, 0, 0, 0]
    }

    fn out(kind: u8, flags: u8, message: &[u8]) -> Vec<u8> {
        let len = (message.len() as u16).to_le_bytes();
        let mut r = vec![1, 0xd1, 0xda, kind, flags, len[0], len[1]];
        r.extend_from_slice(message);
        r.resize(33, 0);
        r
    }

    /// Esc, 1 and the 60HE+'s space bar (three sensors).
    fn layout() -> Layout {
        let k = |row, col| KeyPos { row, col };
        Layout {
            keys: vec![(k(1, 0), 0x29), (k(1, 1), 0x1e), (k(5, 6), 0x2c)],
            linked: vec![(k(5, 6), k(5, 4)), (k(5, 6), k(5, 8))],
        }
    }

    /// A KeyboardProfile as a 60HE+ sends it: 2.0 mm actuation, rapid trigger off at 0.1 mm.
    fn profile(actuation: u16, rapid: bool, press: u16) -> Vec<u8> {
        let mut p = varint_field(1, u64::from(to_raw(actuation)));
        p.extend(varint_field(2, 1));
        p.extend(varint_field(3, u64::from(rapid)));
        p.extend(varint_field(4, u64::from(to_raw(press))));
        p.extend(varint_field(5, 0));
        p.extend(varint_field(6, 2));
        p.extend(varint_field(7, 1));
        bytes_field(1, &p)
    }

    #[test]
    fn distances_match_the_captures() {
        // Captured from Wootility: 0.30 mm is 0x44cd, 0.20 mm is 17203.
        assert_eq!(to_raw(300), 0x44cd);
        assert_eq!(to_raw(200), 17203);
        assert_eq!(to_raw(1000), 0x5000);
        assert_eq!(to_raw(4000), 0x7fff);
        assert_eq!(from_raw(0x44cd), 300);
        assert_eq!(from_raw(0x5000), 1000);
    }

    #[test]
    fn writes_overrides_as_wootility_does() {
        // Wootility's own report for two keys (matrix 0x20 and 0xad) at 0.30 mm.
        let message = with_overrides(&[], &[(0x20, 300), (0xad, 300)]).unwrap();
        assert_eq!(
            out(SET_ACTUATION, 1, &message)[..21],
            [
                1, 0xd1, 0xda, 0x15, 0x01, 0x0e, 0x00, 0x22, 0x0c, 0x08, 0xa0, 0x80, 0xb4, 0xa6,
                0x04, 0x08, 0xad, 0x81, 0xb4, 0xa6, 0x04
            ]
        );
        assert_eq!(
            overrides_of(&message).unwrap(),
            vec![(0x20, 300), (0xad, 300)]
        );
        assert!(with_overrides(&message, &[]).unwrap().is_empty());
    }

    #[test]
    fn reads_groups_as_wootility_writes_them() {
        // Wootility's report for keys 0x20 and 0xad at 0.20 mm, continuous.
        let message = [
            0x0a, 0x0d, 0x08, 0x20, 0x08, 0xad, 0x01, 0x12, 0x06, 0x08, 0xb3, 0x86, 0x01, 0x18,
            0x01,
        ];
        let groups = groups_of(&message).unwrap();
        assert_eq!(
            groups,
            vec![Group {
                keys: vec![0x20, 0xad],
                rapid: Rapid::Own {
                    press: 200,
                    release: 200,
                    continuous: Some(true)
                }
            }]
        );
        assert_eq!(groups_message(&groups), message);
    }

    #[test]
    fn keeps_unknown_fields_of_the_profile() {
        let p = profile(2000, false, 100);
        let base = base_of(&p).unwrap();
        assert_eq!(
            base,
            Base {
                actuation: 2000,
                rapid: false,
                press: 100,
                release: 100
            }
        );
        let edited = with_base(
            &p,
            &Base {
                actuation: 1500,
                rapid: true,
                press: 150,
                release: 300,
            },
        )
        .unwrap();
        let inner = fields(&fields(&edited).unwrap()[0].body).unwrap();
        assert_eq!(varint_of(&inner, 2), Some(1));
        assert_eq!(varint_of(&inner, 6), Some(2));
        assert_eq!(varint_of(&inner, 7), Some(1));
        assert_eq!(
            base_of(&edited).unwrap(),
            Base {
                actuation: 1500,
                rapid: true,
                press: 150,
                release: 300
            }
        );
    }

    #[test]
    fn reads_every_key() {
        let overrides = with_overrides(&[], &[(0x20, 300)]).unwrap();
        let groups = groups_message(&[Group {
            keys: vec![0x21],
            rapid: Rapid::Own {
                press: 200,
                release: 200,
                continuous: None,
            },
        }]);
        let globals = [0x0a, 0x04, 0x08, 0x05, 0x10, 0x0a, 0x10, 0x00, 0x18, 0x01];
        let kb = Wooting::new(MockTransport::new(vec![
            (
                ask(GET_ACTIVE_PROFILE, 0),
                vec![reply(GET_ACTIVE_PROFILE, &[1])],
            ),
            (
                ask(GET_KEYBOARD_PROFILE, 1),
                vec![reply(GET_KEYBOARD_PROFILE, &profile(2000, false, 100))],
            ),
            (
                ask(GET_ACTUATION, 1),
                vec![reply(GET_ACTUATION, &overrides)],
            ),
            (
                ask(GET_RAPID_TRIGGER, 1),
                vec![reply(GET_RAPID_TRIGGER, &groups)],
            ),
            (
                ask(GET_GLOBAL_SETTINGS, 0),
                vec![reply(GET_GLOBAL_SETTINGS, &globals)],
            ),
        ]));
        let caps = read_all(&kb, &layout(), true).unwrap();
        let CapabilityState::Actuation { keys, .. } = &caps[0] else {
            panic!()
        };
        assert_eq!(
            keys.iter().map(|k| k.depth).collect::<Vec<_>>(),
            [300, 2000, 2000]
        );
        let CapabilityState::RapidTrigger { keys, .. } = &caps[1] else {
            panic!()
        };
        assert_eq!(
            keys.iter()
                .map(|k| (k.enabled, k.press))
                .collect::<Vec<_>>(),
            [(false, 100), (true, 200), (false, 100)]
        );
        assert_eq!(caps[2], CapabilityState::Debounce { enabled: true });
    }

    #[test]
    fn a_space_bar_moves_with_its_other_sensors() {
        let k = KeyPos { row: 5, col: 6 };
        let p = profile(2000, false, 100);
        let message = with_overrides(&[], &[(0xa4, 500), (0xa6, 500), (0xa8, 500)]).unwrap();
        let kb = Wooting::new(MockTransport::new(vec![
            (
                ask(GET_ACTIVE_PROFILE, 0),
                vec![reply(GET_ACTIVE_PROFILE, &[0])],
            ),
            (
                ask(GET_KEYBOARD_PROFILE, 0),
                vec![reply(GET_KEYBOARD_PROFILE, &p)],
            ),
            (ask(GET_ACTUATION, 0), vec![reply(GET_ACTUATION, &[])]),
            (out(SET_ACTUATION, 0, &message), vec![]),
            (out(SET_ACTUATION, 1, &message), vec![]),
            (
                ask(GET_KEYBOARD_PROFILE, 0),
                vec![reply(GET_KEYBOARD_PROFILE, &p)],
            ),
            (ask(GET_ACTUATION, 0), vec![reply(GET_ACTUATION, &message)]),
        ]));
        apply(
            &kb,
            &layout(),
            &CapabilityValue::Actuation {
                keys: vec![k],
                depth: 500,
            },
        )
        .unwrap();
        assert!(kb.t.finished());
    }

    #[test]
    fn every_key_sets_the_profile_itself() {
        let all: Vec<KeyPos> = layout().keys.iter().map(|(k, _)| *k).collect();
        let before = profile(2000, false, 100);
        let after = profile(2000, true, 300);
        let kb = Wooting::new(MockTransport::new(vec![
            (
                ask(GET_ACTIVE_PROFILE, 0),
                vec![reply(GET_ACTIVE_PROFILE, &[2])],
            ),
            (
                ask(GET_KEYBOARD_PROFILE, 2),
                vec![reply(GET_KEYBOARD_PROFILE, &before)],
            ),
            (
                ask(GET_RAPID_TRIGGER, 2),
                vec![reply(GET_RAPID_TRIGGER, &[])],
            ),
            (out(SET_RAPID_TRIGGER, 0, &[]), vec![]),
            (out(SET_RAPID_TRIGGER, 5, &[]), vec![]),
            (out(SET_KEYBOARD_PROFILE, 0, &after), vec![]),
            (out(SET_KEYBOARD_PROFILE, 5, &after), vec![]),
            (
                ask(GET_KEYBOARD_PROFILE, 2),
                vec![reply(GET_KEYBOARD_PROFILE, &after)],
            ),
            (
                ask(GET_RAPID_TRIGGER, 2),
                vec![reply(GET_RAPID_TRIGGER, &[])],
            ),
        ]));
        apply(
            &kb,
            &layout(),
            &CapabilityValue::RapidTrigger {
                keys: all,
                enabled: true,
                press: 300,
                release: 300,
            },
        )
        .unwrap();
        assert!(kb.t.finished());
    }

    #[test]
    fn debounce_tries_the_other_flag_when_not_kept() {
        let off = [0x0a, 0x04, 0x08, 0x05, 0x10, 0x0a, 0x10, 0x00];
        // Wootility's own message for "debounce on".
        let on = [0x0a, 0x04, 0x08, 0x05, 0x10, 0x0a, 0x10, 0x00, 0x18, 0x01];
        let kb = Wooting::new(MockTransport::new(vec![
            (
                ask(GET_GLOBAL_SETTINGS, 0),
                vec![reply(GET_GLOBAL_SETTINGS, &off)],
            ),
            (out(SET_GLOBAL_SETTINGS, 0, &on), vec![]),
            (
                ask(GET_GLOBAL_SETTINGS, 0),
                vec![reply(GET_GLOBAL_SETTINGS, &off)],
            ),
            (out(SET_GLOBAL_SETTINGS, 1, &on), vec![]),
            (
                ask(GET_GLOBAL_SETTINGS, 0),
                vec![reply(GET_GLOBAL_SETTINGS, &on)],
            ),
        ]));
        apply(&kb, &layout(), &CapabilityValue::Debounce(true)).unwrap();
        assert!(kb.t.finished());
    }

    #[test]
    fn refused_commands_say_so() {
        let mut r = reply(GET_ACTIVE_PROFILE, &[]);
        r[4] = 0x66;
        let kb = Wooting::new(MockTransport::new(vec![(
            ask(GET_ACTIVE_PROFILE, 0),
            vec![r],
        )]));
        assert!(matches!(kb.active_slot(), Err(WootingError::Refused(0x66))));
    }

    #[test]
    fn groups_fit_the_keyboard() {
        let groups = regroup(vec![
            Group {
                keys: (0..15).collect(),
                rapid: Rapid::Switch(false),
            },
            Group {
                keys: vec![40],
                rapid: Rapid::Switch(false),
            },
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].keys.len(), 10);
        assert_eq!(groups[1].keys, vec![10, 11, 12, 13, 14, 40]);
    }
}
