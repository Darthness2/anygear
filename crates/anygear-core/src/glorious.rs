//! The wired Glorious Model O and Model O- (USB 258A:0036, which call themselves "Wired Gaming
//! Mouse"), on SinoWealth's mouse firmware.
//!
//! Two feature reports on usage page 0xFF00 of the mouse's second interface:
//!
//! - Report 5, 6 bytes with its ID: `[5, command, 0, 0, 0, 0]`, answered by the next GET_FEATURE
//!   of report 5 with the command echoed. `01` is the firmware version, four letters.
//! - Report 4, 520 bytes with its ID: the whole configuration, asked for with command `11` on
//!   report 5. There is no command for a single setting: a change writes the whole block back,
//!   with `11` at byte 1 and the length of its content minus 8 at byte 3, in one transfer.
//!
//! In the block, counted from the report ID: the sensor at 9; the polling rate in the low half of
//! 10 (bit 7: separate X and Y DPI); the number of DPI steps in the low half of 11 and the one in
//! use, from 1, in the high half; a bit for each step that is off at 12; the steps' DPI from 13
//! and their colours, three bytes each, from 29; the lighting effect at 53. Each effect has a
//! byte with its brightness (0 to 4, high half) and speed (1 to 3, low half). Colours are stored
//! red, blue, green. Every byte AnyGear doesn't set goes back as it was read.
//!
//! On Windows each collection is its own handle, three of them on page 0xFF00, and the two
//! reports sit on different ones, so AnyGear asks each until one gives the firmware version and
//! one gives the configuration. Only firmware `V103` is touched: SinoWealth's chips are in many
//! makers' mice, with other layouts. A read just after a write can still give the old block, or
//! zeros from 0x2C on, so a block without lighting data is refused and changes are read back a few
//! times; a change that didn't land is undone.
//!
//! Sources, facts only: libratbag's sinowealth driver (MIT), enkore/gloriousctl (EUPL-1.2),
//! steimerbyte/glorious-rs, hex-dump/perihub. Command `75` puts the mouse in firmware update mode
//! and is never sent; nor are the button, macro and profile commands. Not tried on a real mouse.

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue, LightEffect, LightZone};
use crate::clock;
use crate::device::DeviceInterface;
use crate::transport::Transport;

const COMMAND_REPORT: u8 = 5;
/// Report 5 without its ID.
const COMMAND_LEN: usize = 5;
const CONFIG_REPORT: u8 = 4;
/// Report 4 with its ID.
const CONFIG_LEN: usize = 520;
/// The part of report 4 a Model O fills, with the report ID.
const CONTENT: usize = 131;
/// What byte 3 must say when writing.
const WRITE_LENGTH: u8 = (CONTENT - 8) as u8;

const FIRMWARE: u8 = 0x01;
const CONFIG: u8 = 0x11;
const V103: [u8; 4] = *b"V103";
const PMW3360: u8 = 0x06;

const SETTLE: Duration = Duration::from_millis(50);
const RETRY: Duration = Duration::from_millis(100);
const TRIES: usize = 5;

const RATE: usize = 10;
const DPI_COUNT: usize = 11;
const DPI_OFF: usize = 12;
const DPI: usize = 13;
const DPI_COLOR: usize = 29;
const EFFECT: usize = 53;
const STATIC_COLOR: usize = 57;
const SLOTS: usize = 8;

pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 12000;
pub const DPI_STEP: u16 = 100;
/// The most steps AnyGear's page edits.
const MAX_STAGES: usize = 5;

const RATES: [(u8, u16); 4] = [(1, 125), (2, 250), (3, 500), (4, 1000)];

pub const BRIGHTNESS_MAX: u8 = 4;
/// Speeds are 1 to 3 in the mouse, 0 to 2 here.
pub const SPEED_MAX: u8 = 2;
pub const ZONE: &str = "combined";

struct Effect {
    id: u8,
    name: &'static str,
    /// Where its brightness and speed are.
    mode: usize,
    /// Where its colour is, for an effect that takes one.
    color: Option<usize>,
    speed: bool,
}

const OFF: u8 = 0;
/// A mouse without lights.
const NO_LIGHTS: u8 = 0xff;
const STATIC: u8 = 2;
#[rustfmt::skip]
const EFFECTS: [Effect; 7] = [
    Effect { id: 1, name: "Glorious", mode: 54, color: None, speed: true },
    Effect { id: STATIC, name: "Static", mode: 56, color: Some(STATIC_COLOR), speed: false },
    Effect { id: 10, name: "Breathing", mode: 125, color: Some(126), speed: true },
    Effect { id: 5, name: "Spectrum breathing", mode: 84, color: None, speed: true },
    Effect { id: 9, name: "Wave", mode: 124, color: None, speed: true },
    Effect { id: 4, name: "Tail", mode: 83, color: None, speed: true },
    Effect { id: 7, name: "Rave", mode: 116, color: None, speed: true },
];

#[derive(Debug)]
pub enum GloriousError {
    Io(io::Error),
    Garbled,
    /// Another firmware on the same USB ID.
    Firmware([u8; 4]),
    /// The change didn't land and the old settings are back.
    NotKept,
    /// The change didn't land and neither did the old settings.
    Lost,
    Invalid,
}

impl fmt::Display for GloriousError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GloriousError::Io(e) => write!(f, "couldn't talk to the mouse: {e}"),
            GloriousError::Garbled => write!(f, "the mouse's answer didn't make sense; if Glorious's app is open, close it and try again"),
            GloriousError::Firmware(v) => write!(
                f,
                "this mouse has firmware {}, which AnyGear doesn't know, so it leaves it alone; ask for it with Report a bug",
                v.iter().map(|b| char::from(*b)).map(|c| if c.is_ascii_graphic() { c } else { '?' }).collect::<String>()
            ),
            GloriousError::NotKept => write!(f, "the mouse didn't keep the change, so its settings are as they were"),
            GloriousError::Lost => write!(f, "the mouse didn't keep the change and may have lost some settings; check them on this page"),
            GloriousError::Invalid => write!(f, "that isn't a setting this mouse offers"),
        }
    }
}

impl From<io::Error> for GloriousError {
    fn from(e: io::Error) -> Self {
        GloriousError::Io(e)
    }
}

pub struct Glorious<T: Transport> {
    command: T,
    /// The configuration's own handle, where it isn't the command one (Windows).
    config: Option<T>,
}

fn ask<T: Transport>(t: &T, command: u8) -> io::Result<()> {
    t.send_feature(&[COMMAND_REPORT, command, 0, 0, 0, 0])
}

fn firmware<T: Transport>(t: &T) -> Result<[u8; 4], GloriousError> {
    ask(t, FIRMWARE)?;
    let reply = t.get_feature(COMMAND_REPORT, COMMAND_LEN)?;
    match reply[..] {
        [FIRMWARE, a, b, c, d, ..] => Ok([a, b, c, d]),
        _ => Err(GloriousError::Garbled),
    }
}

/// The configuration block with its report ID, padded to its full size.
fn fetch<T: Transport>(command: &T, config: &T) -> Result<Vec<u8>, GloriousError> {
    ask(command, CONFIG)?;
    let reply = config.get_feature(CONFIG_REPORT, CONFIG_LEN - 1)?;
    let mut block = vec![CONFIG_REPORT];
    block.extend(&reply);
    let sound = block.len() >= CONTENT
        && block[1] == CONFIG
        && block[9] == PMW3360
        // A half-ready answer is all zeros from 0x2C on.
        && block[EFFECT..CONTENT].iter().any(|b| *b != 0);
    if !sound {
        return Err(GloriousError::Garbled);
    }
    block.resize(CONFIG_LEN, 0);
    Ok(block)
}

/// Opens the mouse's vendor collections and finds the ones that answer. Sends the firmware
/// question, and on a known firmware the configuration question; both change nothing.
pub fn find<T, F>(interfaces: &[DeviceInterface], mut open: F) -> Result<Glorious<T>, GloriousError>
where
    T: Transport,
    F: FnMut(&DeviceInterface) -> io::Result<T>,
{
    let mut last = GloriousError::Io(io::Error::new(
        io::ErrorKind::NotFound,
        "no configuration interface; plug the mouse in with its cable",
    ));
    let mut command = None;
    let mut others = Vec::new();
    for interface in crate::aula::candidates(interfaces) {
        let t = match open(interface) {
            Ok(t) => t,
            Err(e) => {
                last = e.into();
                continue;
            }
        };
        if command.is_some() {
            others.push(t);
            continue;
        }
        match firmware(&t) {
            Ok(V103) => command = Some(t),
            Ok(other) => return Err(GloriousError::Firmware(other)),
            Err(e) => {
                last = e;
                others.push(t);
            }
        }
    }
    let Some(command) = command else {
        return Err(last);
    };
    // One handle for everything (Linux, macOS), or the configuration on one of the others.
    match fetch(&command, &command) {
        Ok(_) => {
            return Ok(Glorious {
                command,
                config: None,
            })
        }
        Err(e) => last = e,
    }
    for t in others {
        match fetch(&command, &t) {
            Ok(_) => {
                return Ok(Glorious {
                    command,
                    config: Some(t),
                })
            }
            Err(GloriousError::Io(_)) => {}
            Err(e) => last = e,
        }
    }
    Err(last)
}

impl<T: Transport> Glorious<T> {
    fn config_handle(&self) -> &T {
        self.config.as_ref().unwrap_or(&self.command)
    }

    fn block(&self) -> Result<Vec<u8>, GloriousError> {
        let mut tries = 0;
        loop {
            match fetch(&self.command, self.config_handle()) {
                Err(GloriousError::Garbled) if tries < 2 => tries += 1,
                other => return other,
            }
            clock::sleep(RETRY);
        }
    }

    /// Writes a block and waits for the mouse to give it back. `Ok(false)`: it never did.
    fn store(&self, block: &[u8]) -> Result<bool, GloriousError> {
        let mut report = block.to_vec();
        report[0] = CONFIG_REPORT;
        report[1] = CONFIG;
        report[3] = WRITE_LENGTH;
        self.config_handle().send_feature(&report)?;
        clock::sleep(SETTLE);
        for i in 0..TRIES {
            if i > 0 {
                clock::sleep(RETRY);
            }
            match fetch(&self.command, self.config_handle()) {
                Ok(now) if now[9..CONTENT - 1] == block[9..CONTENT - 1] => return Ok(true),
                Ok(_) | Err(GloriousError::Garbled) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(false)
    }
}

fn to_dpi(raw: u8) -> u16 {
    (u16::from(raw) + 1) * DPI_STEP
}

fn from_dpi(dpi: u16) -> Result<u8, GloriousError> {
    if !(DPI_MIN..=DPI_MAX).contains(&dpi) || !dpi.is_multiple_of(DPI_STEP) {
        return Err(GloriousError::Invalid);
    }
    Ok((dpi / DPI_STEP - 1) as u8)
}

/// The DPI slots that are on and which of them is in use, when the block agrees with itself and
/// X and Y share one DPI.
fn steps(block: &[u8]) -> Option<(Vec<usize>, usize)> {
    let on: Vec<usize> = (0..SLOTS)
        .filter(|i| block[DPI_OFF] & (1 << i) == 0)
        .collect();
    let (count, active) = (block[DPI_COUNT] & 0x0f, block[DPI_COUNT] >> 4);
    let sound = block[RATE] & 0x80 == 0
        && !on.is_empty()
        && on.len() == usize::from(count)
        && (1..=count).contains(&active);
    sound.then(|| (on, usize::from(active) - 1))
}

fn light(id: u8, name: &str, color: bool, speed: bool) -> LightEffect {
    LightEffect {
        id,
        name: name.into(),
        color,
        speed,
        colorful: false,
        per_key: false,
    }
}

fn zone(block: &[u8]) -> Option<LightZone> {
    let effect = block[EFFECT];
    if effect == NO_LIGHTS {
        return None;
    }
    let mut effects = vec![light(OFF, "Off", false, false)];
    effects.extend(
        EFFECTS
            .iter()
            .map(|e| light(e.id, e.name, e.color.is_some(), e.speed)),
    );
    let known = EFFECTS.iter().find(|e| e.id == effect);
    if known.is_none() && effect != OFF {
        // Shown so the page tells the truth; AnyGear doesn't offer it.
        effects.push(light(
            effect,
            "Another effect (set in Glorious's app)",
            false,
            false,
        ));
    }
    let (brightness, speed) = known.map_or((BRIGHTNESS_MAX, 1), |e| {
        (
            (block[e.mode] >> 4).min(BRIGHTNESS_MAX),
            (block[e.mode] & 0x0f).clamp(1, SPEED_MAX + 1) - 1,
        )
    });
    let c = known.and_then(|e| e.color).unwrap_or(STATIC_COLOR);
    Some(LightZone {
        id: ZONE.into(),
        effect,
        effects,
        brightness,
        brightness_max: BRIGHTNESS_MAX,
        speed,
        speed_max: SPEED_MAX,
        color: [block[c], block[c + 2], block[c + 1]],
        colorful: false,
    })
}

pub fn read_all<T: Transport>(mouse: &Glorious<T>) -> Result<Vec<CapabilityState>, GloriousError> {
    let block = mouse.block()?;
    let mut out = Vec::new();
    if let Some((on, active)) = steps(&block) {
        let stages: Vec<u16> = on.iter().map(|i| to_dpi(block[DPI + i])).collect();
        out.push(CapabilityState::Dpi {
            value: stages[active],
            choices: (1..=DPI_MAX / DPI_STEP).map(|n| n * DPI_STEP).collect(),
            changeable: true,
        });
        if stages.len() <= MAX_STAGES {
            out.push(CapabilityState::DpiStages {
                stages,
                default: active as u8,
                shift: 0,
                min: DPI_MIN,
                max: DPI_MAX,
                step: DPI_STEP,
                choices: Vec::new(),
                fixed: false,
            });
        }
    }
    if let Some((_, hz)) = RATES.iter().find(|(raw, _)| *raw == block[RATE] & 0x0f) {
        out.push(CapabilityState::PollingRate {
            hz: Some(*hz),
            choices: RATES.iter().map(|(_, hz)| *hz).collect(),
            changeable: true,
        });
    }
    if let Some(zone) = zone(&block) {
        out.push(CapabilityState::Lighting { zones: vec![zone] });
    }
    Ok(out)
}

/// The block with this change, every other byte kept.
fn changed(block: &[u8], value: &CapabilityValue) -> Result<Vec<u8>, GloriousError> {
    let mut b = block.to_vec();
    match value {
        CapabilityValue::Dpi(dpi) => {
            let (on, active) = steps(block).ok_or(GloriousError::Invalid)?;
            b[DPI + on[active]] = from_dpi(*dpi)?;
        }
        CapabilityValue::DpiStages {
            stages, default, ..
        } => {
            let (on, _) = steps(block).ok_or(GloriousError::Invalid)?;
            let n = stages.len();
            if !(1..=MAX_STAGES).contains(&n) || on.len() > MAX_STAGES || usize::from(*default) >= n
            {
                return Err(GloriousError::Invalid);
            }
            if n != on.len() {
                // The steps move to the first slots, each with its colour; the rest go off.
                let order = on
                    .iter()
                    .copied()
                    .chain((0..SLOTS).filter(|i| !on.contains(i)));
                for (to, from) in order.enumerate() {
                    b[DPI + to] = block[DPI + from];
                    let (to, from) = (DPI_COLOR + 3 * to, DPI_COLOR + 3 * from);
                    b[to..to + 3].copy_from_slice(&block[from..from + 3]);
                }
                b[DPI_OFF] = 0xffu8 << n;
            }
            let off = b[DPI_OFF];
            let on = (0..SLOTS).filter(|i| off & (1 << i) == 0);
            for (slot, dpi) in on.zip(stages) {
                b[DPI + slot] = from_dpi(*dpi)?;
            }
            b[DPI_COUNT] = (default + 1) << 4 | n as u8;
        }
        CapabilityValue::PollingRate(hz) => {
            let (raw, _) = RATES
                .iter()
                .find(|(_, r)| r == hz)
                .ok_or(GloriousError::Invalid)?;
            b[RATE] = b[RATE] & 0xf0 | raw;
        }
        CapabilityValue::Lighting {
            zone,
            effect,
            brightness,
            speed,
            color,
            ..
        } => {
            if zone != ZONE
                || block[EFFECT] == NO_LIGHTS
                || *brightness > BRIGHTNESS_MAX
                || *speed > SPEED_MAX
            {
                return Err(GloriousError::Invalid);
            }
            b[EFFECT] = *effect;
            if *effect != OFF {
                let e = EFFECTS
                    .iter()
                    .find(|e| e.id == *effect)
                    .ok_or(GloriousError::Invalid)?;
                let low = if e.speed { speed + 1 } else { b[e.mode] & 0x0f };
                b[e.mode] = brightness << 4 | low;
                if let Some(c) = e.color {
                    b[c..c + 3].copy_from_slice(&[color[0], color[2], color[1]]);
                }
            }
        }
        _ => return Err(GloriousError::Invalid),
    }
    Ok(b)
}

pub fn apply<T: Transport>(
    mouse: &Glorious<T>,
    value: &CapabilityValue,
) -> Result<(), GloriousError> {
    let before = mouse.block()?;
    let after = changed(&before, value)?;
    if after == before || mouse.store(&after)? {
        return Ok(());
    }
    if mouse.store(&before)? {
        Err(GloriousError::NotKept)
    } else {
        Err(GloriousError::Lost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A mouse that behaves as the sources describe, with the reports on the handles asked for.
    #[derive(Clone)]
    struct Mouse {
        state: Arc<Mutex<State>>,
        reports: &'static [u8],
    }

    struct State {
        firmware: [u8; 4],
        block: Vec<u8>,
        asked: u8,
        /// Reads that still give the old block after a write.
        stale: usize,
        old: Vec<u8>,
        /// Ignores this many writes.
        deaf: usize,
        writes: Vec<Vec<u8>>,
    }

    /// Four steps, 400 to 3200, the second in use; 1000 Hz; static red.
    fn block() -> Vec<u8> {
        let mut b = vec![0u8; CONFIG_LEN];
        b[0] = 4;
        b[1] = 0x11;
        b[8] = 0x64;
        b[9] = PMW3360;
        b[10] = 0x04;
        b[11] = 0x24;
        b[12] = 0xf0;
        b[13..19].copy_from_slice(&[3, 7, 15, 31, 63, 119]);
        for i in 0..SLOTS {
            b[DPI_COLOR + 3 * i] = i as u8 + 1;
        }
        b[53] = STATIC;
        b[54] = 0x42;
        b[56] = 0x40;
        b[57..60].copy_from_slice(&[255, 0, 0]);
        b[125] = 0x43;
        b[129] = 1;
        b
    }

    fn mouse(reports: &'static [u8]) -> Mouse {
        Mouse {
            state: Arc::new(Mutex::new(State {
                firmware: V103,
                block: block(),
                asked: 0,
                stale: 0,
                old: Vec::new(),
                deaf: 0,
                writes: Vec::new(),
            })),
            reports,
        }
    }

    impl Mouse {
        fn on(&self, reports: &'static [u8]) -> Mouse {
            Mouse {
                state: self.state.clone(),
                reports,
            }
        }
        fn whole(&self) -> Glorious<Mouse> {
            Glorious {
                command: self.clone(),
                config: None,
            }
        }
        fn now(&self) -> Vec<u8> {
            self.state.lock().unwrap().block.clone()
        }
    }

    impl Transport for Mouse {
        fn write(&self, _: &[u8]) -> io::Result<()> {
            panic!("only feature reports")
        }
        fn read(&self, _: Duration) -> io::Result<Option<Vec<u8>>> {
            panic!("only feature reports")
        }
        fn send_feature(&self, r: &[u8]) -> io::Result<()> {
            if !self.reports.contains(&r[0]) {
                return Err(io::Error::other("Incorrect function"));
            }
            let mut s = self.state.lock().unwrap();
            if r[0] == COMMAND_REPORT {
                assert_eq!(r.len(), 6);
                assert!([FIRMWARE, CONFIG].contains(&r[1]), "never {:02x}", r[1]);
                s.asked = r[1];
            } else {
                assert_eq!((r.len(), r[1], r[3]), (CONFIG_LEN, CONFIG, 123));
                s.writes.push(r.to_vec());
                if s.deaf > 0 {
                    s.deaf -= 1;
                    return Ok(());
                }
                s.old = s.block.clone();
                s.stale = 2;
                s.block = r.to_vec();
                s.block[3] = 0;
            }
            Ok(())
        }
        fn get_feature(&self, id: u8, len: usize) -> io::Result<Vec<u8>> {
            if !self.reports.contains(&id) {
                return Err(io::Error::other("Incorrect function"));
            }
            let mut s = self.state.lock().unwrap();
            if id == COMMAND_REPORT {
                let mut r = vec![s.asked];
                r.extend(s.firmware);
                return Ok(r);
            }
            assert_eq!((s.asked, len), (CONFIG, 519));
            if s.stale > 0 {
                s.stale -= 1;
                let mut old = s.old.clone();
                if s.stale == 0 {
                    old[0x2c..].fill(0);
                }
                return Ok(old[1..].to_vec());
            }
            Ok(s.block[1..].to_vec())
        }
    }

    fn collection(path: &str) -> DeviceInterface {
        DeviceInterface {
            usage_page: 0xff00,
            usage: 1,
            interface_number: 1,
            path: path.into(),
        }
    }

    #[test]
    fn finds_each_report_on_its_own_collection() {
        // Windows: the configuration, the DPI reports and the commands on three handles.
        let m = mouse(&[]);
        let found = find(&[collection("a"), collection("b"), collection("c")], |i| {
            Ok(m.on(match i.path.as_str() {
                "a" => &[4],
                "b" => &[7],
                _ => &[5],
            }))
        })
        .unwrap();
        assert!(found.config.is_some());
        assert_eq!(read_all(&found).unwrap().len(), 4);
        apply(&found, &CapabilityValue::PollingRate(500)).unwrap();
        assert_eq!(m.now()[RATE], 3);
    }

    #[test]
    fn uses_one_handle_where_there_is_one() {
        let m = mouse(&[4, 5, 7]);
        let found = find(&[collection("h"), collection("h")], |_| Ok(m.clone())).unwrap();
        assert!(found.config.is_none());
    }

    #[test]
    fn leaves_other_firmware_alone() {
        let m = mouse(&[4, 5]);
        m.state.lock().unwrap().firmware = *b"V102";
        let e = find(&[collection("h")], |_| Ok(m.clone())).err().unwrap();
        assert!(matches!(e, GloriousError::Firmware(_)));
        assert!(e.to_string().contains("V102"));
        assert_eq!(m.state.lock().unwrap().asked, FIRMWARE);
    }

    #[test]
    fn reads_everything() {
        let caps = read_all(&mouse(&[4, 5]).whole()).unwrap();
        assert!(
            matches!(&caps[0], CapabilityState::Dpi { value: 800, choices, .. } if choices.len() == 120)
        );
        assert!(
            matches!(&caps[1], CapabilityState::DpiStages { stages, default: 1, .. } if stages == &[400, 800, 1600, 3200])
        );
        assert!(matches!(
            &caps[2],
            CapabilityState::PollingRate { hz: Some(1000), .. }
        ));
        let CapabilityState::Lighting { zones } = &caps[3] else {
            panic!()
        };
        assert_eq!(
            (zones[0].effect, zones[0].brightness, zones[0].color),
            (STATIC, 4, [255, 0, 0])
        );
    }

    #[test]
    fn hides_what_it_cannot_be_sure_of() {
        let kinds = |f: fn(&mut Vec<u8>)| {
            let m = mouse(&[4, 5]);
            f(&mut m.state.lock().unwrap().block);
            read_all(&m.whole()).unwrap().len()
        };
        assert_eq!(kinds(|b| b[RATE] = 0x84), 2); // separate X and Y
        assert_eq!(kinds(|b| b[DPI_COUNT] = 0x23), 2); // the count and the slots disagree
        assert_eq!(kinds(|b| b[EFFECT] = NO_LIGHTS), 3);
        assert_eq!(
            kinds(|b| {
                b[DPI_COUNT] = 0x26;
                b[DPI_OFF] = 0xc0;
            }),
            3 // six steps: the DPI in use, not the list
        );
    }

    #[test]
    fn writes_only_the_bytes_of_the_change() {
        let m = mouse(&[4, 5]);
        apply(&m.whole(), &CapabilityValue::Dpi(1200)).unwrap();
        let mut want = block();
        want[DPI + 1] = 11;
        assert_eq!(m.now(), want);
        assert_eq!(m.state.lock().unwrap().writes.len(), 1);
        // The same value again writes nothing.
        apply(&m.whole(), &CapabilityValue::Dpi(1200)).unwrap();
        assert_eq!(m.state.lock().unwrap().writes.len(), 1);
    }

    #[test]
    fn sets_the_steps() {
        let stages = |stages: &[u16], default| CapabilityValue::DpiStages {
            stages: stages.to_vec(),
            default,
            shift: 0,
        };
        let b = changed(&block(), &stages(&[800, 1600], 0)).unwrap();
        assert_eq!((b[DPI_COUNT], b[DPI_OFF]), (0x12, 0xfc));
        assert_eq!(b[DPI..DPI + 2], [7, 15]);
        // Slots 1 and 3 on: with as many steps they stay where they are, with more they move to
        // the front with their colours.
        let mut gaps = block();
        gaps[DPI_COUNT] = 0x12;
        gaps[DPI_OFF] = 0xfa;
        let b = changed(&gaps, &stages(&[500, 900], 1)).unwrap();
        assert_eq!((b[DPI_COUNT], b[DPI_OFF]), (0x22, 0xfa));
        assert_eq!((b[DPI], b[DPI + 1], b[DPI + 2]), (4, 7, 8));
        let b = changed(&gaps, &stages(&[500, 900, 1000], 2)).unwrap();
        assert_eq!((b[DPI_COUNT], b[DPI_OFF]), (0x33, 0xf8));
        assert_eq!(b[DPI..DPI + 3], [4, 8, 9]);
        assert_eq!(
            (b[DPI_COLOR], b[DPI_COLOR + 3], b[DPI_COLOR + 6]),
            (1, 3, 2)
        );
        assert_eq!(b[EFFECT..], gaps[EFFECT..]);
        for bad in [
            stages(&[], 0),
            stages(&[800], 1),
            stages(&[850], 0),
            stages(&[12100], 0),
            stages(&[100; 6], 0),
        ] {
            assert!(changed(&block(), &bad).is_err());
        }
    }

    #[test]
    fn sets_the_lighting() {
        let set = |effect, brightness, speed| {
            changed(
                &block(),
                &CapabilityValue::Lighting {
                    zone: ZONE.into(),
                    effect,
                    brightness,
                    speed,
                    color: [1, 2, 3],
                    colorful: false,
                },
            )
        };
        let mut want = block();
        want[EFFECT] = 10;
        want[125..129].copy_from_slice(&[0x31, 1, 3, 2]);
        assert_eq!(set(10, 3, 0).unwrap(), want);
        let mut want = block();
        want[EFFECT] = OFF;
        assert_eq!(set(OFF, 3, 0).unwrap(), want);
        // Not offered: each light's own colour (dark on a Model O), no lights, unknown ones.
        for bad in [6, NO_LIGHTS, 11] {
            assert!(set(bad, 3, 0).is_err());
        }
        assert!(set(1, 5, 0).is_err());
        assert!(set(1, 4, 3).is_err());
    }

    #[test]
    fn undoes_a_change_that_did_not_land() {
        let m = mouse(&[4, 5]);
        m.state.lock().unwrap().deaf = 1;
        let e = apply(&m.whole(), &CapabilityValue::PollingRate(125));
        assert!(matches!(e, Err(GloriousError::NotKept)));
        assert_eq!(m.now()[9..], block()[9..]);
        assert_eq!(m.state.lock().unwrap().writes.len(), 2);
    }

    #[test]
    fn refuses_a_half_ready_block() {
        let m = mouse(&[4, 5]);
        m.state.lock().unwrap().block[0x2c..].fill(0);
        assert!(matches!(
            apply(&m.whole(), &CapabilityValue::PollingRate(125)),
            Err(GloriousError::Garbled)
        ));
        assert!(m.state.lock().unwrap().writes.is_empty());
    }
}
