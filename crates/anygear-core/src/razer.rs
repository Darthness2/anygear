//! Razer mice: DPI, polling rate, battery and lighting.
//!
//! Razer's own software talks to a mouse with 90-byte feature reports (SET_REPORT, then
//! GET_REPORT for the answer), laid out as OpenRazer documents them (GPL-2.0-or-later; protocol
//! facts only, no code copied):
//!
//! | Byte | What it holds |
//! | --- | --- |
//! | 0 | status: 0 for a request; in the answer 2 done, 1 busy (ask again), 3 failed, 4 timed out, 5 not supported |
//! | 1 | transaction ID, which differs between models (0x1F, 0x3F, 0xFF or 0x9F) |
//! | 2-3 | packets still to come (always 0 here) |
//! | 4 | protocol type (0) |
//! | 5 | how many argument bytes count |
//! | 6, 7 | command class and ID; reads have the ID's high bit set |
//! | 8-87 | arguments |
//! | 88 | XOR of bytes 2 to 87 |
//!
//! AnyGear uses only these commands:
//!
//! | Class, ID | What it does |
//! | --- | --- |
//! | 00 81 | firmware version, read only to find the collection that answers |
//! | 04 85 / 04 05 | DPI: a store byte (1 kept in the mouse's memory, 0 until unplugged), then X and Y big-endian |
//! | 00 85 / 00 05 | polling rate: 1 = 1000 Hz, 2 = 500, 8 = 125 |
//! | 00 C0 / 00 40 | polling rate on newer mice, in the second byte: 1 = 8000 Hz, 2 = 4000, 4 = 2000, 8 = 1000, 0x10 = 500, 0x20 = 250, 0x40 = 125; set once with 0 and once with 1 first, as Razer's software does |
//! | 07 80 | battery level, 0 to 255 in the second argument byte |
//! | 07 84 | charging, 1 in the second argument byte |
//! | 04 86 / 04 06 | DPI steps: store, the step in use (from 1), how many (up to 5), then 7 bytes per step: its number from 0, X and Y big-endian, two zero bytes |
//! | 0F 02 | a zone's lighting effect: store (1), zone, effect (0 off, 1 static, 2 breathing, 3 spectrum), then for static and breathing 1 (breathing: also in the fourth byte) and the colour at the sixth to eighth bytes |
//! | 0F 84 / 0F 04 | a zone's brightness: store, zone, 0 to 255 |
//!
//! Zones: 0x01 scroll wheel, 0x04 logo, 0x05 backlight, 0x10 right side, 0x11 left side.
//!
//! Which commands each model answers, and its transaction ID, come from OpenRazer's data
//! (`definitions/razer/mice.tsv`). DPI and polling rate are read back. A mouse can't say which
//! lighting effect it shows, so AnyGear remembers what it set. Nothing here touches macros, the
//! mouse's mode or its firmware.

use std::cell::Cell;
use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, LightEffect, LightZone};
use crate::clock::{self, Instant};
use crate::transport::Transport;

/// Razer's USB vendor ID.
pub const VENDOR_ID: u16 = 0x1532;

/// A report without its report ID (0).
pub const REPORT_LEN: usize = 90;
const ARGS: usize = 8;
const ARGS_LEN: usize = 80;
const CHECKSUM: usize = 88;

#[cfg(test)]
const BUSY: u8 = 0x01;
const DONE: u8 = 0x02;
const FAILED: u8 = 0x03;
const TIMED_OUT: u8 = 0x04;
const NOT_SUPPORTED: u8 = 0x05;

/// The transaction IDs Razer mice use. A mouse's own comes from its definition; the others are
/// tried only if it doesn't answer.
pub const TRANSACTION_IDS: [u8; 4] = [0x1f, 0x3f, 0xff, 0x9f];

const KEEP: u8 = 0x01;
const UNTIL_UNPLUGGED: u8 = 0x00;

/// Wireless receivers can take 400 ms to answer.
const ANSWER_WAIT: Duration = Duration::from_millis(600);
/// For a transaction ID the definition didn't name.
const OTHER_ID_WAIT: Duration = Duration::from_millis(150);

/// The lowest DPI AnyGear offers, and the step between values.
pub const DPI_MIN: u16 = 100;
const DPI_STEP: u16 = 50;

/// Which polling rate command a mouse answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollCommand {
    /// 00 85 / 00 05: 125, 500 or 1000 Hz.
    Classic,
    /// 00 C0 / 00 40: up to 8000 Hz.
    Newer,
}

/// What a model can do, from its line in `definitions/razer/mice.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub transaction_id: u8,
    pub dpi_max: Option<u16>,
    pub polling: Option<(PollCommand, Vec<u16>)>,
    pub battery: bool,
    pub lighting: Option<Lighting>,
    /// The transaction ID the DPI steps command takes, where the mouse has steps.
    pub stages: Option<u8>,
}

/// Razer mice keep up to five DPI steps.
pub const MAX_STAGES: usize = 5;

/// Lighting effects, by the number Razer gives them.
pub const EFFECT_OFF: u8 = 0;
pub const EFFECT_STATIC: u8 = 1;
pub const EFFECT_BREATHING: u8 = 2;
pub const EFFECT_SPECTRUM: u8 = 3;

/// Brightness as AnyGear shows it: 0 to 100.
pub const BRIGHTNESS_MAX: u8 = 100;

/// Razer's green, shown until a colour is set.
const DEFAULT_COLOR: [u8; 3] = [0x44, 0xd6, 0x2c];

/// A mouse's lighting: its zones, the transaction ID its lighting commands take, and which
/// effects besides a static colour it has. Without an off effect, off is brightness 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lighting {
    pub transaction_id: u8,
    pub zones: Vec<String>,
    pub off: bool,
    pub breathing: bool,
    pub spectrum: bool,
}

/// A zone's number in Razer's commands.
pub fn led_id(zone: &str) -> Option<u8> {
    Some(match zone {
        "scroll" => 0x01,
        "logo" => 0x04,
        "backlight" => 0x05,
        "right" => 0x10,
        "left" => 0x11,
        _ => return None,
    })
}

impl Lighting {
    pub fn effects(&self) -> Vec<LightEffect> {
        let effect = |id: u8, name: &str, color: bool| LightEffect {
            id,
            name: name.into(),
            color,
            speed: false,
            colorful: false,
            per_key: false,
        };
        let mut out = vec![
            effect(EFFECT_OFF, "Off", false),
            effect(EFFECT_STATIC, "Static", true),
        ];
        if self.breathing {
            out.push(effect(EFFECT_BREATHING, "Breathing", true));
        }
        if self.spectrum {
            out.push(effect(EFFECT_SPECTRUM, "Spectrum", false));
        }
        out
    }

    pub fn effect_ok(&self, effect: u8) -> bool {
        self.effects().iter().any(|e| e.id == effect)
    }

    /// The effect shown before AnyGear has set one: Razer's own default where the mouse has it.
    fn default_effect(&self) -> u8 {
        if self.spectrum {
            EFFECT_SPECTRUM
        } else {
            EFFECT_STATIC
        }
    }

    /// One zone as AnyGear last set it (`remembered`, see [`remember`]), with the brightness the
    /// mouse reports.
    pub fn zone_state(
        &self,
        zone: &str,
        brightness: Option<u8>,
        remembered: &std::collections::BTreeMap<String, u16>,
    ) -> LightZone {
        let get = |what: &str| remembered.get(&format!("light_{zone}_{what}")).copied();
        let effect = get("effect")
            .map(|e| e as u8)
            .filter(|e| self.effect_ok(*e))
            .unwrap_or_else(|| self.default_effect());
        let color = match (get("rg"), get("b")) {
            (Some(rg), Some(b)) => [(rg >> 8) as u8, rg as u8, b as u8],
            _ => DEFAULT_COLOR,
        };
        // Off without an off command is brightness 0: show the brightness it had before.
        let brightness = match brightness {
            Some(b) if effect != EFFECT_OFF || self.off => b,
            _ => get("brightness").map_or(BRIGHTNESS_MAX, |b| (b as u8).min(BRIGHTNESS_MAX)),
        };
        LightZone {
            id: zone.into(),
            effect,
            effects: self.effects(),
            brightness,
            brightness_max: BRIGHTNESS_MAX,
            speed: 0,
            speed_max: 0,
            color,
            colorful: false,
        }
    }
}

/// What to remember after setting a zone: the mouse can't be asked which effect it shows.
pub fn remember(zone: &str, effect: u8, brightness: u8, color: [u8; 3]) -> Vec<(String, u16)> {
    vec![
        (format!("light_{zone}_effect"), u16::from(effect)),
        (format!("light_{zone}_brightness"), u16::from(brightness)),
        (
            format!("light_{zone}_rg"),
            u16::from(color[0]) << 8 | u16::from(color[1]),
        ),
        (format!("light_{zone}_b"), u16::from(color[2])),
    ]
}

/// 0-100 to Razer's 0-255, and back.
fn to_razer(brightness: u8) -> u8 {
    ((u16::from(brightness.min(BRIGHTNESS_MAX)) * 255 + 50) / 100) as u8
}
fn from_razer(level: u8) -> u8 {
    ((u16::from(level) * 100 + 127) / 255) as u8
}

/// One line of `definitions/razer/keyboards.tsv`: product ID, name and lighting. Keyboards are
/// only lit: the lighting's transaction ID is theirs.
pub fn parse_keyboard_line(line: &str) -> Option<(u16, String, Spec)> {
    if line.starts_with('#') || line.trim().is_empty() {
        return None;
    }
    let mut fields = line.split('\t');
    let pid = u16::from_str_radix(fields.next()?.trim(), 16).ok()?;
    let name = fields.next()?.trim().to_string();
    let lighting = parse_lighting(fields.next()?.trim())?;
    if name.is_empty() {
        return None;
    }
    Some((
        pid,
        name,
        Spec {
            transaction_id: lighting.transaction_id,
            dpi_max: None,
            polling: None,
            battery: false,
            lighting: Some(lighting),
            stages: None,
        },
    ))
}

/// The `0x1f:logo,scroll:off,breath,spectrum` column.
fn parse_lighting(field: &str) -> Option<Lighting> {
    let mut parts = field.split(':');
    let transaction_id = u8::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok()?;
    let zones: Vec<String> = parts
        .next()?
        .split(',')
        .map(|z| z.trim().to_string())
        .collect();
    if !TRANSACTION_IDS.contains(&transaction_id)
        || zones.is_empty()
        || !zones.iter().all(|z| led_id(z).is_some())
    {
        return None;
    }
    let effects: Vec<&str> = parts
        .next()
        .map(|e| e.split(',').collect())
        .unwrap_or_default();
    Some(Lighting {
        transaction_id,
        zones,
        off: effects.contains(&"off"),
        breathing: effects.contains(&"breath"),
        spectrum: effects.contains(&"spectrum"),
    })
}

impl Spec {
    /// Whether the mouse may be set to `hz`.
    pub fn rate_ok(&self, hz: u16) -> bool {
        self.polling.as_ref().is_some_and(|(_, r)| r.contains(&hz))
    }
}

/// One line of `definitions/razer/mice.tsv`: product ID, name, highest DPI, polling command and
/// rates (`1:125,500,1000`), transaction ID, `battery` and lighting
/// (`0x1f:logo,scroll:off,breath,spectrum`). `None` for a line that doesn't
/// describe a mouse AnyGear could change.
pub fn parse_line(line: &str) -> Option<(u16, String, Spec)> {
    if line.starts_with('#') || line.trim().is_empty() {
        return None;
    }
    let mut fields = line.split('\t');
    let pid = u16::from_str_radix(fields.next()?.trim(), 16).ok()?;
    let name = fields.next()?.trim().to_string();
    let dpi_max = match fields.next()?.trim() {
        "" => None,
        n => Some(n.parse::<u16>().ok().filter(|n| *n > DPI_MIN)?),
    };
    let polling = match fields.next()?.trim() {
        "" => None,
        p => {
            let (command, rates) = p.split_once(':')?;
            let command = match command {
                "1" => PollCommand::Classic,
                "2" => PollCommand::Newer,
                _ => return None,
            };
            let rates = rates
                .split(',')
                .map(|r| r.trim().parse::<u16>().ok())
                .collect::<Option<Vec<u16>>>()?;
            let known = |hz: &u16| match command {
                PollCommand::Classic => classic_code(*hz).is_some(),
                PollCommand::Newer => newer_code(*hz).is_some(),
            };
            if rates.is_empty() || !rates.iter().all(known) {
                return None;
            }
            Some((command, rates))
        }
    };
    let tid = fields.next()?.trim();
    let transaction_id = u8::from_str_radix(tid.strip_prefix("0x")?, 16).ok()?;
    if !TRANSACTION_IDS.contains(&transaction_id) {
        return None;
    }
    let battery = fields.next().is_some_and(|b| b.trim() == "battery");
    let lighting = fields
        .next()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .and_then(parse_lighting);
    let stages = fields
        .next()
        .and_then(|f| f.trim().strip_prefix("stages:0x"))
        .and_then(|t| u8::from_str_radix(t, 16).ok())
        .filter(|t| TRANSACTION_IDS.contains(t));
    if name.is_empty() || (dpi_max.is_none() && polling.is_none()) {
        return None;
    }
    Some((
        pid,
        name,
        Spec {
            transaction_id,
            dpi_max,
            polling,
            battery,
            lighting,
            stages: stages.filter(|_| dpi_max.is_some()),
        },
    ))
}

#[derive(Debug)]
pub enum RazerError {
    Io(io::Error),
    NoReply,
    /// The mouse answered that it couldn't do it.
    Failed,
    /// The mouse doesn't know the command.
    Unsupported,
    /// The mouse answered, but reading back showed something else.
    NotKept,
}

impl fmt::Display for RazerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RazerError::Io(e) => write!(f, "couldn't talk to the mouse: {e}"),
            RazerError::NoReply => write!(f, "the mouse didn't answer"),
            RazerError::Failed => write!(f, "the mouse couldn't make that change"),
            RazerError::Unsupported => write!(f, "this mouse doesn't support that"),
            RazerError::NotKept => write!(f, "the mouse didn't keep the change"),
        }
    }
}

impl From<io::Error> for RazerError {
    fn from(e: io::Error) -> Self {
        RazerError::Io(e)
    }
}

/// XOR of bytes 2 to 87.
pub fn checksum(report: &[u8]) -> u8 {
    report[2..CHECKSUM].iter().fold(0, |a, b| a ^ b)
}

/// A request, without its report ID.
pub fn request(tid: u8, class: u8, id: u8, size: u8, args: &[u8]) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[1] = tid;
    r[5] = size;
    r[6] = class;
    r[7] = id;
    r[ARGS..ARGS + args.len()].copy_from_slice(args);
    r[CHECKSUM] = checksum(&r);
    r
}

fn classic_hz(code: u8) -> Option<u16> {
    Some(match code {
        0x01 => 1000,
        0x02 => 500,
        0x08 => 125,
        _ => return None,
    })
}

fn classic_code(hz: u16) -> Option<u8> {
    (1..=8u8).find(|c| classic_hz(*c) == Some(hz))
}

fn newer_hz(code: u8) -> Option<u16> {
    Some(match code {
        0x01 => 8000,
        0x02 => 4000,
        0x04 => 2000,
        0x08 => 1000,
        0x10 => 500,
        0x20 => 250,
        0x40 => 125,
        _ => return None,
    })
}

fn newer_code(hz: u16) -> Option<u8> {
    (0..7).map(|b| 1u8 << b).find(|c| newer_hz(*c) == Some(hz))
}

pub struct Razer<T: Transport> {
    t: T,
    tid: Cell<u8>,
}

impl<T: Transport> Razer<T> {
    pub fn new(t: T, transaction_id: u8) -> Self {
        Self {
            t,
            tid: Cell::new(transaction_id),
        }
    }

    /// The transaction ID the mouse last answered to.
    pub fn transaction_id(&self) -> u8 {
        self.tid.get()
    }

    /// Sends one request and waits up to `wait` for its answer.
    fn once(
        &self,
        tid: u8,
        class: u8,
        id: u8,
        size: u8,
        args: &[u8],
        wait: Duration,
    ) -> Result<[u8; ARGS_LEN], RazerError> {
        let mut report = Vec::with_capacity(REPORT_LEN + 1);
        report.push(0);
        report.extend_from_slice(&request(tid, class, id, size, args));
        self.t.send_feature(&report)?;
        let start = Instant::now();
        let mut pause = Duration::from_millis(1);
        loop {
            clock::sleep(pause);
            let reply = self.t.get_feature(0, REPORT_LEN)?;
            if reply.len() >= REPORT_LEN && reply[6] == class && reply[7] == id {
                match reply[0] {
                    DONE => {
                        let mut out = [0u8; ARGS_LEN];
                        out.copy_from_slice(&reply[ARGS..ARGS + ARGS_LEN]);
                        return Ok(out);
                    }
                    FAILED => return Err(RazerError::Failed),
                    NOT_SUPPORTED => return Err(RazerError::Unsupported),
                    TIMED_OUT => return Err(RazerError::NoReply),
                    // Busy (1), or not seen yet: ask again.
                    _ => {}
                }
            }
            if start.elapsed() >= wait {
                return Err(RazerError::NoReply);
            }
            pause = (pause * 2).min(Duration::from_millis(20));
        }
    }

    /// One command, with the mouse's transaction ID; if it doesn't answer, with the others.
    fn exchange(
        &self,
        class: u8,
        id: u8,
        size: u8,
        args: &[u8],
    ) -> Result<[u8; ARGS_LEN], RazerError> {
        let own = self.tid.get();
        match self.once(own, class, id, size, args, ANSWER_WAIT) {
            Err(RazerError::NoReply) => {}
            other => return other,
        }
        for tid in TRANSACTION_IDS.into_iter().filter(|t| *t != own) {
            if let Ok(answer) = self.once(tid, class, id, size, args, OTHER_ID_WAIT) {
                self.tid.set(tid);
                return Ok(answer);
            }
        }
        Err(RazerError::NoReply)
    }

    /// The firmware version (major, minor). Read only to see that the mouse answers.
    pub fn firmware(&self) -> Result<(u8, u8), RazerError> {
        let a = self.exchange(0x00, 0x81, 0x02, &[])?;
        Ok((a[0], a[1]))
    }

    /// The DPI in use (X; AnyGear always sets X and Y alike).
    pub fn dpi(&self) -> Result<u16, RazerError> {
        let a = self.exchange(0x04, 0x85, 0x07, &[UNTIL_UNPLUGGED])?;
        Ok(u16::from_be_bytes([a[1], a[2]]))
    }

    /// Sets the DPI, kept in the mouse's memory where it allows that, and reads it back.
    pub fn set_dpi(&self, dpi: u16) -> Result<(), RazerError> {
        let [hi, lo] = dpi.to_be_bytes();
        let args = |store: u8| [store, hi, lo, hi, lo, 0, 0];
        match self.exchange(0x04, 0x05, 0x07, &args(KEEP)) {
            Ok(_) => {}
            // Some mice only take it until they're unplugged.
            Err(RazerError::Failed | RazerError::Unsupported) => {
                self.exchange(0x04, 0x05, 0x07, &args(UNTIL_UNPLUGGED))?;
            }
            Err(e) => return Err(e),
        }
        if self.dpi()? != dpi {
            return Err(RazerError::NotKept);
        }
        Ok(())
    }

    pub fn polling_rate(&self, command: PollCommand) -> Result<u16, RazerError> {
        match command {
            PollCommand::Classic => {
                let a = self.exchange(0x00, 0x85, 0x01, &[])?;
                classic_hz(a[0]).ok_or(RazerError::Unsupported)
            }
            PollCommand::Newer => {
                let a = self.exchange(0x00, 0xc0, 0x01, &[])?;
                newer_hz(a[1]).ok_or(RazerError::Unsupported)
            }
        }
    }

    /// Sets the polling rate and reads it back.
    pub fn set_polling_rate(&self, command: PollCommand, hz: u16) -> Result<(), RazerError> {
        match command {
            PollCommand::Classic => {
                let code = classic_code(hz).ok_or(RazerError::Unsupported)?;
                self.exchange(0x00, 0x05, 0x01, &[code])?;
            }
            PollCommand::Newer => {
                let code = newer_code(hz).ok_or(RazerError::Unsupported)?;
                self.exchange(0x00, 0x40, 0x02, &[0x00, code])?;
                self.exchange(0x00, 0x40, 0x02, &[0x01, code])?;
            }
        }
        if self.polling_rate(command)? != hz {
            return Err(RazerError::NotKept);
        }
        Ok(())
    }

    /// Battery charge in percent.
    pub fn battery(&self) -> Result<u8, RazerError> {
        let a = self.exchange(0x07, 0x80, 0x02, &[])?;
        Ok(((u32::from(a[1]) * 100 + 127) / 255) as u8)
    }

    pub fn charging(&self) -> Result<bool, RazerError> {
        let a = self.exchange(0x07, 0x84, 0x02, &[])?;
        Ok(a[1] == 1)
    }

    /// A command with the transaction ID OpenRazer gives it on this model, then as any other.
    fn exchange_as(
        &self,
        tid: u8,
        class: u8,
        id: u8,
        size: u8,
        args: &[u8],
    ) -> Result<[u8; ARGS_LEN], RazerError> {
        match self.once(tid, class, id, size, args, ANSWER_WAIT) {
            Err(RazerError::NoReply) if tid != self.tid.get() => {
                self.exchange(class, id, size, args)
            }
            other => other,
        }
    }

    /// The DPI steps (X of each) and which one is in use, counted from 0.
    pub fn stages(&self, tid: u8) -> Result<(Vec<u16>, u8), RazerError> {
        let a = self.exchange_as(tid, 0x04, 0x86, 0x26, &[KEEP])?;
        let count = usize::from(a[2]).min(MAX_STAGES);
        let stages: Vec<u16> = (0..count)
            .map(|i| u16::from_be_bytes([a[4 + i * 7], a[5 + i * 7]]))
            .collect();
        if stages.is_empty() {
            return Err(RazerError::Unsupported);
        }
        let active = a[1].saturating_sub(1).min(count as u8 - 1);
        Ok((stages, active))
    }

    /// Sets the DPI steps and the one in use (from 0), and reads them back.
    pub fn set_stages(&self, tid: u8, stages: &[u16], active: u8) -> Result<(), RazerError> {
        if stages.is_empty() || stages.len() > MAX_STAGES || usize::from(active) >= stages.len() {
            return Err(RazerError::Unsupported);
        }
        let mut args = vec![KEEP, active + 1, stages.len() as u8];
        for (i, dpi) in stages.iter().enumerate() {
            let [hi, lo] = dpi.to_be_bytes();
            args.extend_from_slice(&[i as u8, hi, lo, hi, lo, 0, 0]);
        }
        self.exchange_as(tid, 0x04, 0x06, 0x26, &args)?;
        if self.stages(tid)? != (stages.to_vec(), active) {
            return Err(RazerError::NotKept);
        }
        Ok(())
    }

    /// A lighting command: with the transaction ID OpenRazer gives lighting on this model,
    /// which can differ from the mouse's own, then as any other command.
    fn light_exchange(
        &self,
        tid: u8,
        id: u8,
        size: u8,
        args: &[u8],
    ) -> Result<[u8; ARGS_LEN], RazerError> {
        self.exchange_as(tid, 0x0f, id, size, args)
    }

    /// A zone's brightness, 0 to 100.
    pub fn brightness(&self, light: &Lighting, zone: &str) -> Result<u8, RazerError> {
        let led = led_id(zone).ok_or(RazerError::Unsupported)?;
        let a = self.light_exchange(light.transaction_id, 0x84, 0x03, &[KEEP, led])?;
        Ok(from_razer(a[2]))
    }

    /// Sets a zone's effect, colour and brightness (0 to 100).
    pub fn set_light(
        &self,
        light: &Lighting,
        zone: &str,
        effect: u8,
        brightness: u8,
        color: [u8; 3],
    ) -> Result<(), RazerError> {
        let led = led_id(zone)
            .filter(|_| light.zones.iter().any(|z| z == zone) && light.effect_ok(effect))
            .ok_or(RazerError::Unsupported)?;
        let tid = light.transaction_id;
        let [r, g, b] = color;
        if effect == EFFECT_OFF && !light.off {
            self.light_exchange(tid, 0x04, 0x03, &[KEEP, led, 0])?;
            return Ok(());
        }
        match effect {
            EFFECT_OFF | EFFECT_SPECTRUM => {
                self.light_exchange(tid, 0x02, 0x06, &[KEEP, led, effect, 0, 0, 0])?
            }
            EFFECT_STATIC => {
                self.light_exchange(tid, 0x02, 0x09, &[KEEP, led, effect, 0, 0, 1, r, g, b])?
            }
            EFFECT_BREATHING => {
                self.light_exchange(tid, 0x02, 0x09, &[KEEP, led, effect, 1, 0, 1, r, g, b])?
            }
            _ => return Err(RazerError::Unsupported),
        };
        if effect != EFFECT_OFF {
            self.light_exchange(tid, 0x04, 0x03, &[KEEP, led, to_razer(brightness)])?;
        }
        Ok(())
    }
}

/// The DPI values offered: every 50 from 100 to the highest, plus the one in use.
pub fn dpi_choices(max: u16, current: u16) -> Vec<u16> {
    let mut out: Vec<u16> = (DPI_MIN..=max).step_by(usize::from(DPI_STEP)).collect();
    if out.last() != Some(&max) {
        out.push(max);
    }
    if (DPI_MIN..=max).contains(&current) && !out.contains(&current) {
        out.push(current);
        out.sort_unstable();
    }
    out
}

/// Everything the model has that the mouse answers about. A setting the mouse doesn't answer
/// is left out; if it answers about nothing, the error says why.
pub fn read_all<T: Transport>(
    mouse: &Razer<T>,
    spec: &Spec,
    remembered: &std::collections::BTreeMap<String, u16>,
) -> Result<Vec<CapabilityState>, RazerError> {
    let mut caps = Vec::new();
    let mut last = None;
    if spec.battery {
        match mouse.battery() {
            Ok(percent) => caps.push(CapabilityState::Battery {
                percent: Some(percent),
                charging: mouse.charging().unwrap_or(false),
            }),
            Err(e) => last = Some(e),
        }
    }
    if let Some(max) = spec.dpi_max {
        match mouse.dpi() {
            Ok(value) => caps.push(CapabilityState::Dpi {
                value,
                choices: dpi_choices(max, value),
                changeable: true,
            }),
            Err(e) => last = Some(e),
        }
    }
    if let Some((command, rates)) = &spec.polling {
        match mouse.polling_rate(*command) {
            Ok(hz) => caps.push(CapabilityState::PollingRate {
                hz: Some(hz),
                choices: rates.clone(),
                changeable: true,
            }),
            Err(e) => last = Some(e),
        }
    }
    if let (Some(tid), Some(max)) = (spec.stages, spec.dpi_max) {
        if let Ok((stages, active)) = mouse.stages(tid) {
            caps.push(CapabilityState::DpiStages {
                stages,
                default: active,
                // Razer mice have no shift step.
                shift: active,
                min: DPI_MIN,
                max,
                step: DPI_STEP,
                choices: Vec::new(),
                fixed: false,
            });
        }
    }
    if let Some(light) = &spec.lighting {
        // A zone whose brightness can't be read is still shown, as AnyGear last set it.
        let mut answered = false;
        let zones: Vec<LightZone> = light
            .zones
            .iter()
            .map(|z| {
                let level = match mouse.brightness(light, z) {
                    Ok(b) => {
                        answered = true;
                        Some(b)
                    }
                    Err(e) => {
                        last = Some(e);
                        None
                    }
                };
                light.zone_state(z, level, remembered)
            })
            .collect();
        // Shown when the device answered anything at all (a keyboard has nothing else).
        if answered || !caps.is_empty() {
            caps.push(CapabilityState::Lighting { zones });
        }
    }
    if caps.is_empty() {
        return Err(last.unwrap_or(RazerError::NoReply));
    }
    Ok(caps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    /// What AnyGear sends: report ID 0, then the request.
    fn sent(tid: u8, class: u8, id: u8, size: u8, args: &[u8]) -> Vec<u8> {
        let mut out = vec![0];
        out.extend_from_slice(&request(tid, class, id, size, args));
        out
    }

    /// The mouse's answer to that request, with `status` and these arguments.
    fn answer(status: u8, tid: u8, class: u8, id: u8, size: u8, args: &[u8]) -> Vec<u8> {
        let mut r = request(tid, class, id, size, args).to_vec();
        r[0] = status;
        r[CHECKSUM] = checksum(&r);
        r
    }

    fn spec() -> Spec {
        parse_line("007c\tRazer DeathAdder V2 Pro (Wired)\t20000\t1:125,500,1000\t0x3f\tbattery")
            .unwrap()
            .2
    }

    #[test]
    fn requests_carry_their_checksum() {
        let r = request(0x1f, 0x04, 0x05, 0x07, &[0x01, 0x03, 0x20, 0x03, 0x20]);
        assert_eq!(&r[..9], &[0, 0x1f, 0, 0, 0, 0x07, 0x04, 0x05, 0x01]);
        assert_eq!(
            r[CHECKSUM],
            0x07 ^ 0x04 ^ 0x05 ^ 0x01 ^ 0x03 ^ 0x20 ^ 0x03 ^ 0x20
        );
    }

    #[test]
    fn reads_dpi_polling_rate_and_battery() {
        let mock = MockTransport::new(vec![
            (
                sent(0x3f, 0x07, 0x80, 0x02, &[]),
                vec![answer(DONE, 0x3f, 0x07, 0x80, 0x02, &[0, 128])],
            ),
            (
                sent(0x3f, 0x07, 0x84, 0x02, &[]),
                vec![answer(DONE, 0x3f, 0x07, 0x84, 0x02, &[0, 1])],
            ),
            (
                sent(0x3f, 0x04, 0x85, 0x07, &[0]),
                // Busy first, then the answer: 1600 DPI.
                vec![
                    answer(BUSY, 0x3f, 0x04, 0x85, 0x07, &[0]),
                    answer(DONE, 0x3f, 0x04, 0x85, 0x07, &[0, 0x06, 0x40, 0x06, 0x40]),
                ],
            ),
            (
                sent(0x3f, 0x00, 0x85, 0x01, &[]),
                vec![answer(DONE, 0x3f, 0x00, 0x85, 0x01, &[0x02])],
            ),
        ]);
        let mouse = Razer::new(mock, 0x3f);
        let caps = read_all(&mouse, &spec(), &Default::default()).unwrap();
        assert_eq!(
            caps[0],
            CapabilityState::Battery {
                percent: Some(50),
                charging: true
            }
        );
        let CapabilityState::Dpi { value, choices, .. } = &caps[1] else {
            panic!("no DPI");
        };
        assert_eq!(*value, 1600);
        assert_eq!((choices[0], *choices.last().unwrap()), (100, 20000));
        assert_eq!(
            caps[2],
            CapabilityState::PollingRate {
                hz: Some(500),
                choices: vec![125, 500, 1000],
                changeable: true
            }
        );
        assert!(mouse.t.finished());
    }

    #[test]
    fn sets_dpi_kept_in_memory_and_reads_it_back() {
        let mock = MockTransport::new(vec![
            (
                sent(0x3f, 0x04, 0x05, 0x07, &[KEEP, 0x03, 0x20, 0x03, 0x20]),
                vec![answer(DONE, 0x3f, 0x04, 0x05, 0x07, &[])],
            ),
            (
                sent(0x3f, 0x04, 0x85, 0x07, &[0]),
                vec![answer(
                    DONE,
                    0x3f,
                    0x04,
                    0x85,
                    0x07,
                    &[0, 0x03, 0x20, 0x03, 0x20],
                )],
            ),
        ]);
        let mouse = Razer::new(mock, 0x3f);
        mouse.set_dpi(800).unwrap();
        assert!(mouse.t.finished());
    }

    #[test]
    fn falls_back_to_dpi_until_unplugged_when_the_mouse_refuses_to_keep_it() {
        let mock = MockTransport::new(vec![
            (
                sent(0xff, 0x04, 0x05, 0x07, &[KEEP, 0x03, 0x20, 0x03, 0x20]),
                vec![answer(FAILED, 0xff, 0x04, 0x05, 0x07, &[])],
            ),
            (
                sent(
                    0xff,
                    0x04,
                    0x05,
                    0x07,
                    &[UNTIL_UNPLUGGED, 0x03, 0x20, 0x03, 0x20],
                ),
                vec![answer(DONE, 0xff, 0x04, 0x05, 0x07, &[])],
            ),
            (
                sent(0xff, 0x04, 0x85, 0x07, &[0]),
                vec![answer(
                    DONE,
                    0xff,
                    0x04,
                    0x85,
                    0x07,
                    &[0, 0x03, 0x20, 0x03, 0x20],
                )],
            ),
        ]);
        Razer::new(mock, 0xff).set_dpi(800).unwrap();
    }

    #[test]
    fn a_dpi_the_mouse_didnt_keep_is_reported() {
        let mock = MockTransport::new(vec![
            (
                sent(0x1f, 0x04, 0x05, 0x07, &[KEEP, 0x03, 0x20, 0x03, 0x20]),
                vec![answer(DONE, 0x1f, 0x04, 0x05, 0x07, &[])],
            ),
            (
                sent(0x1f, 0x04, 0x85, 0x07, &[0]),
                vec![answer(
                    DONE,
                    0x1f,
                    0x04,
                    0x85,
                    0x07,
                    &[0, 0x06, 0x40, 0x06, 0x40],
                )],
            ),
        ]);
        assert!(matches!(
            Razer::new(mock, 0x1f).set_dpi(800),
            Err(RazerError::NotKept)
        ));
    }

    #[test]
    fn newer_mice_get_their_polling_rate_twice() {
        let mock = MockTransport::new(vec![
            (
                sent(0x1f, 0x00, 0x40, 0x02, &[0x00, 0x02]),
                vec![answer(DONE, 0x1f, 0x00, 0x40, 0x02, &[])],
            ),
            (
                sent(0x1f, 0x00, 0x40, 0x02, &[0x01, 0x02]),
                vec![answer(DONE, 0x1f, 0x00, 0x40, 0x02, &[])],
            ),
            (
                sent(0x1f, 0x00, 0xc0, 0x01, &[]),
                vec![answer(DONE, 0x1f, 0x00, 0xc0, 0x01, &[0x00, 0x02])],
            ),
        ]);
        let mouse = Razer::new(mock, 0x1f);
        mouse.set_polling_rate(PollCommand::Newer, 4000).unwrap();
        assert!(mouse.t.finished());
    }

    #[test]
    fn a_setting_the_mouse_lacks_is_left_out() {
        let mock = MockTransport::new(vec![
            (
                sent(0x3f, 0x07, 0x80, 0x02, &[]),
                vec![answer(NOT_SUPPORTED, 0x3f, 0x07, 0x80, 0x02, &[])],
            ),
            (
                sent(0x3f, 0x04, 0x85, 0x07, &[0]),
                vec![answer(
                    DONE,
                    0x3f,
                    0x04,
                    0x85,
                    0x07,
                    &[0, 0x03, 0x20, 0x03, 0x20],
                )],
            ),
            (
                sent(0x3f, 0x00, 0x85, 0x01, &[]),
                vec![answer(DONE, 0x3f, 0x00, 0x85, 0x01, &[0x01])],
            ),
        ]);
        let caps = read_all(&Razer::new(mock, 0x3f), &spec(), &Default::default()).unwrap();
        assert_eq!(caps.len(), 2);
        assert!(matches!(caps[0], CapabilityState::Dpi { value: 800, .. }));
    }

    #[test]
    fn reads_the_bundled_list() {
        let lines: Vec<_> = include_str!("../../../definitions/razer/mice.tsv")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .collect();
        assert!(lines.len() > 100);
        for line in lines {
            assert!(parse_line(line).is_some(), "can't read {line:?}");
        }
        // Rates the command can't send, an unknown transaction ID, nothing to change.
        assert!(parse_line("0001\tX\t\t1:2000\t0x1f\t").is_none());
        assert!(parse_line("0001\tX\t16000\t\t0x12\t").is_none());
        assert!(parse_line("0001\tX\t\t\t0x1f\tbattery").is_none());
        // Lighting: zones and effects, or nothing for a zone AnyGear doesn't know.
        let light = |l: &str| {
            parse_line(&format!("0001\tX\t16000\t\t0x1f\t\t{l}"))
                .unwrap()
                .2
                .lighting
        };
        assert_eq!(
            light("0x3f:logo,scroll:off,spectrum"),
            Some(Lighting {
                transaction_id: 0x3f,
                zones: vec!["logo".into(), "scroll".into()],
                off: true,
                breathing: false,
                spectrum: true,
            })
        );
        assert_eq!(light("0x1f:logo").map(|l| l.effects().len()), Some(2));
        assert_eq!(light("0x1f:wheel"), None);
        assert_eq!(light(""), None);
    }

    fn lit_spec(effects: &str) -> Spec {
        parse_line(&format!(
            "0099\tRazer Basilisk V3\t26000\t\t0xff\t\t0x1f:logo,scroll:{effects}"
        ))
        .unwrap()
        .2
    }

    #[test]
    fn sets_a_zone_with_the_lighting_transaction_id() {
        let spec = lit_spec("off,breath,spectrum");
        let light = spec.lighting.clone().unwrap();
        let ok = |id: u8, size: u8, args: &[u8]| {
            (
                sent(0x1f, 0x0f, id, size, args),
                vec![answer(DONE, 0x1f, 0x0f, id, size, args)],
            )
        };
        let mock = MockTransport::new(vec![
            ok(0x02, 0x09, &[1, 0x04, 1, 0, 0, 1, 255, 0, 10]),
            ok(0x04, 0x03, &[1, 0x04, 128]),
            ok(0x02, 0x09, &[1, 0x01, 2, 1, 0, 1, 0, 0, 255]),
            ok(0x04, 0x03, &[1, 0x01, 255]),
            ok(0x02, 0x06, &[1, 0x01, 3, 0, 0, 0]),
            ok(0x04, 0x03, &[1, 0x01, 0]),
            ok(0x02, 0x06, &[1, 0x04, 0, 0, 0, 0]),
        ]);
        let mouse = Razer::new(mock, 0xff);
        mouse
            .set_light(&light, "logo", EFFECT_STATIC, 50, [255, 0, 10])
            .unwrap();
        mouse
            .set_light(&light, "scroll", EFFECT_BREATHING, 100, [0, 0, 255])
            .unwrap();
        mouse
            .set_light(&light, "scroll", EFFECT_SPECTRUM, 0, [0, 0, 0])
            .unwrap();
        mouse
            .set_light(&light, "logo", EFFECT_OFF, 50, [0, 0, 0])
            .unwrap();
        assert!(mouse.t.finished());
        // A zone or effect the mouse doesn't have is refused before anything is sent.
        assert!(mouse
            .set_light(&light, "left", EFFECT_STATIC, 50, [0; 3])
            .is_err());
        let plain = lit_spec("").lighting.unwrap();
        assert!(mouse
            .set_light(&plain, "logo", EFFECT_BREATHING, 50, [0; 3])
            .is_err());
    }

    #[test]
    fn off_without_an_off_effect_is_brightness_zero() {
        let light = lit_spec("spectrum").lighting.unwrap();
        let mock = MockTransport::new(vec![(
            sent(0x1f, 0x0f, 0x04, 0x03, &[1, 0x04, 0]),
            vec![answer(DONE, 0x1f, 0x0f, 0x04, 0x03, &[1, 0x04, 0])],
        )]);
        let mouse = Razer::new(mock, 0xff);
        mouse
            .set_light(&light, "logo", EFFECT_OFF, 70, [0; 3])
            .unwrap();
        assert!(mouse.t.finished());
        // Shown as off, with the brightness it had, which comes back when it's turned on.
        let remembered = remember("logo", EFFECT_OFF, 70, [1, 2, 3])
            .into_iter()
            .collect();
        let zone = light.zone_state("logo", Some(0), &remembered);
        assert_eq!(
            (zone.effect, zone.brightness, zone.color),
            (EFFECT_OFF, 70, [1, 2, 3])
        );
        // Never set: Razer's default.
        let zone = light.zone_state("scroll", Some(40), &Default::default());
        assert_eq!((zone.effect, zone.brightness), (EFFECT_SPECTRUM, 40));
    }

    #[test]
    fn reads_each_zones_brightness() {
        let spec = lit_spec("off");
        let mock = MockTransport::new(vec![
            (
                sent(0xff, 0x04, 0x85, 0x07, &[0]),
                vec![answer(
                    DONE,
                    0xff,
                    0x04,
                    0x85,
                    0x07,
                    &[0, 0x03, 0x20, 0x03, 0x20],
                )],
            ),
            (
                sent(0x1f, 0x0f, 0x84, 0x03, &[1, 0x04]),
                vec![answer(DONE, 0x1f, 0x0f, 0x84, 0x03, &[1, 0x04, 255])],
            ),
            (
                sent(0x1f, 0x0f, 0x84, 0x03, &[1, 0x01]),
                vec![answer(DONE, 0x1f, 0x0f, 0x84, 0x03, &[1, 0x01, 64])],
            ),
        ]);
        let caps = read_all(&Razer::new(mock, 0xff), &spec, &Default::default()).unwrap();
        let CapabilityState::Lighting { zones } = &caps[1] else {
            panic!("no lighting");
        };
        assert_eq!(
            zones.iter().map(|z| z.brightness).collect::<Vec<_>>(),
            vec![100, 25]
        );
        assert_eq!(zones[0].effect, EFFECT_STATIC);
    }

    #[test]
    fn sets_dpi_steps_and_reads_them_back() {
        let spec = parse_line("0099\tX\t26000\t\t0xff\t\t\tstages:0x1f")
            .unwrap()
            .2;
        assert_eq!(spec.stages, Some(0x1f));
        let mut set = vec![1, 2, 2];
        set.extend_from_slice(&[
            0, 0x03, 0x20, 0x03, 0x20, 0, 0, 1, 0x06, 0x40, 0x06, 0x40, 0, 0,
        ]);
        let mut read = set.clone();
        read[0] = 1;
        let mock = MockTransport::new(vec![
            (
                sent(0x1f, 0x04, 0x06, 0x26, &set),
                vec![answer(DONE, 0x1f, 0x04, 0x06, 0x26, &set)],
            ),
            (
                sent(0x1f, 0x04, 0x86, 0x26, &[1]),
                vec![answer(DONE, 0x1f, 0x04, 0x86, 0x26, &read)],
            ),
        ]);
        let mouse = Razer::new(mock, 0xff);
        mouse.set_stages(0x1f, &[800, 1600], 1).unwrap();
        assert!(mouse.t.finished());
        assert!(mouse.set_stages(0x1f, &[800; 6], 0).is_err());
        assert!(mouse.set_stages(0x1f, &[800], 1).is_err());
    }

    #[test]
    fn reads_the_bundled_keyboards() {
        let lines: Vec<_> = include_str!("../../../definitions/razer/keyboards.tsv")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .collect();
        assert!(lines.len() > 40);
        for line in lines {
            let (_, _, spec) =
                parse_keyboard_line(line).unwrap_or_else(|| panic!("can't read {line:?}"));
            assert!(spec.lighting.is_some() && spec.dpi_max.is_none());
        }
    }

    #[test]
    fn a_keyboard_with_only_lighting_is_read() {
        let (_, _, spec) =
            parse_keyboard_line("024e\tRazer BlackWidow V3\t0x3f:backlight:off,breath,spectrum")
                .unwrap();
        let mock = MockTransport::new(vec![(
            sent(0x3f, 0x0f, 0x84, 0x03, &[1, 0x05]),
            vec![answer(DONE, 0x3f, 0x0f, 0x84, 0x03, &[1, 0x05, 255])],
        )]);
        let caps = read_all(&Razer::new(mock, 0x3f), &spec, &Default::default()).unwrap();
        assert!(
            matches!(&caps[..], [CapabilityState::Lighting { zones }] if zones[0].id == "backlight")
        );
    }

    #[test]
    fn offers_dpi_in_steps_of_fifty() {
        assert_eq!(dpi_choices(300, 200), vec![100, 150, 200, 250, 300]);
        assert_eq!(dpi_choices(320, 1234), vec![100, 150, 200, 250, 300, 320]);
        assert_eq!(dpi_choices(300, 225), vec![100, 150, 200, 225, 250, 300]);
    }
}
