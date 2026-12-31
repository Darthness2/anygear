//! Headsets that take settings but can't report them: SteelSeries Arctis, HyperX Cloud and
//! Audeze Maxwell. Only the battery is read; for the rest AnyGear shows what it last set.
//!
//! Commands follow HeadsetControl 3.1.0 (GPL-3.0; protocol facts only, no code copied). Each
//! report starts with its report ID, 0 when the headset doesn't number them:
//!
//! | Headset | Sidetone | Auto-off | Equaliser | Battery | Save |
//! | --- | --- | --- | --- | --- | --- |
//! | Arctis 1, 7P, 7X | 06 35 01 00 level | 06 53 min | | 06 12 | 06 09 |
//! | Arctis 7, Pro | 06 35 01 00 level | 06 51 min | | 06 18 | 06 09 |
//! | Arctis 7+ | 00 39 level | 00 A3 min | 00 33 gains | 00 B0 | |
//! | Arctis Nova 3 | 06 39 level (feature) | | | | 06 09 (feature) |
//! | Arctis Nova 5 | 00 39 level | 00 A3 min | 00 33 filters | 00 B0 | 00 09, 00 35 01 |
//! | Arctis Nova 7 | 00 39 level | | 00 33 gains | 00 B0 | |
//! | Arctis Nova Pro Wireless | 06 39 level | 06 C1 choice | 06 2E 04, 06 33 gains | 06 B0 | 06 09 |
//! | Cloud Alpha Wireless | 21 BB 10 on, 21 BB 11 level | 21 BB 12 min | | 21 BB 0B | |
//! | Cloud Flight | | | | 21 FF 05 | |
//! | Cloud III (wired) | 20 86 on (feature) | | | | |
//! | Maxwell | 06 09 80 .. | 06 10 80 .. | | 06 07 80 .., input report 07 | |
//!
//! The Nova 7 takes an auto-off time too, but HeadsetControl warns that its dongle can lose the
//! headset for good after one, so AnyGear leaves it alone. SteelSeries' equaliser bytes are
//! twice the gain in dB plus the byte for 0 dB. HeadsetControl gives band frequencies only for
//! the Nova 5; the others are shown with the same ones. Nothing here reads a serial number or
//! touches firmware. Never tried by AnyGear on a real one.

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{level_of, percent_of, CapabilityState, CapabilityValue, EqBand};
use crate::clock::{self, Instant};
use crate::device::DeviceInterface;
use crate::store::Remembered;
use crate::transport::Transport;

const EQ_HZ: [u16; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// Added to a gain so it can be remembered as a positive number.
const EQ_STORED: i16 = 100;

const ANSWER_WAIT: Duration = Duration::from_millis(1000);
/// How much longer to wait for the answer once something else arrived.
const STRAY_WAIT: Duration = Duration::from_millis(150);
const PAUSE: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Arctis1,
    Arctis7,
    Arctis7Plus,
    Nova3,
    Nova5,
    Nova7,
    NovaPro,
    CloudAlpha,
    CloudFlight,
    Cloud3,
    Maxwell,
}

use Protocol::*;

/// The names definitions use.
const NAMES: [(&str, Protocol); 11] = [
    ("arctis-1", Arctis1),
    ("arctis-7", Arctis7),
    ("arctis-7-plus", Arctis7Plus),
    ("arctis-nova-3", Nova3),
    ("arctis-nova-5", Nova5),
    ("arctis-nova-7", Nova7),
    ("arctis-nova-pro", NovaPro),
    ("cloud-alpha", CloudAlpha),
    ("cloud-flight", CloudFlight),
    ("cloud-3", Cloud3),
    ("maxwell", Maxwell),
];

/// Where a headset takes its commands.
enum Place {
    /// This usage page and usage, on this interface when there are several.
    Usage(u16, u16, i32),
    /// This interface, whose usage page isn't documented.
    Interface(i32),
    /// Not documented: the maker's own collections, whichever answers.
    Own,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Report {
    Output(Vec<u8>),
    Feature(Vec<u8>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Battery {
    percent: Option<u8>,
    charging: bool,
}

#[derive(Debug)]
pub enum HeadsetError {
    Io(io::Error),
    /// Off, asleep or out of reach of its dongle.
    NoReply,
    Invalid,
}

impl fmt::Display for HeadsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "could not talk to the headset: {e}"),
            Self::NoReply => write!(f, "the headset didn't answer; turn it on and try again"),
            Self::Invalid => write!(f, "that value isn't one this headset takes"),
        }
    }
}

impl From<io::Error> for HeadsetError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

fn padded(bytes: &[u8], len: usize) -> Vec<u8> {
    let mut r = bytes.to_vec();
    r.resize(len, 0);
    r
}

/// Out of `max` equal steps.
fn steps(level: u8, max: u8) -> Option<u8> {
    Some((u16::from(level.min(max)) * 100 / u16::from(max)) as u8)
}

/// The Cloud Flight reports its battery's voltage, in millivolts. HeadsetControl's fit.
fn flight_percent(mv: u16) -> u8 {
    let v = f64::from(mv);
    let percent = match mv {
        0..=3648 => 0.00125 * v,
        3976.. => 100.0,
        _ => {
            2.547505e-8 * v.powi(4) - 3.900299e-4 * v.powi(3) + 2.238321 * v.powi(2) - 5706.256 * v
                + 5452299.0
        }
    };
    percent.clamp(0.0, 100.0).round() as u8
}

impl Protocol {
    pub fn named(name: &str) -> Option<Self> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, p)| *p)
    }

    fn place(self) -> Place {
        match self {
            Arctis1 => Place::Usage(0xff43, 0x0202, 3),
            Arctis7 => Place::Interface(5),
            Arctis7Plus | Nova5 | Nova7 => Place::Usage(0xffc0, 0x01, 3),
            Nova3 => Place::Usage(0xffc0, 0x01, 4),
            NovaPro => Place::Interface(4),
            CloudAlpha | CloudFlight | Cloud3 => Place::Own,
            Maxwell => Place::Usage(0xff13, 0x01, 0),
        }
    }

    /// The highest sidetone level; 0 for none.
    fn sidetone_max(self) -> u8 {
        match self {
            Arctis1 | Arctis7 => 18,
            Arctis7Plus | Nova3 | Nova7 | NovaPro => 3,
            Nova5 => 10,
            CloudAlpha | Cloud3 => 1,
            Maxwell => 31,
            CloudFlight => 0,
        }
    }

    /// The minutes offered before turning off; 0 is never.
    fn auto_off_choices(self) -> &'static [u8] {
        match self {
            Arctis1 | Arctis7 | Arctis7Plus | Nova5 => &[0, 5, 10, 15, 30, 45, 60, 90],
            // The headset numbers these.
            NovaPro => &[0, 1, 5, 10, 15, 30, 60],
            CloudAlpha => &[0, 10, 20, 30],
            Maxwell => &[0, 5, 10, 15, 30, 45, 60, 90, 120, 240],
            Nova3 | Nova7 | CloudFlight | Cloud3 => &[],
        }
    }

    /// The equaliser's byte for 0 dB and its furthest gain either way.
    fn equalizer(self) -> Option<(u8, i8)> {
        match self {
            Arctis7Plus => Some((0x18, 12)),
            Nova5 | Nova7 | NovaPro => Some((0x14, 10)),
            _ => None,
        }
    }

    /// A report at the length this headset takes.
    fn report(self, bytes: &[u8]) -> Report {
        match self {
            Nova3 => Report::Feature(padded(bytes, 64)),
            Cloud3 => Report::Feature(padded(bytes, 62)),
            Arctis7Plus | Nova5 | Nova7 => Report::Output(padded(bytes, 64)),
            Maxwell => Report::Output(padded(bytes, 62)),
            CloudFlight => Report::Output(padded(bytes, 20)),
            Arctis1 | Arctis7 | NovaPro | CloudAlpha => Report::Output(padded(bytes, 31)),
        }
    }

    fn save(self) -> Vec<Report> {
        match self {
            Arctis1 | Arctis7 | Nova3 | NovaPro => vec![self.report(&[0x06, 0x09])],
            Nova5 => vec![self.report(&[0x00, 0x09]), self.report(&[0x00, 0x35, 0x01])],
            _ => Vec::new(),
        }
    }

    fn sidetone_reports(self, level: u8) -> Vec<Report> {
        let mut out = match self {
            Arctis1 | Arctis7 if level == 0 => vec![self.report(&[0x06, 0x35])],
            Arctis1 | Arctis7 => vec![self.report(&[0x06, 0x35, 0x01, 0x00, level])],
            Arctis7Plus | Nova5 | Nova7 => vec![self.report(&[0x00, 0x39, level])],
            Nova3 | NovaPro => vec![self.report(&[0x06, 0x39, level])],
            CloudAlpha if level == 0 => vec![self.report(&[0x21, 0xbb, 0x10, 0])],
            CloudAlpha => vec![
                self.report(&[0x21, 0xbb, 0x10, 1]),
                self.report(&[0x21, 0xbb, 0x11, level]),
            ],
            Cloud3 => vec![self.report(&[0x20, 0x86, level])],
            Maxwell => {
                let mut v = vec![self.report(&[
                    0x06, 0x09, 0x80, 0x05, 0x5a, 0x05, 0, 0, 0x09, 0x2c, 0, level,
                ])];
                if level == 0 {
                    // Any level turns sidetone on, and this flips it, so together they are off.
                    v.push(self.report(&[
                        0x06, 0x09, 0x80, 0x05, 0x5a, 0x05, 0, 0x82, 0x2c, 0x07, 0, 0x01,
                    ]));
                }
                v
            }
            CloudFlight => return Vec::new(),
        };
        out.extend(self.save());
        out
    }

    fn auto_off_reports(self, minutes: u8) -> Option<Vec<Report>> {
        let choice = self.auto_off_choices().iter().position(|m| *m == minutes)?;
        let mut out = vec![match self {
            Arctis1 => self.report(&[0x06, 0x53, minutes]),
            Arctis7 => self.report(&[0x06, 0x51, minutes]),
            // The Nova 5 isn't told to save after this one.
            Arctis7Plus | Nova5 => return Some(vec![self.report(&[0x00, 0xa3, minutes])]),
            NovaPro => self.report(&[0x06, 0xc1, choice as u8]),
            CloudAlpha => self.report(&[0x21, 0xbb, 0x12, minutes]),
            Maxwell => {
                let mut r = vec![0x06, 0x10, 0x80, 0x05, 0x5a, 0x0c, 0, 0x82, 0x2c, 0x01, 0];
                if minutes > 0 {
                    let [lo, hi] = (u16::from(minutes) * 60).to_le_bytes();
                    r.extend([1, 0, lo, hi, 1, 0, lo, hi]);
                }
                self.report(&r)
            }
            _ => return None,
        }];
        out.extend(self.save());
        Some(out)
    }

    fn equalizer_reports(self, gains: &[i8]) -> Option<Vec<Report>> {
        let (flat, limit) = self.equalizer()?;
        if gains.len() != EQ_HZ.len() || gains.iter().any(|g| !(-limit..=limit).contains(g)) {
            return None;
        }
        let bytes: Vec<u8> = gains
            .iter()
            .map(|g| (i16::from(flat) + 2 * i16::from(*g)) as u8)
            .collect();
        Some(match self {
            Nova5 => {
                let mut r = vec![0x00, 0x33];
                for (i, (hz, gain)) in EQ_HZ.iter().zip(&bytes).enumerate() {
                    // The outer bands are shelves once they do something, the rest peaks.
                    let filter = match i {
                        0 if *gain != flat => 4,
                        9 if *gain != flat => 5,
                        _ => 1,
                    };
                    r.extend(hz.to_le_bytes());
                    // Then how narrow the band is: 1.414, in thousandths.
                    r.extend([filter, *gain, 0x86, 0x05]);
                }
                let mut out = vec![self.report(&r)];
                out.extend(self.save());
                out
            }
            NovaPro => {
                // The user's own preset, then its gains.
                let mut out = vec![self.report(&[0x06, 0x2e, 0x04])];
                out.extend(self.save());
                out.push(self.report(&[&[0x06, 0x33], &bytes[..]].concat()));
                out
            }
            _ => vec![self.report(&[&[0x00, 0x33], &bytes[..]].concat())],
        })
    }

    /// The battery, `None` for a headset that can't be asked, `NoReply` from one that is off.
    fn battery<T: Transport>(self, t: &T) -> Result<Option<Battery>, HeadsetError> {
        let now = |percent: Option<u8>, charging| {
            Ok(Some(Battery {
                percent: percent.filter(|p| *p <= 100),
                charging,
            }))
        };
        match self {
            Arctis1 => match ask(t, &[0x06, 0x12], &[0x06, 0x12])?[..] {
                [_, _, 0x01, ..] => Err(HeadsetError::NoReply),
                [_, _, _, percent, ..] => now(Some(percent.min(100)), false),
                _ => Err(HeadsetError::NoReply),
            },
            Arctis7 => match ask(t, &[0x06, 0x18], &[0x06, 0x18])?[..] {
                [_, _, percent, ..] => now(Some(percent.min(100)), false),
                _ => Err(HeadsetError::NoReply),
            },
            Arctis7Plus => match ask(t, &[0x00, 0xb0], &[0xb0])?[..] {
                [_, 0x01, ..] => Err(HeadsetError::NoReply),
                [_, _, level, charging, ..] => now(steps(level, 4), charging == 1),
                _ => Err(HeadsetError::NoReply),
            },
            Nova7 => match ask(t, &[0x00, 0xb0], &[0xb0])?[..] {
                [_, _, _, 0x00, ..] => Err(HeadsetError::NoReply),
                [_, _, level, charging, ..] => now(steps(level, 4), charging == 1),
                _ => Err(HeadsetError::NoReply),
            },
            Nova5 => match ask(t, &[0x00, 0xb0], &[0xb0])?[..] {
                [_, 0x02, ..] => Err(HeadsetError::NoReply),
                [_, _, _, percent, charging, ..] => now(Some(percent), charging == 1),
                _ => Err(HeadsetError::NoReply),
            },
            NovaPro => {
                let r = ask(t, &padded(&[0x06, 0xb0], 31), &[0x06, 0xb0])?;
                match (r.get(6), r.get(15)) {
                    (Some(level), Some(2)) => now(steps(*level, 8), true),
                    (Some(level), Some(8)) => now(steps(*level, 8), false),
                    _ => Err(HeadsetError::NoReply),
                }
            }
            CloudAlpha => {
                let value = |command: u8| -> Result<u8, HeadsetError> {
                    let sent = [0x21, 0xbb, command];
                    let r = ask(t, &padded(&sent, 31), &sent)?;
                    match (r.len(), r.get(3)) {
                        (0x0f | 0x14, Some(value)) => Ok(*value),
                        _ => Err(HeadsetError::NoReply),
                    }
                };
                if value(0x03)? == 1 {
                    return Err(HeadsetError::NoReply);
                }
                // While charging the level isn't the battery's.
                if value(0x0c)? == 1 {
                    return now(None, true);
                }
                now(Some(value(0x0b)?), false)
            }
            CloudFlight => {
                let r = ask(t, &padded(&[0x21, 0xff, 0x05], 20), &[0x21, 0xff, 0x05])?;
                if !matches!(r.len(), 0x0f | 0x14) {
                    return Err(HeadsetError::NoReply);
                }
                match u16::from_be_bytes([r[3], r[4]]) {
                    // Off: no battery to measure.
                    0 => Err(HeadsetError::NoReply),
                    0x100c.. => now(None, true),
                    mv => now(Some(flight_percent(mv)), false),
                }
            }
            Maxwell => {
                let question = [0x06, 0x07, 0x80, 0x05, 0x5a, 0x03, 0, 0xd6, 0x0c];
                t.write(&padded(&question, 62))?;
                clock::sleep(PAUSE);
                let r = match t.get_input(0x07, 61) {
                    Ok(r) => r,
                    // Browsers can't ask for this report.
                    Err(e) if e.kind() == io::ErrorKind::Unsupported => return Ok(None),
                    Err(e) => return Err(e.into()),
                };
                if r.first().is_none_or(|on| *on == 0) {
                    return Err(HeadsetError::NoReply);
                }
                let percent = r
                    .windows(5)
                    .find(|w| w[..4] == [0xd6, 0x0c, 0, 0])
                    .map(|w| w[4]);
                now(percent, false)
            }
            Nova3 | Cloud3 => Ok(None),
        }
    }
}

/// Sends a question and waits for the report that starts with `answer`. HeadsetControl takes
/// the first report that comes, so without one that fits, so does this.
fn ask<T: Transport>(t: &T, question: &[u8], answer: &[u8]) -> Result<Vec<u8>, HeadsetError> {
    // What the headset sent before the question isn't the answer.
    while t.read(Duration::ZERO)?.is_some() {}
    t.write(question)?;
    let mut deadline = Instant::now() + ANSWER_WAIT;
    let mut first = None;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match t.read(left)? {
            Some(r) if r.starts_with(answer) => return Ok(r),
            // The answer to another question of the same kind.
            Some(r) if answer.len() == 3 && r.starts_with(&answer[..2]) => {}
            Some(r) if first.is_none() => {
                first = Some(r);
                deadline = Instant::now() + STRAY_WAIT;
            }
            Some(_) => {}
            None => return first.ok_or(HeadsetError::NoReply),
        }
        if left.is_zero() {
            return first.ok_or(HeadsetError::NoReply);
        }
    }
}

/// The collections to try, best first. Where interfaces have no numbers (browsers) and the
/// usage page isn't documented, only a single collection of the maker's own will do.
fn collections(interfaces: &[DeviceInterface], protocol: Protocol) -> Vec<&DeviceInterface> {
    let own = |i: &&DeviceInterface| i.usage_page >= 0xff00;
    match protocol.place() {
        Place::Usage(page, usage, number) => {
            let mut found: Vec<_> = interfaces
                .iter()
                .filter(|i| i.usage_page == page && i.usage == usage)
                .collect();
            found.sort_by_key(|i| i.interface_number != number);
            found.truncate(1);
            found
        }
        Place::Interface(number) if interfaces.iter().any(|i| i.interface_number >= 0) => {
            let mut found: Vec<_> = interfaces
                .iter()
                .filter(|i| i.interface_number == number)
                .collect();
            found.sort_by_key(|i| !own(i));
            found.truncate(1);
            found
        }
        Place::Interface(_) => {
            let found: Vec<_> = interfaces.iter().filter(own).collect();
            if found.len() == 1 {
                found
            } else {
                Vec::new()
            }
        }
        Place::Own => interfaces.iter().filter(own).collect(),
    }
}

/// An open headset that answered (or can't be asked), and its battery.
pub struct Headset<T: Transport> {
    t: T,
    protocol: Protocol,
    battery: Option<Battery>,
}

impl<T: Transport> Headset<T> {
    /// Opens the headset. `Ok(None)` when it has no collection AnyGear can use.
    pub fn find(
        interfaces: &[DeviceInterface],
        protocol: Protocol,
        open: impl Fn(&DeviceInterface) -> io::Result<T>,
    ) -> Result<Option<Self>, HeadsetError> {
        let mut failed = None;
        for interface in collections(interfaces, protocol) {
            let tried = open(interface)
                .map_err(HeadsetError::from)
                .and_then(|t| Ok((protocol.battery(&t)?, t)));
            match tried {
                Ok((battery, t)) => {
                    return Ok(Some(Self {
                        t,
                        protocol,
                        battery,
                    }))
                }
                // One that is only off says more than one that can't be opened.
                Err(e) if !matches!(failed, Some(HeadsetError::NoReply)) => failed = Some(e),
                Err(_) => {}
            }
        }
        failed.map_or(Ok(None), Err)
    }

    pub fn state(&self, remembered: &Remembered) -> Vec<CapabilityState> {
        let mut caps = Vec::new();
        if let Some(Battery { percent, charging }) = self.battery {
            caps.push(CapabilityState::Battery { percent, charging });
        }
        let max = self.protocol.sidetone_max();
        if max > 0 {
            caps.push(CapabilityState::Sidetone {
                percent: remembered
                    .get("sidetone")
                    .and_then(|l| u8::try_from(*l).ok())
                    .filter(|l| *l <= max)
                    .map(|l| percent_of(l, max)),
                levels: max,
            });
        }
        if let Some((_, limit)) = self.protocol.equalizer() {
            let gain = |i: usize| -> Option<i8> {
                let stored = i16::try_from(*remembered.get(&format!("eq_{i}"))?).ok()?;
                i8::try_from(stored - EQ_STORED)
                    .ok()
                    .filter(|g| (-limit..=limit).contains(g))
            };
            caps.push(CapabilityState::Equalizer {
                bands: EQ_HZ
                    .into_iter()
                    .enumerate()
                    .map(|(i, hz)| EqBand { hz, db: gain(i) })
                    .collect(),
                min: -limit,
                max: limit,
            });
        }
        let choices = self.protocol.auto_off_choices();
        if !choices.is_empty() {
            caps.push(CapabilityState::AutoOff {
                minutes: remembered
                    .get("auto_off")
                    .and_then(|m| u8::try_from(*m).ok())
                    .filter(|m| choices.contains(m)),
                choices: choices.to_vec(),
            });
        }
        caps
    }

    /// Makes a change. Returns what to remember.
    pub fn apply(&self, value: &CapabilityValue) -> Result<Vec<(String, u16)>, HeadsetError> {
        let max = self.protocol.sidetone_max();
        let (reports, remember) = match value {
            CapabilityValue::Sidetone(percent) if max > 0 => {
                let level = level_of(*percent, max);
                (
                    Some(self.protocol.sidetone_reports(level)),
                    vec![("sidetone".to_string(), u16::from(level))],
                )
            }
            CapabilityValue::AutoOff(minutes) => (
                self.protocol.auto_off_reports(*minutes),
                vec![("auto_off".to_string(), u16::from(*minutes))],
            ),
            CapabilityValue::Equalizer(gains) => (
                self.protocol.equalizer_reports(gains),
                gains
                    .iter()
                    .enumerate()
                    .map(|(i, g)| (format!("eq_{i}"), (i16::from(*g) + EQ_STORED) as u16))
                    .collect(),
            ),
            _ => (None, Vec::new()),
        };
        for report in reports.ok_or(HeadsetError::Invalid)? {
            match report {
                Report::Output(r) => self.t.write(&r)?,
                Report::Feature(r) => self.t.send_feature(&r)?,
            }
            clock::sleep(PAUSE);
        }
        Ok(remember)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Exchange, MockTransport};

    fn at(page: u16, usage: u16, number: i32) -> DeviceInterface {
        DeviceInterface {
            path: format!("{page:x}-{usage:x}-{number}"),
            usage_page: page,
            usage,
            interface_number: number,
        }
    }

    fn headset(protocol: Protocol, script: Vec<Exchange>) -> Headset<MockTransport> {
        Headset {
            t: MockTransport::new(script),
            protocol,
            battery: None,
        }
    }

    /// The first bytes of each report a change sends, and what is remembered.
    fn sent(protocol: Protocol, value: CapabilityValue) -> Vec<Vec<u8>> {
        let reports = match &value {
            CapabilityValue::Sidetone(p) => {
                protocol.sidetone_reports(level_of(*p, protocol.sidetone_max()))
            }
            CapabilityValue::AutoOff(m) => protocol.auto_off_reports(*m).unwrap(),
            CapabilityValue::Equalizer(g) => protocol.equalizer_reports(g).unwrap(),
            _ => unreachable!(),
        };
        let bytes: Vec<Vec<u8>> = reports
            .into_iter()
            .map(|r| match r {
                Report::Output(b) | Report::Feature(b) => b,
            })
            .collect();
        // What `apply` really sends is the same.
        let h = headset(
            protocol,
            bytes.iter().map(|b| (b.clone(), vec![])).collect(),
        );
        h.apply(&value).unwrap();
        assert!(h.t.finished());
        bytes
    }

    fn starts(reports: &[Vec<u8>], want: &[&[u8]]) {
        assert_eq!(reports.len(), want.len(), "{reports:02x?}");
        for (r, w) in reports.iter().zip(want) {
            assert!(r.starts_with(w), "{r:02x?} should start with {w:02x?}");
            assert!(r[w.len()..].iter().all(|b| *b == 0), "{r:02x?}");
        }
    }

    fn battery(protocol: Protocol, script: Vec<Exchange>) -> Result<Option<Battery>, HeadsetError> {
        let t = MockTransport::new(script);
        let b = protocol.battery(&t);
        assert!(t.finished());
        b
    }

    fn is(percent: Option<u8>, charging: bool) -> Option<Battery> {
        Some(Battery { percent, charging })
    }

    #[test]
    fn sidetone_reports_match_headsetcontrol() {
        use CapabilityValue::Sidetone;
        starts(
            &sent(Arctis1, Sidetone(100)),
            &[&[6, 0x35, 1, 0, 18], &[6, 9]],
        );
        starts(&sent(Arctis7, Sidetone(0)), &[&[6, 0x35], &[6, 9]]);
        starts(&sent(Arctis7Plus, Sidetone(33)), &[&[0, 0x39, 1]]);
        starts(&sent(Nova7, Sidetone(100)), &[&[0, 0x39, 3]]);
        starts(
            &sent(Nova5, Sidetone(50)),
            &[&[0, 0x39, 5], &[0, 9], &[0, 0x35, 1]],
        );
        starts(&sent(Nova3, Sidetone(67)), &[&[6, 0x39, 2], &[6, 9]]);
        starts(&sent(NovaPro, Sidetone(0)), &[&[6, 0x39, 0], &[6, 9]]);
        starts(
            &sent(CloudAlpha, Sidetone(100)),
            &[&[0x21, 0xbb, 0x10, 1], &[0x21, 0xbb, 0x11, 1]],
        );
        starts(&sent(CloudAlpha, Sidetone(0)), &[&[0x21, 0xbb, 0x10]]);
        starts(&sent(Cloud3, Sidetone(100)), &[&[0x20, 0x86, 1]]);
        let level = [6, 9, 0x80, 5, 0x5a, 5, 0, 0, 9, 0x2c, 0, 31];
        let flip = [6, 9, 0x80, 5, 0x5a, 5, 0, 0x82, 0x2c, 7, 0, 1];
        starts(&sent(Maxwell, Sidetone(100)), &[&level]);
        starts(&sent(Maxwell, Sidetone(0)), &[&level[..11], &flip]);
        assert!(matches!(
            headset(CloudFlight, vec![]).apply(&Sidetone(50)),
            Err(HeadsetError::Invalid)
        ));
    }

    #[test]
    fn auto_off_reports_match_headsetcontrol() {
        use CapabilityValue::AutoOff;
        starts(&sent(Arctis1, AutoOff(30)), &[&[6, 0x53, 30], &[6, 9]]);
        starts(&sent(Arctis7, AutoOff(90)), &[&[6, 0x51, 90], &[6, 9]]);
        starts(&sent(Arctis7Plus, AutoOff(5)), &[&[0, 0xa3, 5]]);
        starts(&sent(Nova5, AutoOff(0)), &[&[0, 0xa3, 0]]);
        starts(&sent(NovaPro, AutoOff(60)), &[&[6, 0xc1, 6], &[6, 9]]);
        starts(&sent(CloudAlpha, AutoOff(20)), &[&[0x21, 0xbb, 0x12, 20]]);
        let start = [6, 0x10, 0x80, 5, 0x5a, 0x0c, 0, 0x82, 0x2c, 1, 0];
        starts(&sent(Maxwell, AutoOff(0)), &[&start]);
        // 240 minutes is 14,400 seconds, 0x3840.
        let four_hours = [&start[..], &[1, 0, 0x40, 0x38, 1, 0, 0x40, 0x38]].concat();
        starts(&sent(Maxwell, AutoOff(240)), &[&four_hours]);
        // The Nova 7 can lose its dongle over this, so it is never sent.
        for (protocol, minutes) in [(Nova7, 0), (Nova7, 30), (Nova3, 0), (Arctis1, 7)] {
            assert!(protocol.auto_off_reports(minutes).is_none());
        }
    }

    #[test]
    fn equaliser_reports_match_headsetcontrol() {
        let gains = vec![6, 4, -3, 0, 0, 0, 0, 0, 0, -10];
        let value = || CapabilityValue::Equalizer(gains.clone());
        let raw = [32, 28, 14, 20, 20, 20, 20, 20, 20, 0];
        starts(&sent(Nova7, value()), &[&[&[0, 0x33], &raw[..]].concat()]);
        starts(
            &sent(NovaPro, value()),
            &[&[6, 0x2e, 4], &[6, 9], &[&[6, 0x33], &raw[..]].concat()],
        );
        let seven = &sent(Arctis7Plus, value())[0];
        assert_eq!(seven[2..12], [36, 32, 18, 24, 24, 24, 24, 24, 24, 4]);
        let five = sent(Nova5, value());
        assert_eq!(five.len(), 3);
        assert_eq!(five[0].len(), 64);
        assert_eq!(five[0][2..8], [0x20, 0, 4, 32, 0x86, 5]);
        assert_eq!(five[0][14..20], [0x7d, 0, 1, 14, 0x86, 5]);
        assert_eq!(five[0][56..62], [0x80, 0x3e, 5, 0, 0x86, 5]);
        // A flat outer band is a plain peak.
        assert_eq!(
            sent(Nova5, CapabilityValue::Equalizer(vec![0; 10]))[0][4],
            1
        );
        assert!(Nova7.equalizer_reports(&[11; 10]).is_none());
        assert!(Nova7.equalizer_reports(&[0; 9]).is_none());
        assert!(Nova3.equalizer_reports(&[0; 10]).is_none());
    }

    #[test]
    fn batteries_read_as_headsetcontrol_reads_them() {
        let one = |p, q: &[u8], a: &[u8]| battery(p, vec![(q.to_vec(), vec![a.to_vec()])]);
        let off = |r| assert!(matches!(r, Err(HeadsetError::NoReply)));
        assert_eq!(
            one(Arctis1, &[6, 0x12], &[6, 0x12, 3, 72, 0, 0, 0, 0]).unwrap(),
            is(Some(72), false)
        );
        off(one(Arctis1, &[6, 0x12], &[6, 0x12, 1, 0, 0, 0, 0, 0]));
        assert_eq!(
            one(Arctis7, &[6, 0x18], &[6, 0x18, 55, 0]).unwrap(),
            is(Some(55), false)
        );
        assert_eq!(
            one(Arctis7Plus, &[0, 0xb0], &[0xb0, 3, 3, 1, 0, 0]).unwrap(),
            is(Some(75), true)
        );
        off(one(Arctis7Plus, &[0, 0xb0], &[0xb0, 1, 3, 0, 0, 0]));
        assert_eq!(
            one(Nova7, &[0, 0xb0], &[0xb0, 0, 4, 3, 0, 0]).unwrap(),
            is(Some(100), false)
        );
        off(one(Nova7, &[0, 0xb0], &[0xb0, 0, 4, 0, 0, 0]));
        assert_eq!(
            one(Nova5, &[0, 0xb0], &[0xb0, 3, 0, 61, 1, 0]).unwrap(),
            is(Some(61), true)
        );
        off(one(Nova5, &[0, 0xb0], &[0xb0, 2, 0, 61, 0, 0]));
        let mut pro = padded(&[6, 0xb0, 0, 0, 0, 0, 4], 31);
        pro[15] = 8;
        let ask = padded(&[6, 0xb0], 31);
        assert_eq!(one(NovaPro, &ask, &pro).unwrap(), is(Some(50), false));
        pro[15] = 1;
        off(one(NovaPro, &ask, &pro));
        // Silence is a headset out of reach.
        off(battery(Nova7, vec![(vec![0, 0xb0], vec![])]));
        assert_eq!(battery(Nova3, vec![]).unwrap(), None);
    }

    #[test]
    fn hyperx_batteries() {
        let q = |c: u8| padded(&[0x21, 0xbb, c], 31);
        let a = |c: u8, v: u8| padded(&[0x21, 0xbb, c, v], 20);
        let read = |charging: u8| {
            let mut script = vec![
                // A late answer to another question is skipped.
                (q(3), vec![a(0x0b, 9), a(3, 2)]),
                (q(0x0c), vec![a(0x0c, charging)]),
            ];
            if charging == 0 {
                script.push((q(0x0b), vec![a(0x0b, 64)]));
            }
            battery(CloudAlpha, script).unwrap()
        };
        assert_eq!(read(0), is(Some(64), false));
        assert_eq!(read(1), is(None, true));
        assert!(matches!(
            battery(CloudAlpha, vec![(q(3), vec![a(3, 1)])]),
            Err(HeadsetError::NoReply)
        ));

        let flight = |mv: u16| {
            let [hi, lo] = mv.to_be_bytes();
            battery(
                CloudFlight,
                vec![(
                    padded(&[0x21, 0xff, 5], 20),
                    vec![padded(&[0x21, 0xff, 5, hi, lo], 20)],
                )],
            )
        };
        assert_eq!(flight(4000).unwrap(), is(Some(100), false));
        assert_eq!(flight(3000).unwrap(), is(Some(4), false));
        assert_eq!(flight(4200).unwrap(), is(None, true));
        assert!(matches!(flight(0), Err(HeadsetError::NoReply)));
        // The fit rises all the way, near enough, and stays a percentage.
        let middle = flight_percent(3800);
        assert!((30..70).contains(&middle), "{middle}");
    }

    #[test]
    fn the_maxwell_is_asked_for_an_input_report() {
        let q = padded(&[6, 7, 0x80, 5, 0x5a, 3, 0, 0xd6, 0x0c], 62);
        let on = padded(&[1, 0, 0xd6, 0x0c, 0, 0, 88], 61);
        assert_eq!(
            battery(Maxwell, vec![(q.clone(), vec![on])]).unwrap(),
            is(Some(88), false)
        );
        assert!(matches!(
            battery(Maxwell, vec![(q, vec![padded(&[], 61)])]),
            Err(HeadsetError::NoReply)
        ));
    }

    #[test]
    fn shows_what_was_set_and_nothing_before_that() {
        let h = headset(Nova5, vec![]);
        let caps = h.state(&Remembered::default());
        assert!(matches!(
            caps[0],
            CapabilityState::Sidetone {
                percent: None,
                levels: 10
            }
        ));
        assert!(
            matches!(&caps[1], CapabilityState::Equalizer { bands, min: -10, max: 10 }
                if bands.iter().all(|b| b.db.is_none()))
        );
        let remembered: Remembered = [
            ("sidetone".to_string(), 4),
            ("auto_off".to_string(), 7),
            ("eq_0".to_string(), 97),
            ("eq_1".to_string(), 900),
        ]
        .into_iter()
        .collect();
        let caps = h.state(&remembered);
        assert!(matches!(
            caps[0],
            CapabilityState::Sidetone {
                percent: Some(40),
                ..
            }
        ));
        assert!(matches!(&caps[1], CapabilityState::Equalizer { bands, .. }
            if bands[0].db == Some(-3) && bands[1].db.is_none()));
        // Not a time this headset is offered.
        assert!(matches!(
            caps[2],
            CapabilityState::AutoOff { minutes: None, .. }
        ));
    }

    #[test]
    fn picks_the_documented_collection() {
        let paths = |list: &[DeviceInterface], p| -> Vec<String> {
            collections(list, p)
                .iter()
                .map(|i| i.path.clone())
                .collect()
        };
        let list = [
            at(0x0c, 1, 3),
            at(0xffc0, 1, 4),
            at(0xffc0, 1, 3),
            at(0xff43, 0x202, 5),
        ];
        assert_eq!(paths(&list, Nova7), ["ffc0-1-3"]);
        assert_eq!(paths(&list, Nova3), ["ffc0-1-4"]);
        assert_eq!(paths(&list, Arctis7), ["ff43-202-5"]);
        assert_eq!(paths(&list, CloudAlpha).len(), 3);
        assert!(paths(&list, Maxwell).is_empty());
        // Browsers don't number interfaces: one collection of the maker's own, or none.
        assert_eq!(
            paths(&[at(0x0c, 1, -1), at(0xff00, 1, -1)], NovaPro),
            ["ff00-1--1"]
        );
        assert!(paths(&[at(0xff01, 1, -1), at(0xff00, 1, -1)], NovaPro).is_empty());
    }

    #[test]
    fn tries_each_collection_until_one_answers() {
        let q = padded(&[0x21, 0xff, 5], 20);
        let list = [at(0xff00, 1, 0), at(0xff90, 1, 0)];
        let open = |answers: bool| {
            let q = q.clone();
            move |i: &DeviceInterface| {
                let reply = padded(&[0x21, 0xff, 5, 0x0f, 0xa0], 20);
                let replies = if answers && i.usage_page == 0xff90 {
                    vec![reply]
                } else {
                    vec![]
                };
                Ok(MockTransport::new(vec![(q.clone(), replies)]))
            }
        };
        let h = Headset::find(&list, CloudFlight, open(true)).unwrap();
        assert_eq!(h.unwrap().battery, is(Some(100), false));
        assert!(matches!(
            Headset::find(&list, CloudFlight, open(false)),
            Err(HeadsetError::NoReply)
        ));
        assert!(Headset::find(&[], CloudFlight, open(true))
            .unwrap()
            .is_none());
    }
}
