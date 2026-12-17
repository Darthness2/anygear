//! Aula keyboards on Sinowealth's wired protocol (USB 258A:010C, the F75 and its relatives).
//!
//! Everything goes through feature report 6, 520 bytes with the report ID, on the vendor
//! collection of interface 1 (usage page 0xFF00, usage 1): `[6, command, target, 0, 1, 0, length
//! (2 bytes, little-endian), data]`. A command with bit 7 set asks for something: the keyboard
//! answers on the next GET_FEATURE of report 6 (about 20 ms later), echoing the header. A write
//! is the same command without bit 7, with the whole block; the keyboard needs about 70 ms after
//! it.
//!
//! The same USB ID is used by the F75, F87, F108 and H108 (and very likely other makers' boards
//! on the same chip), which keep their settings in different places. So before anything else
//! AnyGear asks the keyboard what it is (`82 01`), and only an F75 (`03 00 00 00 00 CD`) is
//! touched; anything else is left alone.
//!
//! Lighting: the 128-byte configuration block (`04`/`84`, ending `5A A5`) holds the effect at
//! byte 10 and, for each effect n from 1 to 18, its brightness (0-9) at 56 + 2n and its speed
//! (0-4, high nibble) and colour mode (low nibble: 7 every colour, 0 one colour) at 57 + 2n. The
//! 512-byte palette (`0A`/`8A`, `5A A5` at 506) holds seven colours per effect from 21n; the
//! first is the one the effect uses. Every other byte is kept as it was.
//!
//! Source, facts only: Dahuum/aula-studio (MIT), whose author read these blocks from a real
//! wired F75 and changed its brightness there; effect changes were seen working by one of its
//! users. The 2.4 GHz receiver (3554:FA09) can't change settings, so only the cable is
//! supported. No firmware, reset or macro commands, on purpose.
//!
//! On Windows each collection is its own handle, and interface 1 has three on page 0xFF00. The
//! first wired F75 tried with AnyGear (December 2026) refused report 6 on the one AnyGear opened
//! ("HidD_SetFeature: Incorrect function", what Windows says when a collection has no such
//! report), so AnyGear asks each vendor collection what the keyboard is and keeps the first that
//! answers.

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue, LightEffect, LightZone};
use crate::clock;
use crate::device::DeviceInterface;
use crate::transport::Transport;

pub const VENDOR: u16 = 0x258a;
/// The configuration collection.
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0xff00, 0x01, Some(REPORT))];

const REPORT: u8 = 6;
/// Report 6 without its ID.
const LEN: usize = 519;
const HEADER: usize = 8;

const READ_WAIT: Duration = Duration::from_millis(20);
const WRITE_WAIT: Duration = Duration::from_millis(70);

const IDENTITY: u8 = 0x82;
const CONFIG: u8 = 0x04;
const PALETTE: u8 = 0x0a;
const CONFIG_LEN: usize = 128;
const PALETTE_LEN: usize = 512;
const READ: u8 = 0x80;

/// What an F75 answers when asked what it is.
pub const F75: [u8; 6] = [0x03, 0x00, 0x00, 0x00, 0x00, 0xcd];

/// Effects by the keyboard's own number: name, takes a colour, takes a speed.
const EFFECTS: [(u8, &str, bool, bool); 18] = [
    (1, "Static", true, false),
    (2, "Breathing", true, true),
    (3, "Rainbow", false, true),
    (4, "Flash away", true, true),
    (5, "Raindrops", true, true),
    (6, "Colour wheel", true, true),
    (7, "Ripple", true, true),
    (8, "Stars", true, true),
    (9, "Fade", true, true),
    (10, "Snake", true, true),
    (11, "Neon", true, true),
    (12, "Reaction", true, true),
    (13, "Sine wave", true, true),
    (14, "Scanning", true, true),
    (15, "Windmill", false, true),
    (16, "Waterfall", false, true),
    (17, "Blossom", false, true),
    (18, "Storm", true, true),
];
const OFF: u8 = 0;
/// The keyboard's own per-key colours, set in Aula's app. AnyGear shows it but doesn't offer it.
const CUSTOM: u8 = 21;
pub const BRIGHTNESS_MAX: u8 = 9;
pub const SPEED_MAX: u8 = 4;

#[derive(Debug)]
pub enum AulaError {
    Io(io::Error),
    /// The answer wasn't for what was asked, or its block was damaged.
    Garbled,
    /// The keyboard said it is another model on the same chip.
    NotF75([u8; 6]),
    NotKept,
    Invalid,
}

impl fmt::Display for AulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AulaError::Io(e) => write!(f, "couldn't talk to the keyboard: {e}"),
            AulaError::Garbled => write!(f, "the keyboard's answer didn't make sense; if Aula's app is open, close it and try again"),
            AulaError::NotF75(id) => write!(
                f,
                "this keyboard uses the F75's chip but says it is another model ({}), so AnyGear leaves it alone; ask for it with Report a bug",
                id.iter().map(|b| format!("{b:02x}")).collect::<String>()
            ),
            AulaError::NotKept => write!(f, "the keyboard didn't keep the change"),
            AulaError::Invalid => write!(f, "that isn't a setting this keyboard offers"),
        }
    }
}

impl From<io::Error> for AulaError {
    fn from(e: io::Error) -> Self {
        AulaError::Io(e)
    }
}

fn header(command: u8, len: usize) -> [u8; HEADER] {
    let len = (len as u16).to_le_bytes();
    [REPORT, command, 0, 0, 1, 0, len[0], len[1]]
}

pub struct Aula<T: Transport> {
    t: T,
}

impl<T: Transport> Aula<T> {
    pub fn new(t: T) -> Self {
        Self { t }
    }

    /// Asks for a block and returns its `len` bytes.
    fn read(&self, command: u8, len: usize) -> Result<Vec<u8>, AulaError> {
        let ask = header(command | READ, len);
        let mut report = vec![0u8; LEN + 1];
        report[..HEADER].copy_from_slice(&ask);
        self.t.send_feature(&report)?;
        clock::sleep(READ_WAIT);
        let reply = self.t.get_feature(REPORT, LEN)?;
        // The reply comes without its report ID: the command first.
        let echoed = reply.len() >= HEADER - 1 + len
            && (reply[0] == command | READ || reply[0] == command)
            && reply[1..HEADER - 1] == ask[2..];
        if !echoed {
            return Err(AulaError::Garbled);
        }
        Ok(reply[HEADER - 1..HEADER - 1 + len].to_vec())
    }

    fn write(&self, command: u8, block: &[u8]) -> Result<(), AulaError> {
        let mut report = vec![0u8; LEN + 1];
        report[..HEADER].copy_from_slice(&header(command, block.len()));
        report[HEADER..HEADER + block.len()].copy_from_slice(block);
        self.t.send_feature(&report)?;
        clock::sleep(WRITE_WAIT);
        Ok(())
    }

    /// What the keyboard says it is.
    pub fn identity(&self) -> Result<[u8; 6], AulaError> {
        let ask = [REPORT, IDENTITY, 0x01, 0, 1, 0, 6, 0];
        let mut report = vec![0u8; LEN + 1];
        report[..HEADER].copy_from_slice(&ask);
        self.t.send_feature(&report)?;
        clock::sleep(READ_WAIT);
        let reply = self.t.get_feature(REPORT, LEN)?;
        if reply.len() < HEADER - 1 + 6 || reply[..HEADER - 1] != ask[1..] {
            return Err(AulaError::Garbled);
        }
        let mut id = [0u8; 6];
        id.copy_from_slice(&reply[HEADER - 1..HEADER - 1 + 6]);
        Ok(id)
    }

    /// Fails unless the keyboard says it is an F75.
    pub fn check_f75(&self) -> Result<(), AulaError> {
        match self.identity()? {
            F75 => Ok(()),
            other => Err(AulaError::NotF75(other)),
        }
    }

    fn config(&self) -> Result<Vec<u8>, AulaError> {
        let block = self.read(CONFIG, CONFIG_LEN)?;
        if block[CONFIG_LEN - 2..] != [0x5a, 0xa5] {
            return Err(AulaError::Garbled);
        }
        Ok(block)
    }

    fn palette(&self) -> Result<Vec<u8>, AulaError> {
        let block = self.read(PALETTE, PALETTE_LEN)?;
        if block[506..508] != [0x5a, 0xa5] {
            return Err(AulaError::Garbled);
        }
        Ok(block)
    }
}

/// The keyboard's vendor collections, the documented one (interface 1, usage 1) first, each OS
/// handle once.
pub fn candidates(interfaces: &[DeviceInterface]) -> Vec<&DeviceInterface> {
    let mut out: Vec<&DeviceInterface> = interfaces
        .iter()
        .filter(|i| i.usage_page == COLLECTION[0].0)
        .collect();
    out.sort_by_key(|i| (i.interface_number != 1, i.usage != COLLECTION[0].1));
    let mut seen: Vec<&str> = Vec::new();
    out.retain(|i| {
        let fresh = !seen.contains(&i.path.as_str());
        seen.push(&i.path);
        fresh
    });
    out
}

/// Opens each candidate collection in turn and keeps the first where the keyboard says what it
/// is (whatever model it says). Only the identity question is sent, which changes nothing.
pub fn find<T, F>(interfaces: &[DeviceInterface], mut open: F) -> Result<Aula<T>, AulaError>
where
    T: Transport,
    F: FnMut(&DeviceInterface) -> io::Result<T>,
{
    let mut last = AulaError::Io(io::Error::new(
        io::ErrorKind::NotFound,
        "no configuration interface; plug the keyboard in with its cable",
    ));
    for interface in candidates(interfaces) {
        let kb = match open(interface) {
            Ok(t) => Aula::new(t),
            Err(e) => {
                last = AulaError::Io(e);
                continue;
            }
        };
        match kb.identity() {
            Ok(_) => return Ok(kb),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn effect_list() -> Vec<LightEffect> {
    let mut out = vec![LightEffect {
        id: OFF,
        name: "Off".into(),
        color: false,
        speed: false,
        colorful: false,
        per_key: false,
    }];
    out.extend(EFFECTS.iter().map(|(id, name, color, speed)| LightEffect {
        id: *id,
        name: (*name).into(),
        color: *color,
        speed: *speed,
        colorful: *color,
        per_key: false,
    }));
    out
}

fn known(effect: u8) -> Option<&'static (u8, &'static str, bool, bool)> {
    EFFECTS.iter().find(|(id, ..)| *id == effect)
}

/// The lighting as the two blocks hold it.
fn zone(config: &[u8], palette: &[u8]) -> LightZone {
    let effect = config[10];
    let mut effects = effect_list();
    if effect == CUSTOM {
        // Shown so the page tells the truth; AnyGear doesn't offer it.
        effects.push(LightEffect {
            id: CUSTOM,
            name: "Custom (set in Aula's app)".into(),
            color: false,
            speed: false,
            colorful: false,
            per_key: false,
        });
    }
    let (brightness, speed, colorful, color) = match known(effect) {
        Some(_) => {
            let at = 56 + 2 * usize::from(effect);
            let c = 21 * usize::from(effect);
            (
                config[at].min(BRIGHTNESS_MAX),
                (config[at + 1] >> 4).min(SPEED_MAX),
                config[at + 1] & 0x0f == 7,
                [palette[c], palette[c + 1], palette[c + 2]],
            )
        }
        None => (BRIGHTNESS_MAX, 0, false, [255, 255, 255]),
    };
    LightZone {
        id: "keys".into(),
        effect,
        effects,
        brightness,
        brightness_max: BRIGHTNESS_MAX,
        speed,
        speed_max: SPEED_MAX,
        color,
        colorful,
    }
}

pub fn read_all<T: Transport>(kb: &Aula<T>) -> Result<Vec<CapabilityState>, AulaError> {
    kb.check_f75()?;
    let config = kb.config()?;
    let palette = kb.palette()?;
    Ok(vec![CapabilityState::Lighting {
        zones: vec![zone(&config, &palette)],
    }])
}

/// The blocks with this lighting, every byte AnyGear doesn't set kept.
fn with_lighting(
    config: &[u8],
    palette: &[u8],
    effect: u8,
    brightness: u8,
    speed: u8,
    color: [u8; 3],
    colorful: bool,
) -> Result<(Vec<u8>, Vec<u8>), AulaError> {
    let mut config = config.to_vec();
    let mut palette = palette.to_vec();
    if effect == OFF {
        config[9] = 0;
        config[10] = OFF;
        return Ok((config, palette));
    }
    let &(_, _, takes_color, takes_speed) = known(effect).ok_or(AulaError::Invalid)?;
    if brightness > BRIGHTNESS_MAX || speed > SPEED_MAX {
        return Err(AulaError::Invalid);
    }
    let at = 56 + 2 * usize::from(effect);
    config[9] = 0;
    config[10] = effect;
    config[at] = brightness;
    let speed = if takes_speed {
        speed << 4
    } else {
        config[at + 1] & 0xf0
    };
    let mode = if takes_color {
        if colorful {
            7
        } else {
            0
        }
    } else {
        config[at + 1] & 0x0f
    };
    config[at + 1] = speed | mode;
    if takes_color {
        let c = 21 * usize::from(effect);
        palette[c..c + 3].copy_from_slice(&color);
    }
    Ok((config, palette))
}

pub fn apply<T: Transport>(kb: &Aula<T>, value: &CapabilityValue) -> Result<(), AulaError> {
    let CapabilityValue::Lighting {
        zone: z,
        effect,
        brightness,
        speed,
        color,
        colorful,
    } = value
    else {
        return Err(AulaError::Invalid);
    };
    if z != "keys" {
        return Err(AulaError::Invalid);
    }
    kb.check_f75()?;
    let config = kb.config()?;
    let palette = kb.palette()?;
    let (new_config, new_palette) = with_lighting(
        &config,
        &palette,
        *effect,
        *brightness,
        *speed,
        *color,
        *colorful,
    )?;
    // The palette first, then the configuration, as Aula's app does: the configuration is what
    // makes the keyboard take the new lighting.
    if new_palette != palette {
        kb.write(PALETTE, &new_palette)?;
    }
    kb.write(CONFIG, &new_config)?;
    if kb.config()? != new_config || (new_palette != palette && kb.palette()? != new_palette) {
        return Err(AulaError::NotKept);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    fn request(head: [u8; 8], block: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; LEN + 1];
        r[..8].copy_from_slice(&head);
        r[8..8 + block.len()].copy_from_slice(block);
        r
    }

    /// What GET_FEATURE hands back: the reply without its report ID.
    fn answer(head: [u8; 8], block: &[u8]) -> Vec<u8> {
        request(head, block)[1..].to_vec()
    }

    fn config() -> Vec<u8> {
        let mut c = vec![0u8; CONFIG_LEN];
        c[10] = 2;
        for e in 0..=21 {
            c[56 + 2 * e] = 5;
            c[57 + 2 * e] = 0x27;
        }
        c[24] = 4;
        c[126] = 0x5a;
        c[127] = 0xa5;
        c
    }

    fn palette() -> Vec<u8> {
        let mut p = vec![0u8; PALETTE_LEN];
        p[42..45].copy_from_slice(&[255, 0, 0]);
        p[506] = 0x5a;
        p[507] = 0xa5;
        p
    }

    const ASK_ID: [u8; 8] = [6, 0x82, 1, 0, 1, 0, 6, 0];
    const ASK_CONFIG: [u8; 8] = [6, 0x84, 0, 0, 1, 0, 0x80, 0];
    const ASK_PALETTE: [u8; 8] = [6, 0x8a, 0, 0, 1, 0, 0, 2];

    fn reads(id: [u8; 6], config: &[u8], palette: &[u8]) -> Vec<(Vec<u8>, Vec<Vec<u8>>)> {
        vec![
            (request(ASK_ID, &[]), vec![answer(ASK_ID, &id)]),
            (request(ASK_CONFIG, &[]), vec![answer(ASK_CONFIG, config)]),
            (
                request(ASK_PALETTE, &[]),
                vec![answer(ASK_PALETTE, palette)],
            ),
        ]
    }

    fn collection(usage: u16, path: &str) -> DeviceInterface {
        DeviceInterface {
            usage_page: 0xff00,
            usage,
            interface_number: 1,
            path: path.into(),
        }
    }

    #[test]
    fn tries_the_next_vendor_collection_when_one_refuses() {
        // Windows: three vendor collections on interface 1; only the third carries report 6.
        let interfaces = vec![
            DeviceInterface {
                usage_page: 0x0001,
                usage: 6,
                interface_number: 0,
                path: "kbd".into(),
            },
            collection(2, "col06"),
            collection(1, "col05"),
            collection(3, "col07"),
        ];
        let mut tried = Vec::new();
        let kb = find(&interfaces, |i| {
            tried.push(i.path.clone());
            Ok(if i.path == "col07" {
                // Asked what it is once to pick the collection, then again before reading.
                let mut script = vec![(request(ASK_ID, &[]), vec![answer(ASK_ID, &F75)])];
                script.extend(reads(F75, &config(), &palette()));
                MockTransport::new(script)
            } else {
                MockTransport::new(Vec::new())
            })
        })
        .expect("found");
        assert_eq!(tried, ["col05", "col06", "col07"]);
        assert_eq!(read_all(&kb).unwrap().len(), 1);
    }

    #[test]
    fn opens_a_shared_handle_once() {
        // Linux and macOS: one handle carries every collection.
        let interfaces = vec![collection(1, "hidraw3"), collection(2, "hidraw3")];
        assert_eq!(candidates(&interfaces).len(), 1);
    }

    #[test]
    fn says_why_when_no_collection_answers() {
        let interfaces = vec![collection(1, "a"), collection(2, "b")];
        let err = find(&interfaces, |_| Ok(MockTransport::new(Vec::new())))
            .err()
            .unwrap();
        assert!(matches!(err, AulaError::Io(_)));
    }

    #[test]
    fn reads_the_lighting() {
        let kb = Aula::new(MockTransport::new(reads(F75, &config(), &palette())));
        let caps = read_all(&kb).unwrap();
        let CapabilityState::Lighting { zones } = &caps[0] else {
            panic!()
        };
        let z = &zones[0];
        assert_eq!(
            (z.effect, z.brightness, z.speed, z.colorful),
            (2, 5, 2, true)
        );
        assert_eq!(z.color, [255, 0, 0]);
        assert_eq!(z.effects.len(), 19);
    }

    #[test]
    fn leaves_other_models_alone() {
        let other = [0x03, 0, 0, 0, 0, 0xce];
        let kb = Aula::new(MockTransport::new(vec![(
            request(ASK_ID, &[]),
            vec![answer(ASK_ID, &other)],
        )]));
        assert!(matches!(read_all(&kb), Err(AulaError::NotF75(_))));
        assert!(kb.t.finished());
    }

    #[test]
    fn sets_an_effect_keeping_every_other_byte() {
        let (c, p) = with_lighting(&config(), &palette(), 4, 7, 3, [0, 0, 255], false).unwrap();
        let mut want = config();
        want[10] = 4;
        want[64] = 7;
        want[65] = 0x30;
        assert_eq!(c, want);
        assert_eq!(&p[84..87], &[0, 0, 255]);
        assert_eq!(p[..84], palette()[..84]);
        // An effect without a colour keeps its colour mode and the palette.
        let (c, p) = with_lighting(&config(), &palette(), 3, 9, 1, [1, 2, 3], false).unwrap();
        assert_eq!((c[62], c[63]), (9, 0x17));
        assert_eq!(p, palette());
        // Static keeps its speed.
        let (c, _) = with_lighting(&config(), &palette(), 1, 2, 4, [1, 2, 3], true).unwrap();
        assert_eq!(c[59], 0x27);
        assert!(with_lighting(&config(), &palette(), 19, 2, 1, [0; 3], false).is_err());
        assert!(with_lighting(&config(), &palette(), 2, 10, 1, [0; 3], false).is_err());
    }

    #[test]
    fn writes_palette_then_config_and_reads_back() {
        let (c, p) = with_lighting(&config(), &palette(), 2, 5, 2, [0, 255, 0], false).unwrap();
        let mut script = reads(F75, &config(), &palette());
        script.push((request([6, 0x0a, 0, 0, 1, 0, 0, 2], &p), vec![]));
        script.push((request([6, 0x04, 0, 0, 1, 0, 0x80, 0], &c), vec![]));
        script.push((request(ASK_CONFIG, &[]), vec![answer(ASK_CONFIG, &c)]));
        script.push((request(ASK_PALETTE, &[]), vec![answer(ASK_PALETTE, &p)]));
        let kb = Aula::new(MockTransport::new(script));
        apply(
            &kb,
            &CapabilityValue::Lighting {
                zone: "keys".into(),
                effect: 2,
                brightness: 5,
                speed: 2,
                color: [0, 255, 0],
                colorful: false,
            },
        )
        .unwrap();
        assert!(kb.t.finished());
    }

    #[test]
    fn refuses_a_damaged_block() {
        let mut bad = config();
        bad[127] = 0;
        let kb = Aula::new(MockTransport::new(reads(F75, &bad, &palette())));
        assert!(matches!(read_all(&kb), Err(AulaError::Garbled)));
    }
}
