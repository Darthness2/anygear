//! Keyboards running QMK with VIA turned on: the keymap, layer by layer.
//!
//! VIA keyboards answer on a raw HID collection (usage page 0xFF60, usage 0x61) with 32-byte
//! reports. Every reply echoes the command byte; a command the firmware doesn't know comes back
//! with 0xFF in its place. AnyGear uses only these commands, from VIA's published protocol:
//!
//! | Command | What it does |
//! | --- | --- |
//! | 0x01 | protocol version (big-endian, from byte 1) |
//! | 0x02 0x02 | layout options: which of the board's layout choices are in use (u32 BE) |
//! | 0x04 layer row col | one key's keycode (big-endian, at byte 4) |
//! | 0x05 layer row col hi lo | sets one key's keycode |
//! | 0x11 | how many layers the keymap has |
//! | 0x12 offset_hi offset_lo size | reads up to 28 bytes of the keymap from byte 4 |
//! | 0x03 0x02 u32 | sets which layout choices are in use (only what VIA shows; the keys don't change) |
//! | 0x08 channel value | reads a lighting value, from byte 3 |
//! | 0x07 channel value data | sets a lighting value |
//! | 0x09 channel | saves a channel's lighting so it survives unplugging |
//!
//! Lighting channels are QMK's: 1 backlight (single colour: brightness, breathing on or off), 2
//! underglow (rgblight) and 3 per-key RGB (rgb_matrix), each with brightness (1), effect (2),
//! speed (3) and colour as hue and saturation (4), all 0 to 255. Lighting needs protocol 12;
//! which channels a keyboard has, and what its effects are called, come from VIA's own data
//! (`definitions/via/`).
//!
//! The keymap is stored layer by layer, row by row, two bytes per key. Each key AnyGear sets is
//! read back. Nothing here resets the keyboard, clears its memory, reaches the bootloader or
//! records macros, on purpose.
//!
//! Keycodes follow QMK's numbering. Firmware from before QMK 0.19 (VIA protocol 11 and older)
//! numbers everything past plain keys and modifier combinations differently, so on those
//! keyboards AnyGear offers only plain keys, media keys and shortcuts (see `keycodes`).

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, KeyCode, KeyLayer, KeyPos, LightEffect, LightZone};
use crate::clock::Instant;
use crate::transport::Transport;

/// The configuration collection. Reports carry no report ID (0).
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff60, 0x61, None)];

const FRAME: usize = 32;
const PROTOCOL: u8 = 0x01;
const GET_VALUE: u8 = 0x02;
const SET_VALUE: u8 = 0x03;
const LIGHT_SET: u8 = 0x07;
const LIGHT_GET: u8 = 0x08;
const LIGHT_SAVE: u8 = 0x09;
const BRIGHTNESS: u8 = 1;
const EFFECT: u8 = 2;
const SPEED: u8 = 3;
const COLOR: u8 = 4;
const BACKLIGHT: u8 = 1;
const LAYOUT_OPTIONS: u8 = 0x02;
const KEY_GET: u8 = 0x04;
const KEY_SET: u8 = 0x05;
const LAYER_COUNT: u8 = 0x11;
const KEYMAP: u8 = 0x12;
const KEYMAP_CHUNK: usize = 28;
const UNHANDLED: u8 = 0xff;
const REPLY_WAIT: Duration = Duration::from_millis(300);
/// Protocol 12 came with QMK 0.19's keycode numbering.
const CURRENT_CODES: u16 = 12;
/// AnyGear shows at most this many layers.
pub const MAX_LAYERS: u8 = 16;

#[derive(Debug)]
pub enum ViaError {
    Io(io::Error),
    NoReply,
    /// The firmware doesn't know the command.
    Unhandled,
    /// The keyboard answered, but reading back showed something else.
    NotKept,
    /// The keyboard went to another lighting effect than the one asked for.
    EffectMissing,
}

impl fmt::Display for ViaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ViaError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            ViaError::NoReply => write!(f, "the keyboard didn't answer"),
            ViaError::Unhandled => write!(
                f,
                "the keyboard's firmware doesn't support that (is VIA turned on in it?)"
            ),
            ViaError::NotKept => write!(f, "the keyboard didn't keep the change"),
            ViaError::EffectMissing => write!(
                f,
                "this keyboard's firmware doesn't have that effect, so it picked another"
            ),
        }
    }
}

impl From<io::Error> for ViaError {
    fn from(e: io::Error) -> Self {
        ViaError::Io(e)
    }
}

/// What the firmware says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// Numbers keycodes as QMK did before 0.19.
    pub legacy: bool,
    pub layers: u8,
}

fn be(r: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([r[i], r[i + 1]])
}

/// Whether `reply` answers `request`: the same command, and for key and keymap commands the
/// same key or offset.
fn answers(request: &[u8], reply: &[u8]) -> bool {
    let same = |i: usize| request.get(i).is_none_or(|b| reply[i] == *b);
    match request[0] {
        KEY_GET | KEY_SET => same(1) && same(2) && same(3),
        KEYMAP => same(1) && same(2),
        GET_VALUE | SET_VALUE => same(1),
        LIGHT_GET | LIGHT_SET | LIGHT_SAVE => same(1) && same(2),
        _ => true,
    }
}

pub struct Via<T: Transport> {
    t: T,
}

impl<T: Transport> Via<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    /// Sends one request and waits for its reply, asking once more if none comes.
    fn exchange(&self, payload: &[u8]) -> Result<[u8; FRAME], ViaError> {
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
                if reply.len() >= FRAME {
                    if reply[0] == payload[0] && answers(payload, &reply) {
                        let mut out = [0u8; FRAME];
                        out.copy_from_slice(&reply[..FRAME]);
                        return Ok(out);
                    }
                    if reply[0] == UNHANDLED && reply[1..payload.len()] == payload[1..] {
                        return Err(ViaError::Unhandled);
                    }
                }
                if left.is_zero() {
                    break;
                }
            }
        }
        Err(ViaError::NoReply)
    }

    pub fn protocol_version(&self) -> Result<u16, ViaError> {
        Ok(be(&self.exchange(&[PROTOCOL])?, 1))
    }

    pub fn layer_count(&self) -> Result<u8, ViaError> {
        Ok(self.exchange(&[LAYER_COUNT])?[1])
    }

    /// Which layout choices are in use, packed as VIA packs them; `None` if the firmware
    /// doesn't say.
    pub fn layout_options(&self) -> Result<Option<u32>, ViaError> {
        match self.exchange(&[GET_VALUE, LAYOUT_OPTIONS]) {
            Ok(r) => Ok(Some(u32::from_be_bytes([r[2], r[3], r[4], r[5]]))),
            Err(ViaError::Unhandled) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Sets which layout choices are in use, and reads it back.
    pub fn set_layout_options(&self, value: u32) -> Result<(), ViaError> {
        let [a, b, c, d] = value.to_be_bytes();
        self.exchange(&[SET_VALUE, LAYOUT_OPTIONS, a, b, c, d])?;
        if self.layout_options()? != Some(value) {
            return Err(ViaError::NotKept);
        }
        Ok(())
    }

    fn light_value(&self, channel: u8, id: u8) -> Result<[u8; FRAME], ViaError> {
        self.exchange(&[LIGHT_GET, channel, id])
    }

    fn set_light_value(&self, channel: u8, id: u8, data: &[u8]) -> Result<(), ViaError> {
        let mut payload = vec![LIGHT_SET, channel, id];
        payload.extend_from_slice(data);
        self.exchange(&payload)?;
        Ok(())
    }

    /// A lighting zone as it is, or `None` when the firmware doesn't have its channel.
    pub fn light(&self, z: &ZoneSpec) -> Result<Option<LightZone>, ViaError> {
        let brightness = match self.light_value(z.channel, BRIGHTNESS) {
            Ok(r) => r[3],
            Err(ViaError::Unhandled) => return Ok(None),
            Err(e) => return Err(e),
        };
        let effect = self.light_value(z.channel, EFFECT)?[3];
        let (speed, color) = if z.channel == BACKLIGHT {
            (0, [255, 255, 255])
        } else {
            let speed = self.light_value(z.channel, SPEED)?[3];
            let c = self.light_value(z.channel, COLOR)?;
            (speed, hs_to_rgb(c[3], c[4]))
        };
        Ok(Some(LightZone {
            id: z.zone.clone(),
            effect,
            effects: z.effects.clone(),
            brightness: to_percent(brightness),
            brightness_max: 100,
            speed,
            speed_max: if z.channel == BACKLIGHT { 0 } else { 255 },
            color,
            colorful: false,
        }))
    }

    /// Sets a zone's lighting, saves it, and checks the keyboard took the effect.
    pub fn set_light(
        &self,
        z: &ZoneSpec,
        effect: u8,
        brightness: u8,
        speed: u8,
        color: [u8; 3],
    ) -> Result<(), ViaError> {
        self.set_light_value(z.channel, EFFECT, &[effect])?;
        self.set_light_value(z.channel, BRIGHTNESS, &[from_percent(brightness)])?;
        if z.channel != BACKLIGHT {
            self.set_light_value(z.channel, SPEED, &[speed])?;
            let (h, s) = rgb_to_hs(color);
            self.set_light_value(z.channel, COLOR, &[h, s])?;
        }
        self.exchange(&[LIGHT_SAVE, z.channel, 0])?;
        if self.light_value(z.channel, EFFECT)?[3] != effect {
            return Err(ViaError::EffectMissing);
        }
        Ok(())
    }

    pub fn info(&self) -> Result<Info, ViaError> {
        let version = self.protocol_version()?;
        let layers = self.layer_count()?.min(MAX_LAYERS);
        Ok(Info {
            legacy: version < CURRENT_CODES,
            layers,
        })
    }

    /// Every key on a layer, row by row.
    pub fn keymap(&self, rows: u8, cols: u8, layer: u8) -> Result<Vec<u16>, ViaError> {
        let total = usize::from(rows) * usize::from(cols) * 2;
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

    pub fn keycode(&self, layer: u8, k: KeyPos) -> Result<u16, ViaError> {
        Ok(be(&self.exchange(&[KEY_GET, layer, k.row, k.col])?, 4))
    }

    /// Sets a key and reads it back.
    pub fn set_keycode(&self, layer: u8, k: KeyPos, code: u16) -> Result<(), ViaError> {
        let [hi, lo] = code.to_be_bytes();
        self.exchange(&[KEY_SET, layer, k.row, k.col, hi, lo])?;
        if self.keycode(layer, k)? != code {
            return Err(ViaError::NotKept);
        }
        Ok(())
    }
}

/// What people call a layer: the first is the base, the rest are numbered as QMK numbers them.
pub fn layer_name(layer: u8) -> String {
    if layer == 0 {
        "Base".into()
    } else {
        format!("Layer {layer}")
    }
}

/// The keymap on every layer, and lighting where the keyboard has it. `layout` holds the first
/// layer, to name keys by.
pub fn read_all<T: Transport>(
    via: &Via<T>,
    rows: u8,
    cols: u8,
    spec: &Spec,
) -> Result<Vec<CapabilityState>, ViaError> {
    let info = via.info()?;
    let layout_options = via.layout_options()?;
    let mut layers = Vec::new();
    for layer in 0..info.layers {
        let codes = via.keymap(rows, cols, layer)?;
        let keys = (0..rows)
            .flat_map(|row| (0..cols).map(move |col| (row, col)))
            .zip(codes)
            .map(|((row, col), code)| KeyCode { row, col, code })
            .collect();
        layers.push(KeyLayer {
            name: layer_name(layer),
            keys,
        });
    }
    let layout = layers.first().map(|l| l.keys.clone()).unwrap_or_default();
    let mut caps = vec![CapabilityState::KeyMap {
        layers,
        layout,
        layout_options,
    }];
    if !info.legacy {
        let mut zones = Vec::new();
        for z in &spec.zones {
            if let Some(zone) = via.light(z)? {
                zones.push(zone);
            }
        }
        if !zones.is_empty() {
            caps.push(CapabilityState::Lighting { zones });
        }
    }
    Ok(caps)
}

/// VIA's 0-255 brightness as AnyGear's 0-100.
fn to_percent(v: u8) -> u8 {
    ((u16::from(v) * 100 + 127) / 255) as u8
}

fn from_percent(p: u8) -> u8 {
    ((u16::from(p.min(100)) * 255 + 50) / 100) as u8
}

/// QMK's hue and saturation (0-255 each) as a colour at full brightness.
pub fn hs_to_rgb(h: u8, s: u8) -> [u8; 3] {
    let h = f32::from(h) / 256.0 * 6.0;
    let s = f32::from(s) / 255.0;
    let sector = h.floor();
    let f = h - sector;
    let (p, q, t) = (1.0 - s, 1.0 - s * f, 1.0 - s * (1.0 - f));
    let (r, g, b) = match sector as u8 {
        0 => (1.0, t, p),
        1 => (q, 1.0, p),
        2 => (p, 1.0, t),
        3 => (p, q, 1.0),
        4 => (t, p, 1.0),
        _ => (1.0, p, q),
    };
    let to = |c: f32| (c * 255.0).round() as u8;
    [to(r), to(g), to(b)]
}

/// A colour's hue and saturation as QMK keeps them; its brightness is the zone's own.
pub fn rgb_to_hs(c: [u8; 3]) -> (u8, u8) {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if max <= 0.0 || d <= 0.0 {
        return (0, 0);
    }
    let sector = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    let h = (sector / 6.0 * 256.0).round().rem_euclid(256.0) as u8;
    let s = (d / max * 255.0).round() as u8;
    (h, s)
}

/// What VIA's data says about one keyboard: its lighting zones and how many choices each of its
/// layout options has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spec {
    pub zones: Vec<ZoneSpec>,
    pub options: Vec<u8>,
}

/// A lighting zone: AnyGear's name for it, QMK's channel and the effects the keyboard names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneSpec {
    pub zone: String,
    pub channel: u8,
    pub effects: Vec<LightEffect>,
}

/// The underglow effects in VIA's built-in menu (QMK's rgblight modes, in order).
const UNDERGLOW_EFFECTS: &[&str] = &[
    "Off",
    "Solid color",
    "Breathing 1",
    "Breathing 2",
    "Breathing 3",
    "Breathing 4",
    "Rainbow mood 1",
    "Rainbow mood 2",
    "Rainbow mood 3",
    "Rainbow swirl 1",
    "Rainbow swirl 2",
    "Rainbow swirl 3",
    "Rainbow swirl 4",
    "Rainbow swirl 5",
    "Rainbow swirl 6",
    "Snake 1",
    "Snake 2",
    "Snake 3",
    "Snake 4",
    "Snake 5",
    "Snake 6",
    "Knight 1",
    "Knight 2",
    "Knight 3",
    "Christmas",
    "Gradient 1",
    "Gradient 2",
    "Gradient 3",
    "Gradient 4",
    "Gradient 5",
    "Gradient 6",
    "Gradient 7",
    "Gradient 8",
    "Gradient 9",
    "Gradient 10",
    "RGB test",
    "Alternating",
    "Twinkle 1",
    "Twinkle 2",
    "Twinkle 3",
    "Twinkle 4",
    "Twinkle 5",
    "Twinkle 6",
];
/// Underglow effects that don't use the colour.
const UNDERGLOW_OWN_COLORS: &[u8] = &[35];

/// The per-key RGB effects in VIA's built-in menu (QMK's rgb_matrix modes, in order).
const MATRIX_EFFECTS: &[&str] = &[
    "Off",
    "Solid color",
    "Alphas mods",
    "Gradient up/down",
    "Gradient left/right",
    "Breathing",
    "Band sat.",
    "Band val.",
    "Pinwheel sat.",
    "Pinwheel val.",
    "Spiral sat.",
    "Spiral val.",
    "Cycle all",
    "Cycle left/right",
    "Cycle up/down",
    "Rainbow moving chevron",
    "Cycle out/in",
    "Cycle out/in dual",
    "Cycle pinwheel",
    "Cycle spiral",
    "Dual beacon",
    "Rainbow beacon",
    "Rainbow pinwheels",
    "Raindrops",
    "Jellybean raindrops",
    "Hue breathing",
    "Hue pendulum",
    "Hue wave",
    "Pixel rain",
    "Pixel flow",
    "Pixel fractal",
    "Typing heatmap",
    "Digital rain",
    "Solid reactive simple",
    "Solid reactive",
    "Solid reactive wide",
    "Solid reactive multi wide",
    "Solid reactive cross",
    "Solid reactive multi cross",
    "Solid reactive nexus",
    "Solid reactive multi nexus",
    "Splash",
    "Multi splash",
    "Solid splash",
    "Solid multi splash",
];
/// Per-key effects that make their own colours.
const MATRIX_OWN_COLORS: &[u8] = &[24, 28, 29, 32];

fn effect(id: u8, name: &str, channel: u8, own_colors: &[u8]) -> LightEffect {
    let lit = id != 0 && channel != BACKLIGHT;
    LightEffect {
        id,
        name: name.to_string(),
        color: lit && !own_colors.contains(&id),
        speed: lit,
        colorful: false,
        per_key: false,
    }
}

/// The effect lists in `definitions/via/effects.tsv`, one per line: `value=name|...`.
pub fn effect_lists(text: &str) -> Vec<Vec<(u8, String)>> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            l.split('|')
                .filter_map(|pair| {
                    let (v, name) = pair.split_once('=')?;
                    Some((v.trim().parse().ok()?, name.trim().to_string()))
                })
                .collect()
        })
        .collect()
}

/// Lighting zones from a keyboard's line: `backlight`, `underglow=R`, `keys=M` or `keys=E<n>`
/// (list n of `lists`), comma-separated. `None` if anything is unknown.
pub fn parse_zones(text: &str, lists: &[Vec<(u8, String)>]) -> Option<Vec<ZoneSpec>> {
    let mut zones = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (zone, list) = part.split_once('=').unwrap_or((part, ""));
        let channel = match zone {
            "backlight" => 1,
            "underglow" => 2,
            "keys" => 3,
            _ => return None,
        };
        let effects: Vec<LightEffect> = match (channel, list) {
            (1, "") => vec![effect(0, "Steady", 1, &[]), effect(1, "Breathing", 1, &[])],
            (2, "R") => (0u8..)
                .zip(UNDERGLOW_EFFECTS)
                .map(|(i, n)| effect(i, n, 2, UNDERGLOW_OWN_COLORS))
                .collect(),
            (3, "M") => (0u8..)
                .zip(MATRIX_EFFECTS)
                .map(|(i, n)| effect(i, n, 3, MATRIX_OWN_COLORS))
                .collect(),
            (2 | 3, l) if l.starts_with('E') => lists
                .get(l[1..].parse::<usize>().ok()?)?
                .iter()
                .map(|(v, n)| effect(*v, n, channel, &[]))
                .collect(),
            _ => return None,
        };
        zones.push(ZoneSpec {
            zone: zone.to_string(),
            channel,
            effects,
        });
    }
    Some(zones)
}

impl Spec {
    /// Bits each layout option takes: as many as its choices need, at least one.
    fn option_bits(&self) -> Vec<u32> {
        self.options
            .iter()
            .map(|&n| {
                u32::from(n.max(2))
                    .next_power_of_two()
                    .trailing_zeros()
                    .max(1)
            })
            .collect()
    }

    /// Whether `value` picks an existing choice for every layout option, packed as VIA packs
    /// them (the last option in the lowest bits).
    pub fn options_ok(&self, value: u32) -> bool {
        let bits = self.option_bits();
        let total: u32 = bits.iter().sum();
        if self.options.is_empty() || total > 32 || (total < 32 && value >> total != 0) {
            return false;
        }
        let mut shift = 0;
        for (i, b) in bits.iter().enumerate().rev() {
            let choice = (value >> shift) & ((1u64 << b) - 1) as u32;
            if choice >= u32::from(self.options[i]) {
                return false;
            }
            shift += b;
        }
        true
    }

    pub fn zone(&self, id: &str) -> Option<&ZoneSpec> {
        self.zones.iter().find(|z| z.zone == id)
    }

    /// Whether the zone exists and names this effect.
    pub fn effect_ok(&self, zone: &str, effect: u8) -> bool {
        self.zone(zone)
            .is_some_and(|z| z.effects.iter().any(|e| e.id == effect))
    }
}

/// Sets keys on a layer, in order, each read back. Keys before a refused one have changed.
pub fn set_keys<T: Transport>(via: &Via<T>, layer: u8, keys: &[KeyCode]) -> Result<(), ViaError> {
    for k in keys {
        via.set_keycode(
            layer,
            KeyPos {
                row: k.row,
                col: k.col,
            },
            k.code,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn req(payload: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; FRAME + 1];
        r[1..=payload.len()].copy_from_slice(payload);
        r
    }

    fn rep(bytes: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; FRAME];
        r[..bytes.len()].copy_from_slice(bytes);
        r
    }

    fn via(script: Vec<(Vec<u8>, Vec<Vec<u8>>)>) -> Via<MockTransport> {
        Via::new(MockTransport::new(script))
    }

    #[test]
    fn reads_every_layer_and_the_layout_options() {
        // A 1×2 board with two layers: A and B on the base, transparent and MO(1) above.
        let v = via(vec![
            (req(&[0x01]), vec![rep(&[0x01, 0x00, 0x0c])]),
            (req(&[0x11]), vec![rep(&[0x11, 2])]),
            (req(&[0x02, 0x02]), vec![rep(&[0x02, 0x02, 0, 0, 0, 1])]),
            (
                req(&[0x12, 0, 0, 4]),
                vec![rep(&[0x12, 0, 0, 4, 0x00, 0x04, 0x00, 0x05])],
            ),
            (
                req(&[0x12, 0, 4, 4]),
                vec![rep(&[0x12, 0, 4, 4, 0x00, 0x01, 0x52, 0x21])],
            ),
        ]);
        let caps = read_all(&v, 1, 2, &Spec::default()).unwrap();
        let CapabilityState::KeyMap {
            layers,
            layout,
            layout_options,
        } = &caps[0]
        else {
            panic!("expected a keymap");
        };
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].name, "Base");
        assert_eq!(layers[1].name, "Layer 1");
        assert_eq!(layers[1].keys[1].code, 0x5221);
        assert_eq!(layout[0].code, 0x04);
        assert_eq!(*layout_options, Some(1));
    }

    #[test]
    fn tells_old_firmware_apart() {
        let v = via(vec![
            (req(&[0x01]), vec![rep(&[0x01, 0x00, 0x09])]),
            (req(&[0x11]), vec![rep(&[0x11, 40])]),
        ]);
        assert_eq!(
            v.info().unwrap(),
            Info {
                legacy: true,
                layers: MAX_LAYERS
            }
        );
    }

    #[test]
    fn firmware_without_layout_options_is_fine() {
        let v = via(vec![(req(&[0x02, 0x02]), vec![rep(&[0xff, 0x02])])]);
        assert_eq!(v.layout_options().unwrap(), None);
    }

    #[test]
    fn sets_a_key_and_reads_it_back() {
        let v = via(vec![
            (
                req(&[0x05, 1, 2, 3, 0x00, 0x68]),
                vec![rep(&[0x05, 1, 2, 3, 0x00, 0x68])],
            ),
            (
                req(&[0x04, 1, 2, 3]),
                vec![rep(&[0x04, 1, 2, 3, 0x00, 0x68])],
            ),
        ]);
        set_keys(
            &v,
            1,
            &[KeyCode {
                row: 2,
                col: 3,
                code: 0x68,
            }],
        )
        .unwrap();
    }

    #[test]
    fn reports_a_key_the_keyboard_did_not_keep() {
        let v = via(vec![
            (
                req(&[0x05, 0, 0, 0, 0x00, 0x68]),
                vec![rep(&[0x05, 0, 0, 0, 0x00, 0x68])],
            ),
            // A reply for another key first: never mistaken for this one.
            (
                req(&[0x04, 0, 0, 0]),
                vec![
                    rep(&[0x04, 0, 0, 1, 0x00, 0x68]),
                    rep(&[0x04, 0, 0, 0, 0x00, 0x29]),
                ],
            ),
        ]);
        let err = v
            .set_keycode(0, KeyPos { row: 0, col: 0 }, 0x68)
            .unwrap_err();
        assert!(matches!(err, ViaError::NotKept));
    }

    fn underglow() -> ZoneSpec {
        parse_zones("underglow=R", &[]).unwrap().remove(0)
    }

    #[test]
    fn reads_a_lighting_zone_as_percent_and_colour() {
        let v = via(vec![
            (req(&[0x08, 2, 1]), vec![rep(&[0x08, 2, 1, 255])]),
            (req(&[0x08, 2, 2]), vec![rep(&[0x08, 2, 2, 6])]),
            (req(&[0x08, 2, 3]), vec![rep(&[0x08, 2, 3, 128])]),
            // Hue 85 (green), full saturation.
            (req(&[0x08, 2, 4]), vec![rep(&[0x08, 2, 4, 85, 255])]),
        ]);
        let zone = v.light(&underglow()).unwrap().unwrap();
        assert_eq!(zone.id, "underglow");
        assert_eq!(zone.brightness, 100);
        assert_eq!(zone.effect, 6);
        assert_eq!(zone.effects[6].name, "Rainbow mood 1");
        assert_eq!(zone.speed, 128);
        assert_eq!(zone.color, [2, 255, 0]);
    }

    #[test]
    fn a_channel_the_firmware_lacks_is_left_out() {
        let v = via(vec![(req(&[0x08, 2, 1]), vec![rep(&[0xff, 2, 1])])]);
        assert_eq!(v.light(&underglow()).unwrap(), None);
    }

    #[test]
    fn sets_lighting_saves_it_and_checks_the_effect() {
        let v = via(vec![
            (req(&[0x07, 2, 2, 1]), vec![rep(&[0x07, 2, 2, 1])]),
            (req(&[0x07, 2, 1, 128]), vec![rep(&[0x07, 2, 1, 128])]),
            (req(&[0x07, 2, 3, 10]), vec![rep(&[0x07, 2, 3, 10])]),
            (req(&[0x07, 2, 4, 0, 255]), vec![rep(&[0x07, 2, 4, 0, 255])]),
            (req(&[0x09, 2, 0]), vec![rep(&[0x09, 2, 0])]),
            (req(&[0x08, 2, 2]), vec![rep(&[0x08, 2, 2, 1])]),
        ]);
        v.set_light(&underglow(), 1, 50, 10, [255, 0, 0]).unwrap();
    }

    #[test]
    fn an_effect_the_firmware_lacks_is_reported() {
        let v = via(vec![
            (req(&[0x07, 1, 2, 1]), vec![rep(&[0x07, 1, 2, 1])]),
            (req(&[0x07, 1, 1, 255]), vec![rep(&[0x07, 1, 1, 255])]),
            (req(&[0x09, 1, 0]), vec![rep(&[0x09, 1, 0])]),
            (req(&[0x08, 1, 2]), vec![rep(&[0x08, 1, 2, 0])]),
        ]);
        let backlight = parse_zones("backlight", &[]).unwrap().remove(0);
        let err = v.set_light(&backlight, 1, 100, 0, [0, 0, 0]).unwrap_err();
        assert!(matches!(err, ViaError::EffectMissing));
    }

    #[test]
    fn sets_layout_options_and_reads_them_back() {
        let v = via(vec![
            (
                req(&[0x03, 0x02, 0, 0, 0, 5]),
                vec![rep(&[0x03, 0x02, 0, 0, 0, 5])],
            ),
            (req(&[0x02, 0x02]), vec![rep(&[0x02, 0x02, 0, 0, 0, 5])]),
        ]);
        v.set_layout_options(5).unwrap();
    }

    #[test]
    fn colours_survive_the_trip_through_hue_and_saturation() {
        for c in [
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [255, 255, 255],
            [255, 128, 0],
        ] {
            let (h, s) = rgb_to_hs(c);
            let back = hs_to_rgb(h, s);
            for i in 0..3 {
                assert!(back[i].abs_diff(c[i]) <= 4, "{c:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn reads_custom_effect_lists() {
        let lists = effect_lists(
            "# a list
0=Off|1=Solid color|5=Breathing
",
        );
        let zones = parse_zones("keys=E0,backlight", &lists).unwrap();
        assert_eq!(zones[0].channel, 3);
        assert_eq!(zones[0].effects[2].id, 5);
        assert!(zones[0].effects[2].color && !zones[0].effects[0].color);
        assert_eq!(zones[1].channel, 1);
        assert!(parse_zones("keys=E1", &lists).is_none());
        assert!(parse_zones("logo", &lists).is_none());
    }
}
