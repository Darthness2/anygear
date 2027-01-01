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
use std::time::Duration;

use crate::clock::{self, Instant};

use crate::capability::{
    CapabilityState, CapabilityValue, DksAction, DksKey, KeyCode, KeyColor, KeyDepth, KeyLayer,
    KeyPair, KeyPos, KeyRapid, KeyboardOptions, LightEffect, LightZone, PairMode, TapHoldKey,
    TapHoldKind,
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
/// Every key's rapid trigger as one table, four keys a message. ATK's own app writes rapid trigger
/// only this way: the one-key write (`RAPID`) keeps just the low byte of each distance.
const RAPID_TABLE: u8 = 0x0e;
const RAPID_TABLE_KEYS: usize = 4;
/// What a table message does to the stored copy: the first erases it, the last saves it.
const FLASH_NORMAL: u8 = 0;
const FLASH_ERASE: u8 = 1;
const FLASH_SAVE: u8 = 2;
const DEAD_ZONE: u8 = 0x0b;
const PAIRS: u8 = 0x20;
const TRAVEL: u8 = 0x24;
const DKS: u8 = 0x0f;
const FEATURE: u8 = 0x11;
/// Saves the per-key colours to the keyboard's memory.
const SAVE_KEY_COLORS: u8 = 0x12;
const ANTI_ACCIDENTAL: u8 = 0x1d;
const LOGO: u8 = 0x21;
const AI_MATCH: u8 = 0x25;
const SLEEP: u8 = 0x26;
const SIDE: u8 = 0x27;
const REPORT_RATE: u8 = 0x46;
/// Lets the keyboard restart itself after a polling-rate change.
const RESTART: u8 = 0x4e;

/// VIA lighting values (the keys' effect) and the per-key colour table.
const LIGHT_SET: u8 = 0x07;
const LIGHT_GET: u8 = 0x08;
const LIGHT_INFO: u8 = 0x41;
const KEY_COLORS_SET: u8 = 0x42;
const KEY_COLORS_GET: u8 = 0x45;
/// Keys per per-key colour message.
const KEY_COLORS_CHUNK: u8 = 8;

/// Polling rates by the keyboard's code.
const RATES: [(u8, u16); 4] = [(0, 8000), (1, 4000), (2, 2000), (3, 1000)];
/// Sleep times the keyboard offers, in minutes (0 never).
pub const SLEEP_CHOICES: [u8; 6] = [1, 3, 5, 10, 30, 0];

/// A lighting zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Keys,
    Logo,
    Side,
}

impl Zone {
    pub fn id(self) -> &'static str {
        match self {
            Zone::Keys => "keys",
            Zone::Logo => "logo",
            Zone::Side => "side",
        }
    }

    pub fn from_id(id: &str) -> Option<Zone> {
        [Zone::Keys, Zone::Logo, Zone::Side]
            .into_iter()
            .find(|z| z.id() == id)
    }

    fn effects(self) -> &'static [Effect] {
        match self {
            Zone::Keys => KEY_EFFECTS,
            Zone::Logo | Zone::Side => STRIP_EFFECTS,
        }
    }

    /// (brightness max, speed max)
    fn ranges(self) -> (u8, u8) {
        match self {
            Zone::Keys => (100, 255),
            Zone::Logo | Zone::Side => (100, 100),
        }
    }
}

/// A lighting effect: id, name, and whether it uses colour, speed and full colour.
struct Effect(u8, &'static str, bool, bool, bool);

/// The keys' effects, in ATK's own order (ATK HUB 3.2.34).
const KEY_EFFECTS: &[Effect] = &[
    Effect(0, "Off", false, false, false),
    Effect(1, "Custom", false, false, false),
    Effect(2, "Static", true, false, false),
    Effect(3, "Focus", true, false, false),
    Effect(4, "Up-down rainbow", true, false, false),
    Effect(5, "Left-right rainbow", true, false, false),
    Effect(6, "Breathing", true, true, false),
    Effect(7, "Ribbons", true, true, false),
    Effect(8, "Laser", true, true, false),
    Effect(9, "Pinwheel", true, true, false),
    Effect(11, "Vortex", true, true, false),
    Effect(13, "Spectrum cycle", false, true, false),
    Effect(14, "Streamer", false, true, false),
    Effect(19, "Colourful swirls", false, true, false),
    Effect(23, "Double vortex", false, true, false),
    Effect(25, "Christmas", false, true, false),
    Effect(26, "Spectrum breathing", true, true, false),
    Effect(28, "Spectrum float", true, true, false),
    Effect(30, "Digital rain", false, false, false),
    Effect(31, "Light up on press", true, true, true),
    Effect(36, "Cross", true, true, true),
    Effect(39, "Ripple on press", true, true, true),
    Effect(41, "Rainbow on press", true, true, true),
];

/// The logo and side strips' effects.
const STRIP_EFFECTS: &[Effect] = &[
    Effect(4, "Off", false, false, false),
    Effect(3, "Static", true, false, false),
    Effect(2, "Breathing", true, true, false),
    Effect(0, "Streamer", false, true, false),
    Effect(1, "Spectrum cycle", false, true, false),
];

/// The custom effect, which shows each key's own colour.
const CUSTOM_EFFECT: u8 = 1;

/// One zone's lighting as the keyboard stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawLight {
    pub effect: u8,
    pub brightness: u8,
    pub speed: u8,
    pub color: [u8; 3],
    pub colorful: bool,
}

/// What `read_all` should read, from the definition.
#[derive(Debug, Clone, Default)]
pub struct Features {
    pub pair_slots: u8,
    /// The keymap's layer names; empty when the keymap isn't shown.
    pub layers: Vec<String>,
    /// The factory first layer, row by row (0 = no key there), from the definition. Without
    /// one, a position is a key when the first layer gives it a code.
    pub layout: Vec<u16>,
    pub zones: Vec<Zone>,
    pub key_colors: bool,
    pub options: bool,
    pub polling: bool,
}

/// Sub-commands of the pairs and DKS channels.
const PAIR_READ: u8 = 1;
const PAIR_WRITE: u8 = 3;

const REPLY_WAIT: Duration = Duration::from_millis(300);
/// How long ATK's app waits after erasing and after saving a table.
#[cfg(not(test))]
const TABLE_PAUSE: Duration = Duration::from_millis(200);
#[cfg(test)]
const TABLE_PAUSE: Duration = Duration::from_millis(0);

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
    /// A value this keyboard doesn't offer.
    Invalid,
}

impl fmt::Display for AtkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtkError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            AtkError::NoReply => write!(f, "the keyboard didn't answer"),
            AtkError::NotKept => write!(f, "the keyboard didn't keep the change"),
            AtkError::Full(what) => write!(f, "all 20 {what} slots are in use; remove one first"),
            AtkError::NotSpecial => write!(f, "that key has no mod-tap, toggle or DKS on it"),
            AtkError::Invalid => write!(f, "that isn't a setting this keyboard offers"),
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

    /// What each matrix position does on a layer, row by row (0 = nothing).
    pub fn keymap(&self, m: Matrix, layer: u8) -> Result<Vec<u16>, AtkError> {
        let total = usize::from(m.rows) * usize::from(m.cols) * 2;
        let start = total * usize::from(layer);
        let mut bytes = Vec::with_capacity(total);
        while bytes.len() < total {
            let offset = start + bytes.len();
            let len = KEYMAP_CHUNK.min(total - bytes.len());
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

    /// (enabled, press, release). A key in a snap tap pair reports its pair's switch.
    pub fn rapid(&self, k: KeyPos) -> Result<(bool, u16, u16), AtkError> {
        let r = self.exchange(&[GET, CUSTOM, RAPID, k.row, k.col])?;
        Ok((r[5] != 0, be(&r, 8), be(&r, 6)))
    }

    /// One key's rapid trigger. The RS7 Air (firmware 2.02) keeps only the low byte of each
    /// distance written this way, so AnyGear writes through `set_rapid_table`; this stays for
    /// diagnostics.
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

    /// Every matrix position's rapid trigger, row by row: (enabled, press, release).
    pub fn rapid_table(&self, m: Matrix) -> Result<Vec<(bool, u16, u16)>, AtkError> {
        let total = usize::from(m.rows) * usize::from(m.cols);
        let mut table = Vec::with_capacity(total);
        while table.len() < total {
            let start = table.len();
            let [hi, lo] = (start as u16).to_be_bytes();
            let r = self.exchange(&[
                GET,
                CUSTOM,
                RAPID_TABLE,
                0,
                0,
                hi,
                lo,
                RAPID_TABLE_KEYS as u8,
            ])?;
            for e in r[8..8 + 5 * RAPID_TABLE_KEYS].chunks(5).take(total - start) {
                table.push((e[0] != 0, be(e, 3), be(e, 1)));
            }
        }
        Ok(table)
    }

    /// Writes the whole rapid trigger table, as ATK's own app does: the first message erases the
    /// stored copy and the last saves it, with a pause after each of those two.
    pub fn set_rapid_table(&self, table: &[(bool, u16, u16)]) -> Result<(), AtkError> {
        let chunks: Vec<&[(bool, u16, u16)]> = table.chunks(RAPID_TABLE_KEYS).collect();
        let last = chunks.len().saturating_sub(1);
        for (i, chunk) in chunks.iter().enumerate() {
            let op = if i == last {
                FLASH_SAVE
            } else if i == 0 {
                FLASH_ERASE
            } else {
                FLASH_NORMAL
            };
            let [hi, lo] = ((i * RAPID_TABLE_KEYS) as u16).to_be_bytes();
            let mut payload = vec![
                SET,
                CUSTOM,
                RAPID_TABLE,
                0,
                0,
                hi,
                lo,
                RAPID_TABLE_KEYS as u8,
                op,
            ];
            for &(enabled, press, release) in *chunk {
                payload.push(u8::from(enabled));
                payload.extend_from_slice(&release.to_be_bytes());
                payload.extend_from_slice(&press.to_be_bytes());
            }
            self.exchange(&payload)?;
            if i == 0 || i == last {
                clock::sleep(TABLE_PAUSE);
            }
        }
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
    /// A key's keycode on a layer.
    pub fn keycode(&self, layer: u8, k: KeyPos) -> Result<u16, AtkError> {
        let r = self.exchange(&[KEY_GET, layer, k.row, k.col])?;
        Ok(be(&r, 4))
    }

    pub fn set_keycode(&self, layer: u8, k: KeyPos, code: u16) -> Result<(), AtkError> {
        let [hi, lo] = code.to_be_bytes();
        self.exchange(&[KEY_SET, layer, k.row, k.col, hi, lo])?;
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

impl<T: Transport> Atk<T> {
    pub fn light(&self, zone: Zone) -> Result<RawLight, AtkError> {
        Ok(match zone {
            Zone::Keys => {
                let r = self.exchange(&[LIGHT_GET, LIGHT_INFO])?;
                RawLight {
                    effect: r[2],
                    speed: r[4],
                    color: [r[5], r[6], r[7]],
                    brightness: r[8],
                    colorful: r[9] != 0,
                }
            }
            Zone::Logo | Zone::Side => {
                let r = self.exchange(&[GET, CUSTOM, strip_channel(zone)])?;
                RawLight {
                    effect: r[3],
                    colorful: r[4] != 0,
                    brightness: r[5],
                    speed: r[6],
                    color: [r[7], r[8], r[9]],
                }
            }
        })
    }

    pub fn set_light(&self, zone: Zone, l: &RawLight) -> Result<(), AtkError> {
        let [r, g, b] = match zone {
            Zone::Keys => l.color,
            // The strips keep near-white colours one step lower than written (below 255);
            // writing one higher makes those read back exactly (see `same_light`).
            Zone::Logo | Zone::Side => l
                .color
                .map(|c| if (1..255).contains(&c) { c + 1 } else { c }),
        };
        let colorful = u8::from(l.colorful);
        match zone {
            Zone::Keys => self.exchange(&[
                LIGHT_SET,
                LIGHT_INFO,
                l.effect,
                0,
                l.speed,
                r,
                g,
                b,
                l.brightness,
                colorful,
            ])?,
            Zone::Logo | Zone::Side => self.exchange(&[
                SET,
                CUSTOM,
                strip_channel(zone),
                l.effect,
                colorful,
                l.brightness,
                l.speed,
                r,
                g,
                b,
            ])?,
        };
        Ok(())
    }

    /// Every matrix position's own colour, row by row.
    pub fn key_colors(&self, m: Matrix) -> Result<Vec<[u8; 3]>, AtkError> {
        let mut out = Vec::with_capacity(usize::from(m.rows) * usize::from(m.cols));
        for row in 0..m.rows {
            for col in (0..m.cols).step_by(usize::from(KEY_COLORS_CHUNK)) {
                let n = KEY_COLORS_CHUNK.min(m.cols - col);
                let r = self.exchange(&[LIGHT_GET, KEY_COLORS_GET, row, col, n])?;
                for i in 0..usize::from(n) {
                    out.push([r[5 + i * 3], r[6 + i * 3], r[7 + i * 3]]);
                }
            }
        }
        Ok(out)
    }

    /// Sets up to eight consecutive keys' colours on one row.
    pub fn set_key_colors(&self, row: u8, col: u8, colors: &[[u8; 3]]) -> Result<(), AtkError> {
        let mut payload = vec![LIGHT_SET, KEY_COLORS_SET, row, col, colors.len() as u8];
        for c in colors {
            payload.extend_from_slice(c);
        }
        self.exchange(&payload)?;
        Ok(())
    }

    pub fn save_key_colors(&self) -> Result<(), AtkError> {
        self.exchange(&[SET, CUSTOM, SAVE_KEY_COLORS])?;
        Ok(())
    }

    /// A one-byte setting on a custom channel.
    fn byte(&self, channel: u8) -> Result<u8, AtkError> {
        Ok(self.exchange(&[GET, CUSTOM, channel])?[3])
    }

    fn set_byte(&self, channel: u8, value: u8) -> Result<(), AtkError> {
        self.exchange(&[SET, CUSTOM, channel, value])?;
        Ok(())
    }

    /// The options and the feature block's RGB area byte, which writes must keep.
    pub fn options(&self) -> Result<(KeyboardOptions, u8), AtkError> {
        let f = self.exchange(&[GET, CUSTOM, FEATURE])?;
        let o = KeyboardOptions {
            swap_wasd: f[4] != 0,
            mac: f[5] != 0,
            win_lock: f[6] != 0,
            anti_ghosting: f[7],
            anti_accidental: self.byte(ANTI_ACCIDENTAL)? != 0,
            // Stored inverted: 0 means on.
            ai_match: self.byte(AI_MATCH)? == 0,
            sleep: self.byte(SLEEP)?,
        };
        Ok((o, f[3]))
    }

    fn set_feature(&self, rgb_area: u8, o: &KeyboardOptions) -> Result<(), AtkError> {
        self.exchange(&[
            SET,
            CUSTOM,
            FEATURE,
            rgb_area,
            u8::from(o.swap_wasd),
            u8::from(o.mac),
            u8::from(o.win_lock),
            o.anti_ghosting,
        ])?;
        Ok(())
    }

    pub fn polling_rate(&self) -> Result<u16, AtkError> {
        let code = self.byte(REPORT_RATE)?;
        RATES
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, hz)| *hz)
            .ok_or(AtkError::Invalid)
    }

    /// Changes the polling rate. The keyboard restarts (and briefly disconnects) to apply it.
    pub fn set_polling_rate(&self, hz: u16) -> Result<(), AtkError> {
        let code = RATES
            .iter()
            .find(|(_, h)| *h == hz)
            .map(|(c, _)| *c)
            .ok_or(AtkError::Invalid)?;
        self.set_byte(RESTART, 1)?;
        match self.set_byte(REPORT_RATE, code) {
            // It may restart (and disconnect) before it answers.
            Ok(()) | Err(AtkError::NoReply) | Err(AtkError::Io(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// Whether the keyboard kept a lighting change. The logo and side strips convert colours
/// internally, so they read back close to what was written rather than exactly: near-white
/// colours a step lower (236 as 235), saturated ones further (0, 64, 255 as 0, 54, 255).
fn same_light(zone: Zone, got: &RawLight, want: &RawLight) -> bool {
    let close = |a: u8, b: u8| a.abs_diff(b) <= 16;
    let colors = match zone {
        Zone::Keys => got.color == want.color,
        Zone::Logo | Zone::Side => got.color.iter().zip(want.color).all(|(a, b)| close(*a, b)),
    };
    (got.effect, got.brightness, got.speed, got.colorful)
        == (want.effect, want.brightness, want.speed, want.colorful)
        && colors
}

fn strip_channel(zone: Zone) -> u8 {
    match zone {
        Zone::Side => SIDE,
        _ => LOGO,
    }
}

fn zone_state(zone: Zone, l: &RawLight) -> LightZone {
    let (brightness_max, speed_max) = zone.ranges();
    LightZone {
        id: zone.id().to_string(),
        effect: l.effect,
        effects: zone
            .effects()
            .iter()
            .map(|e| LightEffect {
                id: e.0,
                name: e.1.to_string(),
                color: e.2,
                speed: e.3,
                colorful: e.4,
                per_key: zone == Zone::Keys && e.0 == CUSTOM_EFFECT,
            })
            .collect(),
        brightness: l.brightness,
        brightness_max,
        speed: l.speed,
        speed_max,
        color: l.color,
        colorful: l.colorful,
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
        // Lighting value; per-key colour reads also echo row and column.
        LIGHT_GET => same(1) && (request.get(1) != Some(&KEY_COLORS_GET) || (same(2) && same(3))),
        LIGHT_SET => same(1),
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
                Some(&RAPID_TABLE) => same(5) && same(6),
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
    features: &Features,
) -> Result<Vec<CapabilityState>, AtkError> {
    let pair_slots = features.pair_slots;
    let limits = atk.travel_limits()?;
    let keymap = atk.keymap(m, 0)?;
    let base = if features.layout.len() == keymap.len() {
        &features.layout
    } else {
        &keymap
    };
    let index = |k: KeyPos| usize::from(k.row) * usize::from(m.cols) + usize::from(k.col);
    let is_key = |k: KeyPos| base[index(k)] != 0;
    let mut depths = Vec::new();
    let mut rapids = Vec::new();
    for row in 0..m.rows {
        for col in 0..m.cols {
            let code = keymap[usize::from(row) * usize::from(m.cols) + usize::from(col)];
            let k = KeyPos { row, col };
            if !is_key(k) {
                continue;
            }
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
    let mut caps = vec![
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
    ];
    if !features.zones.is_empty() {
        let mut zones = Vec::new();
        for z in &features.zones {
            zones.push(zone_state(*z, &atk.light(*z)?));
        }
        caps.push(CapabilityState::Lighting { zones });
    }
    if features.key_colors {
        let colors = atk.key_colors(m)?;
        let keys = positions(m)
            .zip(colors)
            .filter(|(k, _)| is_key(*k))
            .map(|(k, color)| KeyColor {
                row: k.row,
                col: k.col,
                color,
            })
            .collect();
        caps.push(CapabilityState::KeyColors { keys });
    }
    if !features.layers.is_empty() {
        let mut layers = Vec::new();
        for (i, name) in features.layers.iter().enumerate() {
            let codes = if i == 0 {
                keymap.clone()
            } else {
                atk.keymap(m, i as u8)?
            };
            let keys = positions(m)
                .zip(codes)
                .filter(|(k, _)| is_key(*k))
                .map(|(k, code)| KeyCode {
                    row: k.row,
                    col: k.col,
                    code,
                })
                .collect();
            layers.push(KeyLayer {
                name: name.clone(),
                keys,
            });
        }
        let layout = positions(m)
            .filter(|k| is_key(*k))
            .map(|k| KeyCode {
                row: k.row,
                col: k.col,
                code: base[index(k)],
            })
            .collect();
        caps.push(CapabilityState::KeyMap {
            layers,
            layout,
            layout_options: None,
        });
    }
    if features.options {
        caps.push(CapabilityState::KeyboardOptions(atk.options()?.0));
    }
    if features.polling {
        caps.push(CapabilityState::PollingRate {
            hz: Some(atk.polling_rate()?),
            choices: vec![1000, 2000, 4000, 8000],
            changeable: true,
        });
    }
    Ok(caps)
}

/// Every matrix position, row by row.
fn positions(m: Matrix) -> impl Iterator<Item = KeyPos> {
    (0..m.rows).flat_map(move |row| (0..m.cols).map(move |col| KeyPos { row, col }))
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
    if let Some(s) = slot_of(atk.keycode(0, key)?).filter(|s| range.contains(s)) {
        return Ok(s);
    }
    free_slot(&atk.keymap(m, 0)?, slot_of, range).ok_or(AtkError::Full(what))
}

/// Sets a key's keycode on the first layer and reads it back.
fn bind<T: Transport>(atk: &Atk<T>, key: KeyPos, code: u16) -> Result<(), AtkError> {
    bind_on(atk, 0, key, code)
}

fn bind_on<T: Transport>(atk: &Atk<T>, layer: u8, key: KeyPos, code: u16) -> Result<(), AtkError> {
    atk.set_keycode(layer, key, code)?;
    if atk.keycode(layer, key)? != code {
        return Err(AtkError::NotKept);
    }
    Ok(())
}

/// Empties the mod-tap, toggle or DKS entries these old first-layer codes pointed at, unless a
/// key still points at them.
fn release_entries<T: Transport>(atk: &Atk<T>, m: Matrix, old: &[u16]) -> Result<(), AtkError> {
    let special: Vec<u16> = old
        .iter()
        .copied()
        .filter(|c| td_slot(*c).is_some() || dks_slot(*c).is_some())
        .collect();
    if special.is_empty() {
        return Ok(());
    }
    let keymap = atk.keymap(m, 0)?;
    for code in special {
        if keymap.contains(&code) {
            continue;
        }
        if let Some(slot) = td_slot(code) {
            atk.set_tap_dance(slot, 0, 0, EMPTY_TERM)?;
        } else if let Some(slot) = dks_slot(code) {
            atk.set_dks(slot, &RawDks::default())?;
        }
    }
    Ok(())
}

/// The snap tap pair slots in use, with what each holds.
fn pairs_in_use<T: Transport>(atk: &Atk<T>, slots: u8) -> Result<Vec<(u8, RawPair)>, AtkError> {
    let mut out = Vec::new();
    for slot in 0..slots {
        let p = atk.pair(slot)?;
        if p.mode != 0 {
            out.push((slot, p));
        }
    }
    Ok(out)
}

/// Keys that get the same rapid trigger.
#[derive(Debug, Clone, Copy)]
pub struct RapidGroup<'a> {
    pub keys: &'a [KeyPos],
    pub enabled: bool,
    pub press: u16,
    pub release: u16,
}

/// Sets several groups' rapid trigger in one go and reads it back. The keyboard only takes the
/// whole table, with a pause at each end, so a write per group would make a profile slow.
pub fn apply_rapid<T: Transport>(
    atk: &Atk<T>,
    m: Matrix,
    pair_slots: u8,
    groups: &[RapidGroup],
) -> Result<(), AtkError> {
    // Keys in a snap tap pair follow the pair's own switch: turn the pair on or off first (its
    // other key follows). If groups disagree about a pair, the last one wins.
    let pairs = pairs_in_use(atk, pair_slots)?;
    let switch = |pair: &RawPair| {
        groups
            .iter()
            .rev()
            .find(|g| g.keys.contains(&pair.first) || g.keys.contains(&pair.second))
            .map(|g| g.enabled)
    };
    for (slot, pair) in &pairs {
        let Some(rapid) = switch(pair).filter(|on| *on != pair.rapid) else {
            continue;
        };
        atk.set_pair(*slot, &RawPair { rapid, ..*pair })?;
        if atk.pair(*slot)?.rapid != rapid {
            return Err(AtkError::NotKept);
        }
    }
    let before = atk.rapid_table(m)?;
    let mut table = before.clone();
    let cols = usize::from(m.cols);
    for g in groups {
        for k in g.keys {
            let entry = table
                .get_mut(usize::from(k.row) * cols + usize::from(k.col))
                .filter(|_| k.col < m.cols)
                .ok_or(AtkError::Invalid)?;
            let enabled = pairs
                .iter()
                .find(|(_, p)| p.first == *k || p.second == *k)
                .and_then(|(_, p)| switch(p))
                .unwrap_or(g.enabled);
            *entry = (enabled, g.press, g.release);
        }
    }
    if table != before {
        atk.set_rapid_table(&table)?;
        if atk.rapid_table(m)? != table {
            return Err(AtkError::NotKept);
        }
    }
    Ok(())
}

/// Applies one change and reads it back. The definition has already checked the values.
/// `pair_slots` is how many snap tap pair slots the keyboard has: a key in a pair presses at the
/// pair's own actuation point and follows the pair's rapid trigger switch.
pub fn apply<T: Transport>(
    atk: &Atk<T>,
    m: Matrix,
    pair_slots: u8,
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
            let reused = dks_slot(atk.keycode(0, *key)?);
            let slot = match reused {
                Some(s) => s,
                None => free_slot(&atk.keymap(m, 0)?, dks_slot, 0..DKS_SLOTS)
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
        CapabilityValue::Lighting {
            zone,
            effect,
            brightness,
            speed,
            color,
            colorful,
        } => {
            let zone = Zone::from_id(zone).ok_or(AtkError::Invalid)?;
            let (brightness_max, speed_max) = zone.ranges();
            if !zone.effects().iter().any(|e| e.0 == *effect)
                || *brightness > brightness_max
                || *speed > speed_max
            {
                return Err(AtkError::Invalid);
            }
            let l = RawLight {
                effect: *effect,
                brightness: *brightness,
                speed: *speed,
                color: *color,
                colorful: *colorful,
            };
            atk.set_light(zone, &l)?;
            if !same_light(zone, &atk.light(zone)?, &l) {
                return Err(AtkError::NotKept);
            }
        }
        CapabilityValue::KeyColors(keys) => {
            let mut colors = atk.key_colors(m)?;
            let cols = usize::from(m.cols);
            let mut rows_changed: Vec<(u8, u8)> = Vec::new();
            for k in keys {
                let i = usize::from(k.row) * cols + usize::from(k.col);
                if colors[i] != k.color {
                    colors[i] = k.color;
                    let chunk = (k.row, k.col - k.col % KEY_COLORS_CHUNK);
                    if !rows_changed.contains(&chunk) {
                        rows_changed.push(chunk);
                    }
                }
            }
            for &(row, col) in &rows_changed {
                let start = usize::from(row) * cols + usize::from(col);
                let n = usize::from(KEY_COLORS_CHUNK.min(m.cols - col));
                atk.set_key_colors(row, col, &colors[start..start + n])?;
            }
            if !rows_changed.is_empty() {
                clock::sleep(Duration::from_millis(100));
                atk.save_key_colors()?;
                if atk.key_colors(m)? != colors {
                    return Err(AtkError::NotKept);
                }
            }
        }
        CapabilityValue::KeyboardOptions(want) => {
            if want.anti_ghosting > 2 || !SLEEP_CHOICES.contains(&want.sleep) {
                return Err(AtkError::Invalid);
            }
            let (have, rgb_area) = atk.options()?;
            if (have.mac, have.swap_wasd, have.win_lock, have.anti_ghosting)
                != (want.mac, want.swap_wasd, want.win_lock, want.anti_ghosting)
            {
                atk.set_feature(rgb_area, want)?;
            }
            if have.anti_accidental != want.anti_accidental {
                atk.set_byte(ANTI_ACCIDENTAL, u8::from(want.anti_accidental))?;
            }
            if have.ai_match != want.ai_match {
                atk.set_byte(AI_MATCH, u8::from(!want.ai_match))?;
            }
            if have.sleep != want.sleep {
                atk.set_byte(SLEEP, want.sleep)?;
            }
            if atk.options()?.0 != *want {
                return Err(AtkError::NotKept);
            }
        }
        CapabilityValue::PollingRate(hz) => atk.set_polling_rate(*hz)?,
        CapabilityValue::PlainKey { key, code } => {
            let current = atk.keycode(0, *key)?;
            if td_slot(current).is_none() && dks_slot(current).is_none() {
                return Err(AtkError::NotSpecial);
            }
            bind(atk, *key, *code)?;
            // Empty the entry it used, unless another key still points at it.
            release_entries(atk, m, &[current])?;
        }
        CapabilityValue::KeyMap { layer, keys } => {
            // The definition has checked every code; mod-tap, toggle and DKS codes are never
            // set this way.
            if keys
                .iter()
                .any(|k| td_slot(k.code).is_some() || dks_slot(k.code).is_some())
            {
                return Err(AtkError::Invalid);
            }
            let mut old = Vec::new();
            for k in keys {
                let pos = KeyPos {
                    row: k.row,
                    col: k.col,
                };
                let current = atk.keycode(*layer, pos)?;
                if current == k.code {
                    continue;
                }
                bind_on(atk, *layer, pos, k.code)?;
                if *layer == 0 {
                    old.push(current);
                }
            }
            release_entries(atk, m, &old)?;
        }
        CapabilityValue::Actuation { keys, depth } => {
            // Read only if a key turns out to be in a pair.
            let mut pairs: Option<Vec<(u8, RawPair)>> = None;
            let mut moved: Vec<u8> = Vec::new();
            for &k in keys {
                atk.set_depth(k, *depth)?;
                if atk.depth(k)? == *depth {
                    continue;
                }
                // A key in a snap tap pair keeps pressing at the pair's point, whatever its own
                // says: move the pair's point instead (its other key moves with it).
                if pairs.is_none() {
                    pairs = Some(pairs_in_use(atk, pair_slots)?);
                }
                let Some(&(slot, pair)) = pairs
                    .iter()
                    .flatten()
                    .find(|(_, p)| p.first == k || p.second == k)
                else {
                    return Err(AtkError::NotKept);
                };
                if !moved.contains(&slot) {
                    atk.set_pair(
                        slot,
                        &RawPair {
                            point: *depth,
                            ..pair
                        },
                    )?;
                    moved.push(slot);
                }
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
            let group = RapidGroup {
                keys,
                enabled: *enabled,
                press: *press,
                release: *release,
            };
            apply_rapid(atk, m, pair_slots, &[group])?;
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
    fn reads_a_later_layer_from_its_own_offset() {
        // Layer 1 of a 1x2 matrix starts 4 bytes in.
        let m = Matrix { rows: 1, cols: 2 };
        let a = atk(vec![(
            req(&[0x12, 0, 4, 4]),
            vec![rep(&[0x12, 0, 4, 4, 0x00, 0xb3, 0x00, 0x01])],
        )]);
        assert_eq!(a.keymap(m, 1).unwrap(), vec![0xb3, 0x01]);
    }

    #[test]
    fn remaps_a_key_on_a_fn_layer_and_reads_it_back() {
        let m = Matrix { rows: 1, cols: 2 };
        let a = atk(vec![
            (
                req(&[0x04, 1, 0, 1]),
                vec![rep(&[0x04, 1, 0, 1, 0x00, 0x01])],
            ),
            (
                req(&[0x05, 1, 0, 1, 0x00, 0xa8]),
                vec![rep(&[0x05, 1, 0, 1, 0x00, 0xa8])],
            ),
            (
                req(&[0x04, 1, 0, 1]),
                vec![rep(&[0x04, 1, 0, 1, 0x00, 0xa8])],
            ),
            // Already as asked: not written.
            (
                req(&[0x04, 1, 0, 0]),
                vec![rep(&[0x04, 1, 0, 0, 0x7e, 0x40])],
            ),
        ]);
        apply(
            &a,
            m,
            0,
            &CapabilityValue::KeyMap {
                layer: 1,
                keys: vec![
                    KeyCode {
                        row: 0,
                        col: 1,
                        code: 0xa8,
                    },
                    KeyCode {
                        row: 0,
                        col: 0,
                        code: 0x7e40,
                    },
                ],
            },
        )
        .unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn remapping_a_mod_tap_key_empties_its_entry() {
        let m = Matrix { rows: 1, cols: 2 };
        let a = atk(vec![
            (
                req(&[0x04, 0, 0, 1]),
                vec![rep(&[0x04, 0, 0, 1, 0x57, 0x02])],
            ),
            (
                req(&[0x05, 0, 0, 1, 0x00, 0x04]),
                vec![rep(&[0x05, 0, 0, 1, 0x00, 0x04])],
            ),
            (
                req(&[0x04, 0, 0, 1]),
                vec![rep(&[0x04, 0, 0, 1, 0x00, 0x04])],
            ),
            (
                req(&[0x12, 0, 0, 4]),
                vec![rep(&[0x12, 0, 0, 4, 0x00, 0x29, 0x00, 0x04])],
            ),
            (
                req(&[0xfe, 0x0d, 0x02, 2, 0, 0, 0, 0, 0x00, 0xc8]),
                vec![rep(&[0xfe, 0x0d, 0x02, 2])],
            ),
        ]);
        apply(
            &a,
            m,
            0,
            &CapabilityValue::KeyMap {
                layer: 0,
                keys: vec![KeyCode {
                    row: 0,
                    col: 1,
                    code: 0x04,
                }],
            },
        )
        .unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn never_points_a_key_at_an_entry_through_the_keymap() {
        let a = atk(vec![]);
        for code in [TD_BASE + 3, DKS_BASE] {
            let result = apply(
                &a,
                M,
                0,
                &CapabilityValue::KeyMap {
                    layer: 0,
                    keys: vec![KeyCode {
                        row: 0,
                        col: 0,
                        code,
                    }],
                },
            );
            assert!(matches!(result, Err(AtkError::Invalid)));
        }
        assert!(a.t.writes.lock().unwrap().is_empty());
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
        let map = a.keymap(m, 0).unwrap();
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
            0,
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
            0,
            &CapabilityValue::Actuation {
                keys: vec![k],
                depth: 600,
            },
        )
        .unwrap_err();
        assert!(matches!(err, AtkError::NotKept));
    }

    /// One rapid trigger table message: its header, then (enabled, release, press) per key.
    fn table(op: &[u8], start: u8, keys: &[(u8, u16, u16)]) -> Vec<u8> {
        let mut out = vec![op[0], 0x96, 0x0e, 0, 0, 0, start, 4];
        out.extend_from_slice(&op[1..]);
        for &(on, press, release) in keys {
            out.push(on);
            out.extend_from_slice(&release.to_be_bytes());
            out.extend_from_slice(&press.to_be_bytes());
        }
        out
    }

    #[test]
    fn reads_the_rapid_trigger_table_four_keys_at_a_time() {
        // A real reply from an RS7 Air: every key on at 0.001 mm.
        let a = atk(vec![(
            req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]),
            vec![rep(&table(&[0x02], 0, &[(1, 1, 1); 4]))],
        )]);
        let m = Matrix { rows: 1, cols: 3 };
        assert_eq!(a.rapid_table(m).unwrap(), vec![(true, 1, 1); 3]);
    }

    #[test]
    fn sets_rapid_trigger_through_the_table_with_full_distances() {
        // The one-key write keeps only the low byte of each distance, so 300 and 600 must go
        // through the table: erase with the first message, save with the last.
        let m = Matrix { rows: 1, cols: 6 };
        let before = [(1, 1, 1), (1, 1, 1), (0, 500, 500), (1, 1, 1)];
        let rest = [(1, 1, 1), (1, 1, 1)];
        let changed = [(1, 1, 1), (1, 300, 600), (0, 500, 500), (1, 1, 1)];
        let a = atk(vec![
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]),
                vec![rep(&table(&[0x02], 0, &before))],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 4, 4]),
                vec![rep(&table(&[0x02], 4, &rest))],
            ),
            (
                req(&table(&[0x03, 1], 0, &changed)),
                vec![rep(&[0x03, 0x96, 0x0e])],
            ),
            (
                req(&table(&[0x03, 2], 4, &rest)),
                vec![rep(&[0x03, 0x96, 0x0e])],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]),
                vec![rep(&table(&[0x02], 0, &changed))],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 4, 4]),
                vec![rep(&table(&[0x02], 4, &rest))],
            ),
        ]);
        let value = CapabilityValue::RapidTrigger {
            keys: vec![KeyPos { row: 0, col: 1 }],
            enabled: true,
            press: 300,
            release: 600,
        };
        apply(&a, m, 0, &value).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn several_rapid_trigger_groups_take_one_table_write() {
        let m = Matrix { rows: 1, cols: 3 };
        let pad = (0, 0, 0);
        let before = [(1, 1, 1), (1, 1, 1), (1, 1, 1), pad];
        let after = [(1, 300, 600), (0, 500, 500), (1, 1, 1), pad];
        let read = req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]);
        let write = table(&[0x03, 2], 0, &after[..3]);
        let a = atk(vec![
            (read.clone(), vec![rep(&table(&[0x02], 0, &before))]),
            (req(&write), vec![rep(&[0x03, 0x96, 0x0e])]),
            (read, vec![rep(&table(&[0x02], 0, &after))]),
        ]);
        let groups = [
            RapidGroup {
                keys: &[KeyPos { row: 0, col: 0 }],
                enabled: true,
                press: 300,
                release: 600,
            },
            RapidGroup {
                keys: &[KeyPos { row: 0, col: 1 }],
                enabled: false,
                press: 500,
                release: 500,
            },
        ];
        apply_rapid(&a, m, 0, &groups).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn rapid_trigger_the_keyboard_cut_short_is_reported() {
        let m = Matrix { rows: 1, cols: 2 };
        let a = atk(vec![
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]),
                vec![rep(&table(&[0x02], 0, &[(1, 1, 1), (1, 1, 1)]))],
            ),
            (
                req(&table(&[0x03, 2], 0, &[(1, 1000, 1000), (1, 1, 1)])),
                vec![rep(&[0x03, 0x96, 0x0e])],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]),
                vec![rep(&table(&[0x02], 0, &[(1, 232, 232), (1, 1, 1)]))],
            ),
        ]);
        let value = CapabilityValue::RapidTrigger {
            keys: vec![KeyPos { row: 0, col: 0 }],
            enabled: true,
            press: 1000,
            release: 1000,
        };
        assert!(matches!(apply(&a, m, 0, &value), Err(AtkError::NotKept)));
    }

    /// Slot 0 as a real RS7 Air reported it: A and D, last pressed wins, at 0.05 mm with rapid
    /// trigger on.
    const PAIR_AD: [u8; 18] = [
        0x02, 0x96, 0x20, 0, 0, 1, 0, 2, 0, 0x00, 0x32, 0, 1, 3, 1, 3, 3, 0,
    ];

    #[test]
    fn a_paired_key_moves_its_pairs_point() {
        // The keyboard ignores a paired key's own point; the pair's point is what it presses at.
        let a_key = KeyPos { row: 3, col: 1 };
        let a = atk(vec![
            (
                req(&[0x03, 0x96, 0x03, 3, 1, 0x03, 0xe8]),
                vec![rep(&[0x03, 0x96, 0x03, 3, 1])],
            ),
            (
                req(&[0x02, 0x96, 0x03, 3, 1]),
                vec![rep(&[0x02, 0x96, 0x03, 3, 1, 0x00, 0x32])],
            ),
            (
                req(&[0x02, 0x96, 0x20, 0, 0, 1, 0, 0, 0]),
                vec![rep(&PAIR_AD)],
            ),
            (
                req(&[0x02, 0x96, 0x20, 0, 0, 1, 1, 0, 1]),
                vec![rep(&[0x02, 0x96, 0x20, 0, 0, 1, 1, 0, 1])],
            ),
            (
                req(&[
                    0x03, 0x96, 0x20, 0, 0, 3, 0, 2, 0, 0x03, 0xe8, 0, 1, 3, 1, 3, 3, 0,
                ]),
                vec![rep(&[0x03, 0x96, 0x20])],
            ),
            (
                req(&[0x02, 0x96, 0x03, 3, 1]),
                vec![rep(&[0x02, 0x96, 0x03, 3, 1, 0x03, 0xe8])],
            ),
        ]);
        let value = CapabilityValue::Actuation {
            keys: vec![a_key],
            depth: 1000,
        };
        apply(&a, M, 2, &value).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn rapid_trigger_off_on_a_paired_key_turns_its_pair_off() {
        // A paired key follows its pair's switch, so the pair goes off first; then the key's
        // own entry in the table.
        let m = Matrix { rows: 4, cols: 2 };
        let off_pair = [
            0x03, 0x96, 0x20, 0, 0, 3, 0, 2, 0, 0x00, 0x32, 0, 0, 3, 1, 3, 3, 0,
        ];
        let mut read_back = PAIR_AD;
        read_back[12] = 0;
        let on = [(1, 1, 1); 4];
        let after = [(1, 1, 1), (1, 1, 1), (1, 1, 1), (0, 1, 1)];
        let a = atk(vec![
            (
                req(&[0x02, 0x96, 0x20, 0, 0, 1, 0, 0, 0]),
                vec![rep(&PAIR_AD)],
            ),
            (req(&off_pair), vec![rep(&[0x03, 0x96, 0x20])]),
            (
                req(&[0x02, 0x96, 0x20, 0, 0, 1, 0, 0, 0]),
                vec![rep(&read_back)],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]),
                vec![rep(&table(&[0x02], 0, &on))],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 4, 4]),
                vec![rep(&table(&[0x02], 4, &on))],
            ),
            (
                req(&table(&[0x03, 1], 0, &on)),
                vec![rep(&[0x03, 0x96, 0x0e])],
            ),
            (
                req(&table(&[0x03, 2], 4, &after)),
                vec![rep(&[0x03, 0x96, 0x0e])],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 0, 4]),
                vec![rep(&table(&[0x02], 0, &on))],
            ),
            (
                req(&[0x02, 0x96, 0x0e, 0, 0, 0, 4, 4]),
                vec![rep(&table(&[0x02], 4, &after))],
            ),
        ]);
        let value = CapabilityValue::RapidTrigger {
            keys: vec![KeyPos { row: 3, col: 1 }],
            enabled: false,
            press: 1,
            release: 1,
        };
        apply(&a, m, 1, &value).unwrap();
        assert!(a.t.finished());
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
        apply(&a, M, 0, &CapabilityValue::KeyPair(pair)).unwrap();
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
        assert!(apply(&a, M, 0, &CapabilityValue::KeyPair(pair)).is_err());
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
        apply(&a, m, 0, &value).unwrap();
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
        apply(&a, m, 0, &value).unwrap();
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
            0,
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
            0,
            &CapabilityValue::PlainKey {
                key: KeyPos { row: 0, col: 1 },
                code: 0x04,
            },
        )
        .unwrap_err();
        assert!(matches!(err, AtkError::NotSpecial));
        assert_eq!(a.t.writes.lock().unwrap().len(), 1, "only the read");
    }

    // Lighting and options. Replies are from a real RS7 Air.

    #[test]
    fn reads_the_keys_lighting() {
        let a = atk(vec![(
            req(&[0x08, 0x41]),
            vec![rep(&[
                0x08, 0x41, 0x24, 0x00, 0x30, 0x19, 0x00, 0xff, 0x0e, 0x00,
            ])],
        )]);
        assert_eq!(
            a.light(Zone::Keys).unwrap(),
            RawLight {
                effect: 36,
                brightness: 14,
                speed: 48,
                color: [25, 0, 255],
                colorful: false
            }
        );
    }

    #[test]
    fn reads_the_logo_and_side_strips() {
        let a = atk(vec![
            (
                req(&[0x02, 0x96, 0x21]),
                vec![rep(&[
                    0x02, 0x96, 0x21, 0x00, 0x00, 0x0a, 0x64, 0xec, 0xf3, 0xff,
                ])],
            ),
            (
                req(&[0x02, 0x96, 0x27]),
                vec![rep(&[
                    0x02, 0x96, 0x27, 0x04, 0x00, 0x64, 0x20, 0xff, 0xf7, 0xfa,
                ])],
            ),
        ]);
        let logo = a.light(Zone::Logo).unwrap();
        assert_eq!(
            (logo.effect, logo.brightness, logo.speed, logo.color),
            (0, 10, 100, [236, 243, 255])
        );
        let side = a.light(Zone::Side).unwrap();
        assert_eq!((side.effect, side.brightness, side.speed), (4, 100, 32));
    }

    #[test]
    fn writes_the_keys_lighting_and_reads_it_back() {
        let set = [0x07, 0x41, 2, 0, 0x30, 0xff, 0x00, 0x40, 50, 0];
        let a = atk(vec![
            (req(&set), vec![rep(&set[..2])]),
            (
                req(&[0x08, 0x41]),
                vec![rep(&[0x08, 0x41, 2, 0, 0x30, 0xff, 0x00, 0x40, 50, 0])],
            ),
        ]);
        let value = CapabilityValue::Lighting {
            zone: "keys".into(),
            effect: 2,
            brightness: 50,
            speed: 0x30,
            color: [255, 0, 64],
            colorful: false,
        };
        apply(&a, M, 0, &value).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn refuses_an_effect_the_zone_does_not_have() {
        let a = atk(vec![]);
        let value = CapabilityValue::Lighting {
            zone: "logo".into(),
            effect: 36,
            brightness: 50,
            speed: 10,
            color: [0, 0, 0],
            colorful: false,
        };
        assert!(matches!(
            apply(&a, M, 0, &value).unwrap_err(),
            AtkError::Invalid
        ));
        assert!(a.t.writes.lock().unwrap().is_empty());
    }

    #[test]
    fn reads_options_with_ai_match_inverted() {
        let a = atk(vec![
            (
                req(&[0x02, 0x96, 0x11]),
                vec![rep(&[0x02, 0x96, 0x11, 0, 0, 0, 0, 1, 1])],
            ),
            (req(&[0x02, 0x96, 0x1d]), vec![rep(&[0x02, 0x96, 0x1d, 1])]),
            (req(&[0x02, 0x96, 0x25]), vec![rep(&[0x02, 0x96, 0x25, 0])]),
            (req(&[0x02, 0x96, 0x26]), vec![rep(&[0x02, 0x96, 0x26, 0])]),
        ]);
        let (o, rgb_area) = a.options().unwrap();
        assert_eq!(rgb_area, 0);
        assert_eq!(
            o,
            KeyboardOptions {
                mac: false,
                swap_wasd: false,
                win_lock: false,
                anti_ghosting: 1,
                anti_accidental: true,
                ai_match: true,
                sleep: 0,
            }
        );
    }

    #[test]
    fn writes_only_the_options_that_changed() {
        let feature = [0x02, 0x96, 0x11, 0, 0, 0, 0, 1, 1];
        let mac_on = [0x02, 0x96, 0x11, 0, 0, 1, 0, 1, 1];
        let a = atk(vec![
            (req(&[0x02, 0x96, 0x11]), vec![rep(&feature)]),
            (req(&[0x02, 0x96, 0x1d]), vec![rep(&[0x02, 0x96, 0x1d, 1])]),
            (req(&[0x02, 0x96, 0x25]), vec![rep(&[0x02, 0x96, 0x25, 0])]),
            (req(&[0x02, 0x96, 0x26]), vec![rep(&[0x02, 0x96, 0x26, 0])]),
            (
                req(&[0x03, 0x96, 0x11, 0, 0, 1, 0, 1]),
                vec![rep(&[0x03, 0x96, 0x11])],
            ),
            (req(&[0x02, 0x96, 0x11]), vec![rep(&mac_on)]),
            (req(&[0x02, 0x96, 0x1d]), vec![rep(&[0x02, 0x96, 0x1d, 1])]),
            (req(&[0x02, 0x96, 0x25]), vec![rep(&[0x02, 0x96, 0x25, 0])]),
            (req(&[0x02, 0x96, 0x26]), vec![rep(&[0x02, 0x96, 0x26, 0])]),
        ]);
        let want = KeyboardOptions {
            mac: true,
            swap_wasd: false,
            win_lock: false,
            anti_ghosting: 1,
            anti_accidental: true,
            ai_match: true,
            sleep: 0,
        };
        apply(&a, M, 0, &CapabilityValue::KeyboardOptions(want)).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn writes_changed_key_colours_in_chunks_and_saves() {
        let m = Matrix { rows: 1, cols: 10 };
        let zeros = |col: u8, n: u8| {
            let mut r = vec![0x08, 0x45, 0, col, n];
            r.extend(std::iter::repeat_n(0u8, usize::from(n) * 3));
            r
        };
        let mut second_after = vec![0x08, 0x45, 0, 8, 2, 0, 0, 0];
        second_after.extend_from_slice(&[255, 0, 0]);
        let a = atk(vec![
            (req(&[0x08, 0x45, 0, 0, 8]), vec![rep(&zeros(0, 8))]),
            (req(&[0x08, 0x45, 0, 8, 2]), vec![rep(&zeros(8, 2))]),
            (
                req(&[0x07, 0x42, 0, 8, 2, 0, 0, 0, 255, 0, 0]),
                vec![rep(&[0x07, 0x42])],
            ),
            (req(&[0x03, 0x96, 0x12]), vec![rep(&[0x03, 0x96, 0x12])]),
            (req(&[0x08, 0x45, 0, 0, 8]), vec![rep(&zeros(0, 8))]),
            (req(&[0x08, 0x45, 0, 8, 2]), vec![rep(&second_after)]),
        ]);
        let value = CapabilityValue::KeyColors(vec![KeyColor {
            row: 0,
            col: 9,
            color: [255, 0, 0],
        }]);
        apply(&a, m, 0, &value).unwrap();
        assert!(a.t.finished());
    }

    #[test]
    fn polling_rate_allows_a_restart_before_the_reply() {
        let a = atk(vec![
            (
                req(&[0x03, 0x96, 0x4e, 1]),
                vec![rep(&[0x03, 0x96, 0x4e, 1])],
            ),
            (
                req(&[0x03, 0x96, 0x46, 1]),
                vec![rep(&[0x03, 0x96, 0x46, 1])],
            ),
        ]);
        apply(&a, M, 0, &CapabilityValue::PollingRate(4000)).unwrap();
        assert!(matches!(
            apply(&atk(vec![]), M, 0, &CapabilityValue::PollingRate(500)).unwrap_err(),
            AtkError::Invalid
        ));
    }
}
