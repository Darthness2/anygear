//! MOZA wheel bases, with the pedals and steering wheel plugged into them.
//!
//! The base is a game controller over HID, but takes its settings on a serial port of the same
//! USB device (115200 baud). A message is `7E, length of the setting and value, group, device,
//! setting, value (big-endian), checksum`, the checksum being 13 plus every byte before it. A 7E
//! after the length is sent twice, both counted in the checksum. Each setting has a group that
//! reads it and one that writes it; the answer carries the group with bit 7 set and the device's
//! halves swapped (0x13 answers as 0x31). A read still carries a value's worth of zeros.
//!
//! | Device | Read, write | Settings |
//! | --- | --- | --- |
//! | 0x13 base | 28, 29 | rotation (1 and 17, half the degrees), force strength (2, percent times 10), `TUNING`, force curve (22 05 to 22 09) |
//! | 0x12 main | 1F, 1F | interpolation and the game effects' strengths, read and written under different numbers |
//! | 0x19 pedals | 23, 24 | direction, start and end (percent) of throttle 1-3, brake 4-6, clutch 7-9 |
//! | 0x17 or 0x15 wheel | 40, 3F | rev lights: mode 1C 00, brightness 1B 00 FF, colours 1F 00 FF n |
//! | 0x13 ES wheel | 40, 3F | rev lights: mode 4, shift points 2, brightness 14 00, colours 15 00 n |
//!
//! Two messages are actions, not settings: group 2A setting 1 makes where the wheel is now the
//! centre, and group 1 setting 2 to the main device restarts the base.
//!
//! Sources, facts only: Lawstorant/boxflat (GPL-3.0) and giantorth/AZOM (GPL-3.0), which
//! checked most of these against MOZA Pit House. AnyGear sends nothing else: no motor
//! calibration, firmware or display commands. The port is opened for each request and closed
//! again; on Windows only one program can have it, so MOZA Pit House must be closed. Websites
//! can't reach it. Mete's friend's R5 took the range and strength; the rest hasn't been tried on
//! a real base.

use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read, Write};
use std::time::Duration;

use crate::capability::{
    CapabilityState, CapabilityValue, PedalRange, RimLights, RimMode, TuningSetting,
};
use crate::clock::Instant;

const START: u8 = 0x7e;
const MAIN: u8 = 0x12;
const BASE: u8 = 0x13;
const PEDALS: u8 = 0x19;
/// Where a steering wheel answers; an ES wheel is part of the base and answers there instead.
const WHEELS: [u8; 2] = [0x17, 0x15];

const LIMIT: u8 = 1;
const STRENGTH: u8 = 2;
const MAX_ANGLE: u8 = 23;
const CURVE: u8 = 0x22;

/// How long the base gets to answer; it may be telling other things meanwhile.
const PATIENCE: Duration = Duration::from_millis(400);
const ATTEMPTS: usize = 3;
/// How many questions are sent before waiting for their answers.
const AT_ONCE: usize = 8;
/// How long something that didn't answer is left alone, and the wheel's lights aren't read again.
const LEAVE_ALONE: Duration = Duration::from_secs(30);

pub const MIN_RANGE: u16 = 90;
pub const MAX_RANGE: u16 = 2700;

/// How a setting's value is kept in the base.
#[derive(Clone, Copy)]
enum Scale {
    Same,
    Tenths,
    /// A percentage kept as 0 to 255.
    Byte,
    /// Off is 0, on is this.
    Switch(u16),
    /// Soft 50, middle 75, hard 100 percent. Older versions of Pit House wrote 56 and 78.
    Firmness,
}

impl Scale {
    fn raw(self, value: u16) -> u16 {
        match self {
            Scale::Same => value,
            Scale::Tenths => value * 10,
            Scale::Byte => (value * 51 + 10) / 20,
            Scale::Switch(on) => value.min(1) * on,
            Scale::Firmness => 50 + value * 25,
        }
    }
    fn value(self, raw: u16) -> u16 {
        match self {
            Scale::Same => raw,
            Scale::Tenths => raw.saturating_add(5) / 10,
            Scale::Byte => (raw.min(255) * 20 + 25) / 51,
            Scale::Switch(_) => u16::from(raw != 0),
            Scale::Firmness => match raw {
                0..=65 => 0,
                66..=88 => 1,
                _ => 2,
            },
        }
    }
}

/// One of the base's own settings: what it is called here, where it is, and what it may be.
struct Tuning {
    id: &'static str,
    device: u8,
    get: &'static [u8],
    set: &'static [u8],
    min: u16,
    max: u16,
    step: u16,
    scale: Scale,
}

const fn base(
    id: &'static str,
    at: &'static [u8],
    [min, max, step]: [u16; 3],
    scale: Scale,
) -> Tuning {
    Tuning {
        id,
        device: BASE,
        get: at,
        set: at,
        min,
        max,
        step,
        scale,
    }
}

const fn main(
    id: &'static str,
    get: &'static [u8],
    set: &'static [u8],
    [min, max, step]: [u16; 3],
    scale: Scale,
) -> Tuning {
    Tuning {
        id,
        device: MAIN,
        get,
        set,
        min,
        max,
        step,
        scale,
    }
}

/// The settings on Pit House's wheelbase page, in its units and with its limits.
const TUNING: &[Tuning] = &[
    base("torque_limit", &[18], [50, 100, 1], Scale::Same),
    base("ffb_reverse", &[24], [0, 1, 1], Scale::Switch(1)),
    main("interpolation", &[0x4d], &[0x4c], [0, 10, 1], Scale::Tenths),
    base("max_speed", &[10], [0, 200, 1], Scale::Tenths),
    base("hands_off", &[13], [0, 1, 1], Scale::Switch(1)),
    base("rim_inertia", &[19], [100, 4000, 50], Scale::Same),
    base("full_power", &[30], [0, 1, 1], Scale::Switch(1)),
    base("soft_limit", &[27], [0, 2, 1], Scale::Firmness),
    base("soft_limit_game", &[28], [0, 1, 1], Scale::Switch(20)),
    base("damping", &[7], [0, 100, 1], Scale::Tenths),
    base("friction", &[8], [0, 100, 1], Scale::Tenths),
    base("inertia", &[4], [100, 500, 10], Scale::Tenths),
    base("spring", &[9], [0, 100, 1], Scale::Tenths),
    base("speed_damping", &[25], [0, 100, 1], Scale::Same),
    base("speed_damping_from", &[26], [0, 400, 10], Scale::Same),
    main(
        "game_spring",
        &[0x4f, 8],
        &[0x4e, 8],
        [0, 100, 1],
        Scale::Byte,
    ),
    main(
        "game_damping",
        &[0x4f, 9],
        &[0x4e, 9],
        [0, 100, 1],
        Scale::Byte,
    ),
    main(
        "game_inertia",
        &[0x4f, 10],
        &[0x4e, 10],
        [0, 100, 1],
        Scale::Byte,
    ),
    main(
        "game_friction",
        &[0x4f, 11],
        &[0x4e, 11],
        [0, 100, 1],
        Scale::Byte,
    ),
];

impl Tuning {
    fn setting(&self) -> Setting {
        let (read, write, width) = match self.device {
            MAIN => (0x1f, 0x1f, 1),
            _ => (0x28, 0x29, 2),
        };
        Setting {
            read,
            write,
            device: self.device,
            get: self.get.to_vec(),
            set: self.set.to_vec(),
            width,
        }
    }
}

/// Whether the base has a setting of this name that may take this value.
pub fn tuning_ok(id: &str, value: u16) -> bool {
    TUNING
        .iter()
        .any(|t| t.id == id && (t.min..=t.max).contains(&value))
}

/// Each pedal as definitions name it, with where its direction is; its start and end follow.
const PEDAL_AT: [(&str, u8); 3] = [("Clutch", 7), ("Brake", 4), ("Gas", 1)];

#[derive(Debug)]
pub enum MozaError {
    Io(io::Error),
    /// The port couldn't be opened, most likely because another program has it.
    Busy,
    NoPort,
    Silent,
    /// The base answers, but not the part the setting is in.
    Missing(&'static str),
    NotKept,
    Invalid,
}

impl fmt::Display for MozaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MozaError::Io(e) => write!(f, "couldn't talk to the wheel base: {e}"),
            MozaError::Busy => write!(f, "another program is using the wheel base's settings port; close MOZA Pit House and try again"),
            MozaError::NoPort => write!(f, "the wheel base's settings port isn't there; turn the base off and on, or plug its USB cable back in"),
            MozaError::Silent => write!(f, "the wheel base didn't answer; check that it's switched on, and close MOZA Pit House if it's open"),
            MozaError::Missing(what) => write!(f, "{what} didn't answer; check that it's plugged into the wheel base"),
            MozaError::NotKept => write!(f, "the wheel base didn't keep the change"),
            MozaError::Invalid => write!(f, "that isn't a setting this wheel base offers"),
        }
    }
}

impl From<io::Error> for MozaError {
    fn from(e: io::Error) -> Self {
        MozaError::Io(e)
    }
}

/// Where a setting is and how many bytes its value takes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Setting {
    read: u8,
    write: u8,
    device: u8,
    get: Vec<u8>,
    set: Vec<u8>,
    width: usize,
}

impl Setting {
    fn of_base(at: &[u8], width: usize) -> Self {
        Self::at(0x28, 0x29, BASE, at, width)
    }
    fn of_pedals(at: u8) -> Self {
        Self::at(0x23, 0x24, PEDALS, &[at], 2)
    }
    fn of_wheel(device: u8, at: &[u8], width: usize) -> Self {
        Self::at(0x40, 0x3f, device, at, width)
    }
    fn at(read: u8, write: u8, device: u8, at: &[u8], width: usize) -> Self {
        Self {
            read,
            write,
            device,
            get: at.to_vec(),
            set: at.to_vec(),
            width,
        }
    }
    /// The value in a decoded message, if it answers a read of this setting.
    fn in_answer(&self, body: &[u8]) -> Option<Vec<u8>> {
        let value = body
            .strip_prefix(&[self.read | 0x80, self.device.rotate_left(4)])?
            .strip_prefix(&self.get[..])?;
        (value.len() >= self.width.max(1)).then(|| match self.width {
            0 => value.to_vec(),
            n => value[..n].to_vec(),
        })
    }
}

fn number(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |n, b| (n << 8) | u16::from(*b))
}

/// A message as it goes over the wire.
fn message(group: u8, device: u8, at: &[u8], value: &[u8]) -> Vec<u8> {
    let mut m = vec![START, (at.len() + value.len()) as u8];
    for b in [group, device].iter().chain(at).chain(value) {
        m.push(*b);
        if *b == START {
            m.push(*b);
        }
    }
    let sum = checksum(&m);
    m.push(sum);
    if sum == START {
        m.push(sum);
    }
    m
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(13u8, |a, b| a.wrapping_add(*b))
}

/// Every whole, undamaged message in `bytes`, as group, device, setting and value.
fn messages(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match message_at(&bytes[at..]) {
            Some((body, used)) => {
                found.push(body);
                at += used;
            }
            None => at += 1,
        }
    }
    found
}

/// The message `bytes` starts with, and how many bytes it takes.
fn message_at(bytes: &[u8]) -> Option<(Vec<u8>, usize)> {
    let (&START, &length) = (bytes.first()?, bytes.get(1)?) else {
        return None;
    };
    if !(1..=64).contains(&length) {
        return None;
    }
    let whole = usize::from(length) + 3;
    let mut body = Vec::with_capacity(whole);
    let mut at = 2;
    let mut sum_at = at;
    while body.len() < whole {
        let b = *bytes.get(at)?;
        sum_at = at;
        at += 1;
        if b == START {
            if *bytes.get(at)? != START {
                return None;
            }
            at += 1;
        }
        body.push(b);
    }
    (body.pop() == Some(checksum(&bytes[..sum_at]))).then_some((body, at))
}

/// What is known about a base between requests, so parts that aren't there don't slow every
/// refresh down and the wheel isn't asked for its lights all the time.
#[derive(Default)]
pub struct Memory {
    silent: HashMap<Setting, Instant>,
    lights: Option<(Instant, Option<RimLights>)>,
}

/// A wheel base's settings port. `P` gives up a read after a short time (`TimedOut`).
pub struct Moza<P: Read + Write> {
    port: P,
}

impl<P: Read + Write> Moza<P> {
    pub fn new(port: P) -> Self {
        Self { port }
    }

    /// Reads settings, `None` for each that isn't answered.
    fn ask(
        &mut self,
        settings: &[Setting],
        attempts: usize,
    ) -> Result<Vec<Option<Vec<u8>>>, MozaError> {
        let mut answers = vec![None; settings.len()];
        for _ in 0..attempts {
            let missing: Vec<usize> = (0..settings.len())
                .filter(|i| answers[*i].is_none())
                .collect();
            for some in missing.chunks(AT_ONCE) {
                for i in some {
                    let s = &settings[*i];
                    self.port
                        .write_all(&message(s.read, s.device, &s.get, &vec![0; s.width]))?;
                }
                self.listen(settings, some, &mut answers)?;
            }
        }
        Ok(answers)
    }

    /// Waits for the answers about `settings[wanted]`.
    fn listen(
        &mut self,
        settings: &[Setting],
        wanted: &[usize],
        answers: &mut [Option<Vec<u8>>],
    ) -> Result<(), MozaError> {
        let mut heard = Vec::new();
        let mut buf = [0u8; 256];
        let asked = Instant::now();
        while asked.elapsed() < PATIENCE {
            match self.port.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => heard.extend(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue
                }
                Err(e) => return Err(e.into()),
            }
            for body in messages(&heard) {
                for i in wanted {
                    if let Some(value) = settings[*i].in_answer(&body) {
                        answers[*i] = Some(value);
                    }
                }
            }
            if wanted.iter().all(|i| answers[*i].is_some()) {
                break;
            }
        }
        Ok(())
    }

    /// Like `ask`, but leaves alone for a while what didn't answer.
    fn ask_known(
        &mut self,
        settings: &[Setting],
        memory: &mut Memory,
    ) -> Result<Vec<Option<Vec<u8>>>, MozaError> {
        memory.silent.retain(|_, at| at.elapsed() < LEAVE_ALONE);
        let known: Vec<Setting> = settings
            .iter()
            .filter(|s| !memory.silent.contains_key(s))
            .cloned()
            .collect();
        let mut answers = self.ask(&known, 2)?.into_iter();
        Ok(settings
            .iter()
            .map(|s| {
                if memory.silent.contains_key(s) {
                    return None;
                }
                let answer = answers.next().flatten();
                if answer.is_none() {
                    memory.silent.insert(s.clone(), Instant::now());
                }
                answer
            })
            .collect())
    }

    fn get(&mut self, setting: &Setting) -> Result<Vec<u8>, MozaError> {
        let answer = self.ask(std::slice::from_ref(setting), ATTEMPTS)?.remove(0);
        answer.ok_or(MozaError::Silent)
    }

    /// Writes the settings that differ, then reads them back. They're all asked for first, so a
    /// part that isn't answering is never written to.
    fn set(&mut self, changes: &[(Setting, Vec<u8>)], part: &'static str) -> Result<(), MozaError> {
        let settings: Vec<Setting> = changes.iter().map(|(s, _)| s.clone()).collect();
        let now = self.ask(&settings, ATTEMPTS)?;
        if now.iter().any(Option::is_none) {
            // The base itself says whether it's all of it or only this part.
            self.get(&Setting::of_base(&[LIMIT], 2))?;
            return Err(MozaError::Missing(part));
        }
        for ((s, value), now) in changes.iter().zip(&now) {
            if now.as_ref() != Some(value) {
                self.port
                    .write_all(&message(s.write, s.device, &s.set, value))?;
            }
        }
        // Again when it differs: an answer to the first question may come late.
        for _ in 0..ATTEMPTS {
            let kept = self.ask(&settings, ATTEMPTS)?;
            if changes
                .iter()
                .zip(&kept)
                .all(|((_, value), kept)| kept.as_ref() == Some(value))
            {
                return Ok(());
            }
        }
        Err(MozaError::NotKept)
    }

    /// The steering wheel's rev lights, `None` when there's no wheel on or it has none.
    fn lights(&mut self) -> Result<Option<(RimLights, Rim)>, MozaError> {
        let mut probes: Vec<Setting> = WHEELS
            .iter()
            .map(|d| Setting::of_wheel(*d, &[0x1c, 0], 1))
            .collect();
        // Only an ES wheel answers this through the base.
        probes.push(Setting::of_wheel(BASE, &[0x18, 0], 2));
        let mut found = None;
        for _ in 0..2 {
            let answers = self.ask(&probes, 1)?;
            found = answers.iter().position(Option::is_some);
            if found.is_some() {
                break;
            }
        }
        let rim = match found {
            Some(i) if i < WHEELS.len() => {
                let name = Setting::at(0x07, 0, WHEELS[i], &[1], 0);
                let name = self.ask(&[name], 2)?.remove(0).unwrap_or_default();
                let name: String = name
                    .iter()
                    .take_while(|b| (0x20..0x7f).contains(*b))
                    .map(|b| char::from(*b))
                    .collect();
                Rim {
                    device: WHEELS[i],
                    es: false,
                    leds: leds(&name),
                }
            }
            Some(_) => Rim {
                device: BASE,
                es: true,
                leds: 10,
            },
            None => return Ok(None),
        };
        if rim.leds == 0 {
            return Ok(None);
        }
        let Some(answers) = self
            .ask(&rim.settings(), 2)?
            .into_iter()
            .collect::<Option<Vec<_>>>()
        else {
            return Ok(None);
        };
        Ok(Some((rim.read(&answers), rim)))
    }
}

/// A steering wheel with rev lights, and where it keeps them.
#[derive(Clone, Copy)]
struct Rim {
    device: u8,
    es: bool,
    leds: u8,
}

/// How many rev lights a wheel has, by the name it gives. Two have none, and the first FSR's
/// aren't read: its firmware can't take the questions.
fn leds(name: &str) -> u8 {
    match name {
        n if n.starts_with("W11") || n.starts_with("W05") || n.starts_with("FSR") => 0,
        n if n.starts_with("W17") || n.starts_with("W13") || n.starts_with("W20") => 16,
        n if n.starts_with("W18") => 18,
        _ => 10,
    }
}

impl Rim {
    /// Mode, brightness, each colour, then an ES wheel's shift points.
    fn settings(&self) -> Vec<Setting> {
        let at = |at: &[u8], width| Setting::of_wheel(self.device, at, width);
        let mut all = if self.es {
            vec![at(&[4], 1), at(&[0x14, 0], 1)]
        } else {
            vec![at(&[0x1c, 0], 1), at(&[0x1b, 0, 0xff], 1)]
        };
        all.extend((0..self.leds).map(|n| match self.es {
            true => at(&[0x15, 0, n], 3),
            false => at(&[0x1f, 0, 0xff, n], 3),
        }));
        if self.es {
            all.push(at(&[2], 10));
        }
        all
    }

    fn brightness_max(&self) -> u8 {
        if self.es {
            15
        } else {
            100
        }
    }

    fn read(&self, answers: &[Vec<u8>]) -> RimLights {
        let colors = &answers[2..2 + usize::from(self.leds)];
        RimLights {
            mode: match (self.es, answers[0][0]) {
                (true, 2) | (false, 0) => RimMode::Off,
                (true, 3) | (false, 2) => RimMode::On,
                _ => RimMode::Revs,
            },
            brightness: answers[1][0].min(self.brightness_max()),
            colors: colors.iter().map(|c| [c[0], c[1], c[2]]).collect(),
            shift_points: if self.es {
                answers[answers.len() - 1].clone()
            } else {
                Vec::new()
            },
        }
    }

    fn values(&self, to: &RimLights) -> Vec<Vec<u8>> {
        let mode = match (self.es, to.mode) {
            (true, RimMode::Revs) => 1,
            (true, RimMode::Off) => 2,
            (true, RimMode::On) => 3,
            (false, RimMode::Off) => 0,
            (false, RimMode::Revs) => 1,
            (false, RimMode::On) => 2,
        };
        let mut all = vec![vec![mode], vec![to.brightness]];
        all.extend(to.colors.iter().map(|c| c.to_vec()));
        if self.es {
            all.push(to.shift_points.clone());
        }
        all
    }
}

pub fn read_all<P: Read + Write>(
    base: &mut Moza<P>,
    memory: &mut Memory,
) -> Result<Vec<CapabilityState>, MozaError> {
    let limit = match base.get(&Setting::of_base(&[LIMIT], 2)) {
        Ok(v) => number(&v),
        Err(e) => {
            *memory = Memory::default();
            return Err(e);
        }
    };
    let strength = number(&base.get(&Setting::of_base(&[STRENGTH], 2))?);
    let mut caps = vec![
        CapabilityState::WheelRange {
            degrees: Some(limit.saturating_mul(2)),
            min: MIN_RANGE,
            max: MAX_RANGE,
        },
        CapabilityState::FfbStrength {
            percent: ((strength.min(1000) + 5) / 10) as u8,
        },
    ];

    let mut settings: Vec<Setting> = TUNING.iter().map(Tuning::setting).collect();
    settings.extend((5..10).map(|n| Setting::of_base(&[CURVE, n], 1)));
    settings.extend(
        PEDAL_AT
            .iter()
            .flat_map(|(_, at)| (*at..at + 3).map(Setting::of_pedals)),
    );
    let mut answers = base.ask_known(&settings, memory)?.into_iter();

    let tuning: Vec<TuningSetting> = TUNING
        .iter()
        .zip(answers.by_ref())
        .filter_map(|(t, raw)| {
            Some(TuningSetting {
                id: t.id.to_string(),
                value: t.scale.value(number(&raw?)).clamp(t.min, t.max),
                min: t.min,
                max: t.max,
                step: t.step,
            })
        })
        .collect();
    if !tuning.is_empty() {
        caps.push(CapabilityState::WheelTuning { settings: tuning });
    }
    let curve: Vec<Option<Vec<u8>>> = answers.by_ref().take(5).collect();
    if let Some(points) = curve.into_iter().map(|p| Some(p?[0])).collect() {
        caps.push(CapabilityState::FfbCurve { points });
    }
    let raw: Vec<Option<u16>> = answers.map(|a| a.map(|v| number(&v))).collect();
    let pedals: Vec<PedalRange> = PEDAL_AT
        .iter()
        .zip(raw.chunks(3))
        .filter_map(|((name, _), at)| {
            Some(PedalRange {
                pedal: name.to_string(),
                reversed: at[0]? != 0,
                start: at[1]?.min(100) as u8,
                end: at[2]?.min(100) as u8,
            })
        })
        .collect();
    if !pedals.is_empty() {
        caps.push(CapabilityState::PedalRanges { pedals });
    }

    if memory
        .lights
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed() >= LEAVE_ALONE)
    {
        let lights = base.lights()?.map(|(lights, _)| lights);
        memory.lights = Some((Instant::now(), lights));
    }
    if let Some((_, Some(lights))) = &memory.lights {
        caps.push(CapabilityState::RimLights {
            brightness_max: if lights.shift_points.is_empty() {
                100
            } else {
                15
            },
            lights: lights.clone(),
        });
    }
    Ok(caps)
}

pub fn apply<P: Read + Write>(
    base: &mut Moza<P>,
    memory: &mut Memory,
    value: &CapabilityValue,
) -> Result<(), MozaError> {
    let two = |v: u16| v.to_be_bytes().to_vec();
    const THE_BASE: &str = "that part of the wheel base";
    match value {
        CapabilityValue::WheelRange(degrees) if (MIN_RANGE..=MAX_RANGE).contains(degrees) => base
            .set(
                &[LIMIT, MAX_ANGLE].map(|s| (Setting::of_base(&[s], 2), two(degrees / 2))),
                THE_BASE,
            ),
        CapabilityValue::FfbStrength(percent) if *percent <= 100 => base.set(
            &[(
                Setting::of_base(&[STRENGTH], 2),
                two(u16::from(*percent) * 10),
            )],
            THE_BASE,
        ),
        CapabilityValue::WheelTuning { id, value } if tuning_ok(id, *value) => {
            let t = TUNING
                .iter()
                .find(|t| t.id == id)
                .ok_or(MozaError::Invalid)?;
            let setting = t.setting();
            let mut raw = two(t.scale.raw(*value));
            raw.drain(..2 - setting.width);
            base.set(&[(setting, raw)], THE_BASE)
        }
        CapabilityValue::FfbCurve(points)
            if points.len() == 5 && points.iter().all(|p| *p <= 100) =>
        {
            let changes: Vec<_> = (5..)
                .zip(points)
                .map(|(n, p)| (Setting::of_base(&[CURVE, n], 1), vec![*p]))
                .collect();
            base.set(&changes, THE_BASE)
        }
        CapabilityValue::PedalRange(p) if p.start < p.end && p.end <= 100 => {
            let (_, at) = PEDAL_AT
                .iter()
                .find(|(name, _)| *name == p.pedal)
                .ok_or(MozaError::Invalid)?;
            base.set(
                &[
                    (Setting::of_pedals(*at), two(u16::from(p.reversed))),
                    (Setting::of_pedals(at + 1), two(u16::from(p.start))),
                    (Setting::of_pedals(at + 2), two(u16::from(p.end))),
                ],
                "the pedal set",
            )
        }
        CapabilityValue::RimLights(to) => {
            const WHEEL: &str = "the steering wheel";
            // Another wheel may have been put on since the last look.
            memory.lights = None;
            let Some((_, rim)) = base.lights()? else {
                base.get(&Setting::of_base(&[LIMIT], 2))?;
                return Err(MozaError::Missing(WHEEL));
            };
            if to.colors.len() != usize::from(rim.leds)
                || to.brightness > rim.brightness_max()
                || to.shift_points.len() != if rim.es { 10 } else { 0 }
            {
                return Err(MozaError::Invalid);
            }
            let changes: Vec<_> = rim.settings().into_iter().zip(rim.values(to)).collect();
            base.set(&changes, WHEEL)
        }
        _ => Err(MozaError::Invalid),
    }
}

/// Something the base does once, which isn't a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Makes where the wheel is now its centre.
    Center,
    /// Restarts the base, which takes it off USB for a few seconds. Settings stay.
    Restart,
}

pub fn act<P: Read + Write>(base: &mut Moza<P>, action: Action) -> Result<(), MozaError> {
    // Asked first, so a base that isn't answering is never written to.
    base.get(&Setting::of_base(&[LIMIT], 2))?;
    base.port.write_all(&match action {
        Action::Center => message(0x2a, BASE, &[1], &[0, 1]),
        Action::Restart => message(0x01, MAIN, &[2], &[]),
    })?;
    base.port.flush()?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub type Port = Moza<Box<dyn serialport::SerialPort>>;

/// Opens the serial port of the USB device with these IDs.
#[cfg(not(target_arch = "wasm32"))]
pub fn open(vendor_id: u16, product_id: u16) -> Result<Port, MozaError> {
    let ports = serialport::available_ports().map_err(|e| MozaError::Io(e.into()))?;
    let port = ports
        .into_iter()
        .find(|p| {
            // A Mac lists each port twice; the "cu" one doesn't wait for a carrier.
            !p.port_name.starts_with("/dev/tty.")
                && matches!(&p.port_type, serialport::SerialPortType::UsbPort(u)
                    if (u.vid, u.pid) == (vendor_id, product_id))
        })
        .ok_or(MozaError::NoPort)?;
    serialport::new(port.port_name, 115_200)
        .timeout(Duration::from_millis(50))
        // Windows leaves it off, and some USB serial ports stay quiet until it is on.
        .dtr_on_open(true)
        .open()
        .map(Moza::new)
        .map_err(|e| match io::Error::from(e) {
            e if cfg!(target_os = "linux") && e.kind() == io::ErrorKind::PermissionDenied => {
                MozaError::Io(io::Error::new(e.kind(), crate::transport::LINUX_PERMISSION))
            }
            _ => MozaError::Busy,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A base that behaves as boxflat and AZOM describe, chattering between its answers. Settings
    /// are kept by read group, device and read number.
    #[derive(Default)]
    struct Base {
        settings: HashMap<(u8, u8, Vec<u8>), Vec<u8>>,
        out: VecDeque<u8>,
        writes: Vec<(u8, u8, Vec<u8>)>,
        asked: usize,
        silent: bool,
        stubborn: bool,
    }

    impl Base {
        fn put(&mut self, read: u8, device: u8, at: &[u8], value: &[u8]) {
            self.settings
                .insert((read, device, at.to_vec()), value.to_vec());
        }
        fn value(&self, read: u8, device: u8, at: &[u8]) -> &[u8] {
            &self.settings[&(read, device, at.to_vec())]
        }
    }

    impl Write for Base {
        fn write(&mut self, wire: &[u8]) -> io::Result<usize> {
            let (m, used) = message_at(wire).expect("a whole message");
            assert_eq!(used, wire.len());
            let (group, device, rest) = (m[0], m[1], &m[2..]);
            // The main device reads and writes in one group, under different numbers.
            let writes_main = |b: u8| matches!(b, 0x4c | 0x4e);
            let read_group = match group {
                0x29 => Some(0x28),
                0x24 => Some(0x23),
                0x3f => Some(0x40),
                0x1f if writes_main(rest[0]) => Some(0x1f),
                0x2a | 0x01 => Some(0),
                0x28 | 0x23 | 0x40 | 0x1f | 0x07 => None,
                other => panic!("never sends group {other:02x}"),
            };
            if let Some(read) = read_group {
                self.writes.push((group, device, rest.to_vec()));
                let mut rest = rest.to_vec();
                if group == 0x1f {
                    rest[0] += 1;
                }
                if !self.stubborn {
                    for ((g, d, at), value) in &mut self.settings {
                        if (*g, *d) == (read, device) && rest.starts_with(at) {
                            *value = rest[at.len()..].to_vec();
                        }
                    }
                }
                return Ok(wire.len());
            }
            self.asked += 1;
            if self.silent {
                return Ok(wire.len());
            }
            let found = self
                .settings
                .iter()
                .find(|((g, d, at), _)| (*g, *d) == (group, device) && rest.starts_with(at));
            if let Some(((_, _, at), value)) = found {
                assert!(rest[at.len()..].iter().all(|b| *b == 0));
                // Something unasked, then a damaged answer's start, then the answer.
                self.out.extend([0x7e, 2, 0x8e, 0x21, 5, 6, 0x7e, 3, 0xa8]);
                self.out
                    .extend(message(group | 0x80, device.rotate_left(4), at, value));
            }
            Ok(wire.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Base {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.out.is_empty() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            // In small pieces, as a serial port gives them.
            let n = self.out.len().min(3);
            for b in &mut buf[..n] {
                *b = self.out.pop_front().unwrap();
            }
            Ok(n)
        }
    }

    /// A base alone: no pedals, no wheel, and an interpolation setting it doesn't have.
    fn bare() -> Moza<Base> {
        let mut b = Base::default();
        for (at, raw) in [
            (LIMIT, 450u16),
            (MAX_ANGLE, 450),
            (STRENGTH, 700),
            (18, 100),
            (24, 0),
            (10, 1200),
            (13, 1),
            (19, 2100),
            (30, 0),
            (27, 78),
            (28, 20),
            (7, 200),
            (8, 600),
            (4, 1500),
            (9, 0),
            (25, 0),
            (26, 80),
        ] {
            b.put(0x28, BASE, &[at], &raw.to_be_bytes());
        }
        for (i, y) in [30, 55, 75, 90, 100].into_iter().enumerate() {
            b.put(0x28, BASE, &[CURVE, 5 + i as u8], &[y]);
        }
        for (at, raw) in [(8, 255), (9, 128), (10, 0), (11, 51)] {
            b.put(0x1f, MAIN, &[0x4f, at], &[raw]);
        }
        Moza::new(b)
    }

    fn with_pedals(mut m: Moza<Base>) -> Moza<Base> {
        for at in 1..10u8 {
            let raw = if at % 3 == 0 { 100u16 } else { 0 };
            m.port.put(0x23, PEDALS, &[at], &raw.to_be_bytes());
        }
        m
    }

    fn with_es_wheel(mut m: Moza<Base>) -> Moza<Base> {
        let p = &mut m.port;
        p.put(0x40, BASE, &[0x18, 0], &[0x18, 0x9c]);
        p.put(0x40, BASE, &[4], &[1]);
        p.put(0x40, BASE, &[0x14, 0], &[8]);
        p.put(0x40, BASE, &[2], &[75, 79, 82, 85, 87, 88, 89, 90, 92, 94]);
        for n in 0..10 {
            p.put(0x40, BASE, &[0x15, 0, n], &[0, 255, n]);
        }
        m
    }

    fn with_wheel(mut m: Moza<Base>, name: &str, leds: u8) -> Moza<Base> {
        let p = &mut m.port;
        let mut text = name.as_bytes().to_vec();
        text.resize(16, 0);
        p.put(0x07, 0x17, &[1], &text);
        p.put(0x40, 0x17, &[0x1c, 0], &[1]);
        p.put(0x40, 0x17, &[0x1b, 0, 0xff], &[60]);
        for n in 0..leds {
            p.put(0x40, 0x17, &[0x1f, 0, 0xff, n], &[255, n, 0]);
        }
        m
    }

    fn read(m: &mut Moza<Base>) -> Vec<CapabilityState> {
        read_all(m, &mut Memory::default()).unwrap()
    }

    fn change(m: &mut Moza<Base>, value: CapabilityValue) -> Result<(), MozaError> {
        apply(m, &mut Memory::default(), &value)
    }

    fn tuning(id: &str, value: u16) -> CapabilityValue {
        CapabilityValue::WheelTuning {
            id: id.into(),
            value,
        }
    }

    fn lights(caps: &[CapabilityState]) -> Option<(RimLights, u8)> {
        caps.iter().find_map(|c| match c {
            CapabilityState::RimLights {
                lights,
                brightness_max,
            } => Some((lights.clone(), *brightness_max)),
            _ => None,
        })
    }

    #[test]
    fn builds_messages() {
        assert_eq!(
            message(0x28, BASE, &[LIMIT], &[0, 0]),
            [0x7e, 3, 0x28, 0x13, 1, 0, 0, 0xca]
        );
        // AZOM's captures of Pit House: restarting the base, and unlocking a torque boost.
        assert_eq!(message(1, MAIN, &[2], &[])[..5], [0x7e, 1, 1, 0x12, 2]);
        assert_eq!(
            message(0x29, BASE, &[0x39], &[0, 1]),
            [0x7e, 3, 0x29, 0x13, 0x39, 0, 1, 4]
        );
    }

    #[test]
    fn a_7e_is_doubled_and_undone() {
        // From a capture: the checksum comes to 7E.
        let wire = [0x7e, 6, 0x3f, 0x17, 0x1a, 1, 0x3d, 0x3f, 0, 0, 0x7e, 0x7e];
        assert_eq!(message(0x3f, 0x17, &[0x1a, 1], &[0x3d, 0x3f, 0, 0]), wire);
        // 1276 degrees is 0x027E, so its value holds one.
        let m = message(0x29, BASE, &[LIMIT], &[2, 0x7e]);
        assert_eq!(m[5..8], [2, 0x7e, 0x7e]);
        assert_eq!(
            messages(&[&wire[..], &m[..]].concat()),
            [
                vec![0x3f, 0x17, 0x1a, 1, 0x3d, 0x3f, 0, 0],
                vec![0x29, BASE, LIMIT, 2, 0x7e]
            ]
        );
        let mut b = bare();
        change(&mut b, CapabilityValue::WheelRange(1276)).unwrap();
        assert_eq!(b.port.value(0x28, BASE, &[LIMIT]), [2, 0x7e]);
    }

    #[test]
    fn ignores_a_damaged_message() {
        let mut m = message(0xa8, 0x31, &[1], &[1, 0xc2]);
        assert_eq!(messages(&m).len(), 1);
        *m.last_mut().unwrap() ^= 1;
        assert!(messages(&m).is_empty());
        assert!(messages(&[0x7e, 0x7e, 0x7e, 3]).is_empty());
    }

    #[test]
    fn every_value_survives_being_kept() {
        for t in TUNING {
            for v in t.min..=t.max {
                assert_eq!(t.scale.value(t.scale.raw(v)), v, "{}", t.id);
            }
        }
        // As boxflat and AZOM round them.
        assert_eq!(
            [0, 25, 50, 100].map(|v| Scale::Byte.raw(v)),
            [0, 64, 128, 255]
        );
    }

    #[test]
    fn reads_the_base() {
        let caps = read(&mut bare());
        assert!(matches!(
            caps[0],
            CapabilityState::WheelRange {
                degrees: Some(900),
                min: 90,
                max: 2700
            }
        ));
        assert!(matches!(
            caps[1],
            CapabilityState::FfbStrength { percent: 70 }
        ));
        let CapabilityState::WheelTuning { settings } = &caps[2] else {
            panic!("{caps:?}")
        };
        let now: Vec<(&str, u16)> = settings.iter().map(|s| (&s.id[..], s.value)).collect();
        assert_eq!(
            now,
            [
                ("torque_limit", 100),
                ("ffb_reverse", 0),
                ("max_speed", 120),
                ("hands_off", 1),
                ("rim_inertia", 2100),
                ("full_power", 0),
                ("soft_limit", 1),
                ("soft_limit_game", 1),
                ("damping", 20),
                ("friction", 60),
                ("inertia", 150),
                ("spring", 0),
                ("speed_damping", 0),
                ("speed_damping_from", 80),
                ("game_spring", 100),
                ("game_damping", 50),
                ("game_inertia", 0),
                ("game_friction", 20),
            ]
        );
        assert_eq!(
            caps[3],
            CapabilityState::FfbCurve {
                points: vec![30, 55, 75, 90, 100]
            }
        );
        // No pedals and no wheel: nothing shown for them.
        assert_eq!(caps.len(), 4);
    }

    #[test]
    fn what_does_not_answer_is_left_alone_for_a_while() {
        let mut b = bare();
        let mut memory = Memory::default();
        let first = read_all(&mut b, &mut memory).unwrap();
        b.port.asked = 0;
        assert_eq!(read_all(&mut b, &mut memory).unwrap(), first);
        // Range, strength, 18 settings and 5 curve points, once each.
        assert_eq!(b.port.asked, 25);
    }

    #[test]
    fn sets_range_and_strength() {
        let mut b = bare();
        change(&mut b, CapabilityValue::WheelRange(540)).unwrap();
        change(&mut b, CapabilityValue::FfbStrength(55)).unwrap();
        assert_eq!(
            b.port.writes,
            [
                (0x29, BASE, vec![LIMIT, 1, 14]),
                (0x29, BASE, vec![MAX_ANGLE, 1, 14]),
                (0x29, BASE, vec![STRENGTH, 2, 0x26])
            ]
        );
    }

    #[test]
    fn sets_the_base() {
        let mut b = bare();
        for (id, value) in [
            ("friction", 25),
            ("soft_limit", 2),
            ("soft_limit_game", 0),
            ("game_damping", 100),
        ] {
            change(&mut b, tuning(id, value)).unwrap();
        }
        // Only the point that differs is written.
        change(&mut b, CapabilityValue::FfbCurve(vec![20, 55, 75, 90, 100])).unwrap();
        assert_eq!(
            b.port.writes,
            [
                (0x29, BASE, vec![8, 0, 250]),
                (0x29, BASE, vec![27, 0, 100]),
                (0x29, BASE, vec![28, 0, 0]),
                (0x1f, MAIN, vec![0x4e, 9, 255]),
                (0x29, BASE, vec![CURVE, 5, 20]),
            ]
        );
        assert!(matches!(
            change(&mut b, tuning("interpolation", 3)),
            Err(MozaError::Missing(_))
        ));
    }

    #[test]
    fn reads_and_sets_the_pedals() {
        let mut b = with_pedals(bare());
        let p = PedalRange {
            pedal: "Brake".into(),
            start: 5,
            end: 80,
            reversed: false,
        };
        change(&mut b, CapabilityValue::PedalRange(p.clone())).unwrap();
        assert_eq!(
            b.port.writes,
            [
                (0x24, PEDALS, vec![5, 0, 5]),
                (0x24, PEDALS, vec![6, 0, 80])
            ]
        );
        let caps = read(&mut b);
        let Some(CapabilityState::PedalRanges { pedals }) = caps.last() else {
            panic!("{caps:?}")
        };
        let names: Vec<&str> = pedals.iter().map(|p| &p.pedal[..]).collect();
        assert_eq!(names, ["Clutch", "Brake", "Gas"]);
        assert_eq!(pedals[1], p);
        assert_eq!((pedals[2].start, pedals[2].end), (0, 100));
        // A base without pedals says which part is missing.
        let e = change(&mut bare(), CapabilityValue::PedalRange(p)).unwrap_err();
        assert!(e.to_string().starts_with("the pedal set didn't answer"));
    }

    #[test]
    fn an_es_wheel_has_shift_points() {
        let mut b = with_es_wheel(bare());
        let (mut to, max) = lights(&read(&mut b)).unwrap();
        assert_eq!((to.mode, to.brightness, max), (RimMode::Revs, 8, 15));
        assert_eq!((to.colors.len(), to.colors[9]), (10, [0, 255, 9]));
        assert_eq!(to.shift_points[0], 75);
        to.mode = RimMode::On;
        to.colors[0] = [255, 0, 0x7e];
        to.shift_points[0] = 60;
        change(&mut b, CapabilityValue::RimLights(to.clone())).unwrap();
        assert_eq!(b.port.writes.len(), 3);
        assert_eq!(b.port.writes[0], (0x3f, BASE, vec![4, 3]));
        assert_eq!(
            b.port.writes[1],
            (0x3f, BASE, vec![0x15, 0, 0, 255, 0, 0x7e])
        );
        assert_eq!(lights(&read(&mut b)).unwrap().0, to);
    }

    #[test]
    fn newer_wheels_have_as_many_lights_as_their_name_says() {
        for (name, count) in [("CS V2.1", 10), ("W17", 16), ("W18", 18)] {
            let mut b = with_wheel(bare(), name, count);
            let (mut to, max) = lights(&read(&mut b)).unwrap();
            assert_eq!((to.colors.len(), max), (usize::from(count), 100));
            assert!(to.shift_points.is_empty());
            to.mode = RimMode::Off;
            to.brightness = 100;
            change(&mut b, CapabilityValue::RimLights(to)).unwrap();
            assert_eq!(
                b.port.writes,
                [
                    (0x3f, 0x17, vec![0x1c, 0, 0]),
                    (0x3f, 0x17, vec![0x1b, 0, 0xff, 100])
                ]
            );
        }
        // No lights, or a firmware that can't take the questions.
        for name in ["W11", "FSR"] {
            assert!(lights(&read(&mut with_wheel(bare(), name, 10))).is_none());
        }
    }

    #[test]
    fn refuses_what_does_not_fit() {
        let brake = |start, end| {
            CapabilityValue::PedalRange(PedalRange {
                pedal: "Brake".into(),
                start,
                end,
                reversed: false,
            })
        };
        let few = CapabilityValue::RimLights(RimLights {
            mode: RimMode::On,
            brightness: 5,
            colors: vec![[1, 2, 3]],
            shift_points: Vec::new(),
        });
        for bad in [
            CapabilityValue::WheelRange(80),
            CapabilityValue::WheelRange(2710),
            CapabilityValue::FfbStrength(101),
            CapabilityValue::WheelCentering(10),
            tuning("torque_limit", 40),
            tuning("motor", 1),
            CapabilityValue::FfbCurve(vec![20, 40, 60, 80]),
            CapabilityValue::FfbCurve(vec![20, 40, 60, 80, 101]),
            brake(50, 50),
            brake(0, 101),
            few,
        ] {
            let mut b = with_es_wheel(with_pedals(bare()));
            assert!(matches!(change(&mut b, bad), Err(MozaError::Invalid)));
            assert!(b.port.writes.is_empty());
        }
    }

    #[test]
    fn centres_and_restarts() {
        let mut b = bare();
        act(&mut b, Action::Center).unwrap();
        act(&mut b, Action::Restart).unwrap();
        assert_eq!(
            b.port.writes,
            [(0x2a, BASE, vec![1, 0, 1]), (0x01, MAIN, vec![2])]
        );
    }

    #[test]
    fn never_writes_to_a_base_that_does_not_answer() {
        let mut b = bare();
        b.port.silent = true;
        assert!(matches!(
            change(&mut b, CapabilityValue::FfbStrength(50)),
            Err(MozaError::Silent)
        ));
        assert!(matches!(
            act(&mut b, Action::Center),
            Err(MozaError::Silent)
        ));
        assert!(b.port.writes.is_empty());
    }

    #[test]
    fn says_when_a_change_was_not_kept() {
        let mut b = bare();
        b.port.stubborn = true;
        assert!(matches!(
            change(&mut b, CapabilityValue::FfbStrength(50)),
            Err(MozaError::NotKept)
        ));
    }
}
