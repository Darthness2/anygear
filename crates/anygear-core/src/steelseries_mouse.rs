//! SteelSeries mice: DPI steps, polling rate and battery.
//!
//! These mice take short output reports (report ID 0) on one of their interfaces and never say
//! what they are set to, so AnyGear remembers what it last set. Each model speaks one of the
//! protocols below, named in `definitions/steelseries/mice.tsv`. A change is the setting's
//! command and value, then a command that saves it in the mouse. Facts come from rivalcfg 4.17.0
//! (WTFPL, <https://github.com/flozz/rivalcfg>), no code copied; the tests compare every
//! protocol's reports with the ones rivalcfg makes (`tests/fixtures/steelseries_mice.tsv`).
//!
//! Older mice have two DPI steps, each with its own command. Newer ones take up to five in one
//! report: how many, which one to use, then a value for each. Those values are the sensor's own
//! numbers, looked up in a table or counted from the lowest DPI.
//!
//! Lighting, buttons and the sleep timer aren't done. Never tried by AnyGear on a real one.

use std::fmt;
use std::io;
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue};
use crate::clock;
use crate::device::DeviceInterface;
use crate::store::Remembered;
use crate::transport::Transport;

pub const VENDOR_ID: u16 = 0x1038;

pub const MAX_STEPS: usize = 5;
/// What the mouse needs after each command.
const PAUSE: Duration = Duration::from_millis(50);
const ANSWER_WAIT: Duration = Duration::from_millis(200);

/// How a DPI becomes the number the sensor takes.
#[derive(Debug, PartialEq, Eq)]
enum Scale {
    /// Only these: DPI and number.
    Only(&'static [(u16, u8)]),
    /// A number for every 100 DPI, from the first DPI up.
    Table(u16, &'static [u8]),
    /// From, to, every, and the first DPI's number, counting up by one.
    Even(u16, u16, u16, u16),
}

/// How the steps are laid out after their count and the selected one.
#[derive(Debug, PartialEq, Eq)]
enum Layout {
    /// One byte each.
    Bytes,
    /// Two bytes each, little-endian.
    Words,
    /// X then Y for each step.
    Pairs,
    /// Every X, then every Y, both padded to five.
    XThenY,
}

#[derive(Debug, PartialEq, Eq)]
enum Steps {
    /// Two steps: a command for each, and what follows the value.
    Two([&'static [u8]; 2], &'static [u8]),
    /// Up to five in one command.
    Several {
        command: &'static [u8],
        /// The number of the first step when saying which one to use.
        first: u8,
        layout: Layout,
        /// The count is sent as that many set bits.
        bits: bool,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum Battery {
    /// The percentage, then a charging flag in the third byte.
    Percent,
    /// Second byte: twentieths plus one, and the top bit while charging.
    Twentieths,
}

/// How one family of mice is spoken to.
#[derive(Debug, PartialEq, Eq)]
pub struct Protocol {
    pub name: &'static str,
    interface: i32,
    scale: Scale,
    steps: Steps,
    rate: &'static [u8],
    /// The numbers for 125, 250, 500 and 1000 Hz.
    rates: [u8; 4],
    save: &'static [u8],
    /// Reports are padded to this length after the report ID; 0 for as long as they are.
    padded: usize,
    battery: Option<(&'static [u8], Battery)>,
    /// Reached through its 2.4 GHz dongle, so it may be asleep.
    wireless: bool,
}

const HZ: [u16; 4] = [125, 250, 500, 1000];
const COUNTED_DOWN: [u8; 4] = [4, 3, 2, 1];
const COUNTED_DOWN_TO_0: [u8; 4] = [3, 2, 1, 0];

/// TrueMove Core, from 200 DPI.
const CORE: &[u8] = &[
    4, 6, 8, 11, 13, 15, 18, 20, 22, 25, 27, 29, 32, 34, 36, 39, 41, 43, 46, 48, 50, 52, 55, 57,
    59, 62, 64, 66, 69, 71, 73, 76, 78, 80, 83, 85, 87, 90, 92, 94, 97, 99, 101, 104, 106, 108,
    111, 113, 115, 118, 120, 122, 125, 127, 129, 132, 134, 136, 139, 141, 143, 146, 148, 150, 153,
    155, 157, 160, 162, 164, 167, 169, 171, 173, 176, 178, 180, 183, 185, 188, 190, 192, 195, 197,
];
/// The PMW3326 has the first 71 of the same numbers, up to 7200 DPI.
const PMW3326: &[u8] = CORE.split_at(71).0;
/// TrueMove Air, from 100 DPI.
const AIR: &[u8] = &[
    0, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 16, 17, 18, 19, 20, 22, 23, 24, 25, 26, 27, 29, 30,
    31, 32, 33, 35, 37, 38, 39, 40, 41, 42, 44, 45, 46, 47, 48, 50, 51, 52, 53, 54, 56, 57, 58, 59,
    60, 62, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 86, 87, 88,
    89, 90, 92, 93, 94, 95, 96, 98, 99, 100, 101, 102, 104, 105, 106, 107, 108, 110, 111, 112, 113,
    114, 116, 117, 118, 119, 120, 122, 123, 124, 125, 126, 128, 129, 130, 131, 132, 134, 135, 136,
    137, 138, 140, 141, 142, 143, 144, 146, 147, 148, 149, 150, 152, 153, 154, 155, 156, 158, 159,
    160, 161, 162, 164, 165, 166, 167, 168, 170, 171, 172, 173, 174, 176, 177, 178, 179, 180, 181,
    182, 183, 184, 185, 186, 187, 188, 189, 191, 192, 194, 195, 196, 197, 198, 199, 201, 202, 203,
    204, 205, 207, 208, 209, 210, 211, 213, 214,
];

/// Rival 100 and its kin.
const PLAIN: Protocol = Protocol {
    name: "rival-100",
    interface: 0,
    scale: Scale::Only(&[
        (250, 8),
        (500, 7),
        (1000, 6),
        (1250, 5),
        (1500, 4),
        (1750, 3),
        (2000, 2),
        (4000, 1),
    ]),
    steps: Steps::Two([&[0x03, 0x01], &[0x03, 0x02]], &[]),
    rate: &[0x04, 0x00],
    rates: COUNTED_DOWN,
    save: &[0x09, 0x00],
    padded: 0,
    battery: None,
    wireless: false,
};

const RIVAL_650: Protocol = Protocol {
    name: "rival-650",
    scale: Scale::Even(100, 12000, 100, 0),
    steps: Steps::Two([&[0x15, 0x01], &[0x15, 0x02]], &[]),
    rate: &[0x17],
    save: &[0x09],
    battery: Some((&[0xaa, 0x01], Battery::Percent)),
    ..PLAIN
};

const AEROX_5: Protocol = Protocol {
    name: "aerox-5",
    interface: 3,
    scale: Scale::Table(100, AIR),
    steps: Steps::Several {
        command: &[0x2d],
        first: 0,
        layout: Layout::Bytes,
        bits: false,
    },
    rate: &[0x2b],
    save: &[0x11, 0x00],
    ..PLAIN
};

const RIVAL_3_WIRELESS: Protocol = Protocol {
    name: "rival-3-wireless",
    interface: 3,
    scale: Scale::Table(100, AIR),
    steps: Steps::Several {
        command: &[0x20],
        first: 1,
        layout: Layout::Words,
        bits: false,
    },
    rate: &[0x17],
    rates: COUNTED_DOWN_TO_0,
    save: &[0x09],
    battery: Some((&[0xaa, 0x01], Battery::Percent)),
    wireless: true,
    ..PLAIN
};

static PROTOCOLS: &[Protocol] = &[
    PLAIN,
    Protocol {
        name: "rival-300",
        scale: Scale::Even(50, 6500, 50, 1),
        ..PLAIN
    },
    Protocol {
        name: "sensei-raw",
        scale: Scale::Even(90, 5670, 90, 1),
        ..PLAIN
    },
    Protocol {
        name: "kana-v2",
        scale: Scale::Only(&[
            (400, 8),
            (800, 7),
            (1200, 6),
            (1600, 5),
            (2000, 4),
            (2400, 3),
            (3200, 2),
            (4000, 1),
        ]),
        ..PLAIN
    },
    Protocol {
        name: "kinzu-v2",
        scale: Scale::Only(&[(400, 4), (800, 3), (1600, 2), (3200, 1)]),
        ..PLAIN
    },
    Protocol {
        name: "rival-110",
        scale: Scale::Table(200, PMW3326),
        padded: 32,
        ..PLAIN
    },
    Protocol {
        name: "rival-310",
        scale: Scale::Even(100, 12000, 100, 0),
        steps: Steps::Two([&[0x53, 0x00, 0x01], &[0x53, 0x00, 0x02]], &[0x00, 0x42]),
        rate: &[0x54, 0x00],
        save: &[0x59, 0x00],
        ..PLAIN
    },
    Protocol {
        name: "rival-600",
        scale: Scale::Even(100, 12000, 100, 0),
        steps: Steps::Two([&[0x03, 0x00, 0x01], &[0x03, 0x00, 0x02]], &[0x00, 0x42]),
        ..PLAIN
    },
    RIVAL_650,
    Protocol {
        name: "rival-650-wireless",
        wireless: true,
        ..RIVAL_650
    },
    Protocol {
        name: "rival-3",
        interface: 3,
        scale: Scale::Table(200, CORE),
        steps: Steps::Several {
            command: &[0x0b, 0x00],
            first: 1,
            layout: Layout::Bytes,
            bits: false,
        },
        ..PLAIN
    },
    Protocol {
        name: "rival-3-gen-2",
        scale: Scale::Table(200, CORE),
        steps: Steps::Several {
            command: &[0x34],
            first: 1,
            layout: Layout::Pairs,
            bits: false,
        },
        ..AEROX_5
    },
    RIVAL_3_WIRELESS,
    Protocol {
        name: "rival-3-wireless-gen-2",
        steps: Steps::Several {
            command: &[0x2c],
            first: 1,
            layout: Layout::XThenY,
            bits: false,
        },
        ..RIVAL_3_WIRELESS
    },
    Protocol {
        name: "aerox-3",
        scale: Scale::Table(200, CORE),
        steps: Steps::Several {
            command: &[0x2d],
            first: 1,
            layout: Layout::Bytes,
            bits: false,
        },
        ..AEROX_5
    },
    AEROX_5,
    Protocol {
        name: "rival-5",
        interface: 0,
        ..AEROX_5
    },
    // The wireless Aerox and Prime mice, by cable and through their dongle.
    Protocol {
        name: "aerox-wired",
        rates: COUNTED_DOWN_TO_0,
        battery: Some((&[0x92], Battery::Twentieths)),
        ..AEROX_5
    },
    Protocol {
        name: "aerox-wireless",
        steps: Steps::Several {
            command: &[0x6d],
            first: 0,
            layout: Layout::Bytes,
            bits: false,
        },
        rate: &[0x6b],
        rates: COUNTED_DOWN_TO_0,
        save: &[0x51, 0x00],
        battery: Some((&[0xd2], Battery::Twentieths)),
        wireless: true,
        ..AEROX_5
    },
    Protocol {
        name: "prime",
        scale: Scale::Even(50, 18000, 50, 1),
        steps: Steps::Several {
            command: &[0x61],
            first: 0,
            layout: Layout::Words,
            bits: false,
        },
        rate: &[0x5d],
        save: &[0x59],
        ..PLAIN
    },
    Protocol {
        name: "prime-mini",
        scale: Scale::Even(50, 18000, 50, 1),
        steps: Steps::Several {
            command: &[0x2d],
            first: 0,
            layout: Layout::Words,
            bits: false,
        },
        ..AEROX_5
    },
    Protocol {
        name: "sensei-ten",
        scale: Scale::Even(50, 18000, 50, 1),
        steps: Steps::Several {
            command: &[0x55, 0x00],
            first: 1,
            layout: Layout::Words,
            bits: true,
        },
        rate: &[0x54, 0x00],
        save: &[0x59, 0x00],
        ..PLAIN
    },
];

/// A line of `definitions/steelseries/mice.tsv`: product ID, name and protocol.
pub fn parse_line(line: &str) -> Option<(u16, String, &'static Protocol)> {
    if line.starts_with('#') {
        return None;
    }
    let mut fields = line.split('\t');
    let pid = u16::from_str_radix(fields.next()?.trim(), 16).ok()?;
    let name = fields.next()?.trim();
    let protocol = fields.next()?.trim();
    let protocol = PROTOCOLS.iter().find(|p| p.name == protocol)?;
    (!name.is_empty()).then(|| (pid, name.to_string(), protocol))
}

impl Scale {
    /// The lowest and highest DPI, and the step between them (1 when they are uneven).
    fn range(&self) -> (u16, u16, u16) {
        match self {
            Scale::Only(list) => (
                list.first().map_or(0, |(d, _)| *d),
                list.last().map_or(0, |(d, _)| *d),
                1,
            ),
            Scale::Table(min, table) => (*min, min + 100 * (table.len() as u16 - 1), 100),
            Scale::Even(min, max, step, _) => (*min, *max, *step),
        }
    }

    fn number(&self, dpi: u16) -> Option<u16> {
        let (min, max, step) = self.range();
        if !(min..=max).contains(&dpi) || !(dpi - min).is_multiple_of(step) {
            return None;
        }
        let place = (dpi - min) / step;
        match self {
            Scale::Only(list) => list
                .iter()
                .find(|(d, _)| *d == dpi)
                .map(|(_, n)| u16::from(*n)),
            Scale::Table(_, table) => table.get(usize::from(place)).map(|n| u16::from(*n)),
            Scale::Even(_, _, _, first) => Some(first + place),
        }
    }
}

impl Protocol {
    pub fn has_battery(&self) -> bool {
        self.battery.is_some()
    }

    pub fn dpi_range(&self) -> (u16, u16) {
        let (min, max, _) = self.scale.range();
        (min, max)
    }

    pub fn rate_ok(&self, hz: u16) -> bool {
        HZ.contains(&hz)
    }

    pub fn steps_ok(&self, steps: &[u16], selected: u8) -> bool {
        self.dpi_reports(steps, selected).is_some()
    }

    fn report(&self, parts: &[&[u8]]) -> Vec<u8> {
        let mut r = vec![0];
        r.extend(parts.concat());
        if r.len() <= self.padded {
            r.resize(self.padded + 1, 0);
        }
        r
    }

    /// The reports that set these steps, or `None` when the mouse doesn't take them.
    fn dpi_reports(&self, steps: &[u16], selected: u8) -> Option<Vec<Vec<u8>>> {
        let numbers: Vec<u16> = steps
            .iter()
            .map(|d| self.scale.number(*d))
            .collect::<Option<_>>()?;
        match &self.steps {
            Steps::Two(commands, after) => (numbers.len() == 2).then(|| {
                commands
                    .iter()
                    .zip(&numbers)
                    .map(|(command, n)| self.report(&[command, &[*n as u8], after]))
                    .collect()
            }),
            Steps::Several {
                command,
                first,
                layout,
                bits,
            } => {
                let n = numbers.len();
                if !(1..=MAX_STEPS).contains(&n) || usize::from(selected) >= n {
                    return None;
                }
                let count = if *bits { 0xff >> (8 - n) } else { n as u8 };
                let bytes = numbers.iter().map(|n| *n as u8);
                let values: Vec<u8> = match layout {
                    Layout::Bytes => bytes.collect(),
                    Layout::Words => numbers.iter().flat_map(|n| n.to_le_bytes()).collect(),
                    Layout::Pairs => bytes.flat_map(|b| [b, b]).collect(),
                    Layout::XThenY => {
                        let mut one: Vec<u8> = bytes.collect();
                        one.resize(MAX_STEPS, 0);
                        one.repeat(2)
                    }
                };
                Some(vec![self.report(&[
                    command,
                    &[count, selected + first],
                    &values,
                ])])
            }
        }
    }

    fn rate_report(&self, hz: u16) -> Option<Vec<u8>> {
        let i = HZ.iter().position(|h| *h == hz)?;
        Some(self.report(&[self.rate, &[self.rates[i]]]))
    }
}

#[derive(Debug)]
pub enum MouseError {
    Io(io::Error),
    /// Asleep, off or out of reach of its dongle.
    NoReply,
    Invalid,
}

impl fmt::Display for MouseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "could not talk to the mouse: {e}"),
            Self::NoReply => write!(
                f,
                "the mouse didn't answer; move it to wake it, then try again"
            ),
            Self::Invalid => write!(f, "that value isn't one this mouse takes"),
        }
    }
}

impl From<io::Error> for MouseError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The collection the mouse takes its settings on: on its interface, the maker's own if Windows
/// lists several. Where interfaces have no numbers (browsers), the maker's own collection if
/// there is just one, so nothing is sent to a guess.
pub fn collection<'a>(
    interfaces: &'a [DeviceInterface],
    protocol: &Protocol,
) -> Option<&'a DeviceInterface> {
    let own = |i: &&DeviceInterface| i.usage_page >= 0xff00;
    if interfaces.iter().any(|i| i.interface_number >= 0) {
        let mut there = interfaces
            .iter()
            .filter(|i| i.interface_number == protocol.interface);
        return there.clone().find(own).or_else(|| there.next());
    }
    let mut own = interfaces.iter().filter(own);
    own.next().filter(|_| own.next().is_none())
}

fn send<T: Transport>(t: &T, report: &[u8]) -> Result<(), MouseError> {
    t.write(report)?;
    clock::sleep(PAUSE);
    Ok(())
}

/// The battery's percentage (if it makes sense) and whether it is charging. `NoReply` from a
/// mouse that is asleep.
fn battery<T: Transport>(
    t: &T,
    protocol: &Protocol,
) -> Result<Option<(Option<u8>, bool)>, MouseError> {
    let Some((command, kind)) = &protocol.battery else {
        return Ok(None);
    };
    // What the mouse sent before the question isn't the answer.
    while t.read(Duration::ZERO)?.is_some() {}
    send(t, &protocol.report(&[command]))?;
    let r = t.read(ANSWER_WAIT)?.ok_or(MouseError::NoReply)?;
    let (percent, charging) = match (kind, &r[..]) {
        (Battery::Percent, [percent, _, charging, ..]) => (Some(*percent), *charging != 0),
        (Battery::Twentieths, [_, b, ..]) => (
            (b & 0x7f).checked_sub(1).and_then(|n| n.checked_mul(5)),
            b & 0x80 != 0,
        ),
        _ => return Err(MouseError::NoReply),
    };
    Ok(Some((percent.filter(|p| *p <= 100), charging)))
}

pub fn read_all<T: Transport>(
    t: &T,
    protocol: &Protocol,
    remembered: &Remembered,
) -> Result<Vec<CapabilityState>, MouseError> {
    let mut caps = Vec::new();
    match battery(t, protocol) {
        Ok(Some((percent, charging))) => caps.push(CapabilityState::Battery { percent, charging }),
        Ok(None) => {}
        // By cable the mouse is there, whatever its battery says.
        Err(MouseError::NoReply) if !protocol.wireless => {}
        Err(e) => return Err(e),
    }
    let (min, max, step) = protocol.scale.range();
    let count = remembered.get("dpi_steps").copied().unwrap_or(0);
    let stages: Vec<u16> = (1..=count.min(MAX_STEPS as u16))
        .filter_map(|i| remembered.get(&format!("dpi_step_{i}")).copied())
        .collect();
    let selected = remembered.get("dpi_selected").map_or(0, |s| *s as u8);
    // Anything odd in the file counts as nothing remembered.
    let known = protocol.steps_ok(&stages, selected);
    caps.push(CapabilityState::DpiStages {
        stages: if known { stages } else { Vec::new() },
        default: if known { selected } else { 0 },
        shift: 0,
        min,
        max,
        step,
        choices: match &protocol.scale {
            Scale::Only(list) => list.iter().map(|(d, _)| *d).collect(),
            _ => Vec::new(),
        },
        fixed: matches!(protocol.steps, Steps::Two(..)),
    });
    caps.push(CapabilityState::PollingRate {
        hz: remembered
            .get("polling_rate")
            .copied()
            .filter(|hz| HZ.contains(hz)),
        choices: HZ.to_vec(),
        changeable: true,
    });
    Ok(caps)
}

/// Makes a change and saves it in the mouse. Returns what to remember.
pub fn apply<T: Transport>(
    t: &T,
    protocol: &Protocol,
    value: &CapabilityValue,
) -> Result<Vec<(String, u16)>, MouseError> {
    let (reports, remember) = match value {
        CapabilityValue::DpiStages {
            stages, default, ..
        } => {
            let mut remember = vec![
                ("dpi_steps".to_string(), stages.len() as u16),
                ("dpi_selected".to_string(), u16::from(*default)),
            ];
            remember.extend(
                stages
                    .iter()
                    .enumerate()
                    .map(|(i, dpi)| (format!("dpi_step_{}", i + 1), *dpi)),
            );
            (protocol.dpi_reports(stages, *default), remember)
        }
        CapabilityValue::PollingRate(hz) => (
            protocol.rate_report(*hz).map(|r| vec![r]),
            vec![("polling_rate".to_string(), *hz)],
        ),
        _ => (None, Vec::new()),
    };
    let reports = reports.ok_or(MouseError::Invalid)?;
    // A dongle takes commands for a sleeping mouse and loses them, so check it's awake first.
    if protocol.wireless {
        battery(t, protocol)?;
    }
    for report in &reports {
        send(t, report)?;
    }
    send(t, &protocol.report(&[protocol.save]))?;
    Ok(remember)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    const FIXTURE: &str = include_str!("../../../tests/fixtures/steelseries_mice.tsv");

    fn protocol(name: &str) -> &'static Protocol {
        PROTOCOLS.iter().find(|p| p.name == name).unwrap()
    }

    fn stages(stages: &[u16], default: u8) -> CapabilityValue {
        CapabilityValue::DpiStages {
            stages: stages.to_vec(),
            default,
            shift: 0,
        }
    }

    #[test]
    fn every_protocol_sends_what_rivalcfg_sends() {
        let mut seen = std::collections::BTreeMap::<&str, usize>::new();
        for line in FIXTURE.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = line.split('\t').collect();
            let p = protocol(f[0]);
            *seen.entry(p.name).or_default() += 1;
            let want: Vec<Vec<u8>> = f[3]
                .split(',')
                .filter(|r| !r.is_empty())
                .map(|r| {
                    r.split(' ')
                        .map(|b| u8::from_str_radix(b, 16).unwrap())
                        .collect()
                })
                .collect();
            let got = match f[1] {
                "interface" => {
                    assert_eq!(p.interface.to_string(), f[2], "{line}");
                    continue;
                }
                "dpi" => {
                    let (list, selected) = f[2].split_once('/').unwrap();
                    let list: Vec<u16> = list.split(',').map(|d| d.parse().unwrap()).collect();
                    p.dpi_reports(&list, selected.parse().unwrap()).unwrap()
                }
                "rate" => vec![p.rate_report(f[2].parse().unwrap()).unwrap()],
                "save" => vec![p.report(&[p.save])],
                "battery" => vec![p.report(&[p.battery.as_ref().unwrap().0])],
                other => panic!("{other}"),
            };
            assert_eq!(got, want, "{line}");
        }
        assert_eq!(seen.len(), PROTOCOLS.len());
        for p in PROTOCOLS {
            // The website's list and scripts/evidence.mjs tell a battery by the protocol's name.
            let named = ["wireless", "wired"].iter().any(|w| p.name.contains(w))
                || p.name.starts_with("rival-650");
            assert_eq!(p.has_battery(), named, "{}", p.name);
            // Interface, at least one DPI line, four rates, save, and battery where it has one.
            assert!(
                seen[p.name] >= 7 + usize::from(p.has_battery()),
                "{}",
                p.name
            );
        }
    }

    #[test]
    fn dpis_the_mouse_lacks_are_refused() {
        let p = protocol("rival-100");
        assert!(p.steps_ok(&[250, 4000], 0));
        for bad in [&[800, 1600][..], &[1000], &[1000, 1250, 1500]] {
            assert!(!p.steps_ok(bad, 0), "{bad:?}");
        }
        let p = protocol("aerox-3");
        assert!(p.steps_ok(&[200, 8500], 1));
        assert!(!p.steps_ok(&[200, 8500], 2));
        for bad in [&[100][..], &[8600], &[250], &[], &[400; 6]] {
            assert!(!p.steps_ok(bad, 0), "{bad:?}");
        }
        assert_eq!(protocol("aerox-5").dpi_range(), (100, 18000));
        assert_eq!(protocol("rival-110").dpi_range(), (200, 7200));
        // The highest DPI still fits in the byte it is sent in.
        for p in PROTOCOLS {
            let n = p.scale.number(p.dpi_range().1).unwrap();
            let words = matches!(
                p.steps,
                Steps::Several {
                    layout: Layout::Words,
                    ..
                }
            );
            assert!(words || n < 256, "{}", p.name);
        }
    }

    #[test]
    fn a_change_is_sent_saved_and_remembered() {
        let p = protocol("rival-3");
        let t = MockTransport::new(vec![
            (vec![0, 0x0b, 0, 2, 2, 0x12, 0x24], vec![]),
            (vec![0, 0x09, 0], vec![]),
        ]);
        let kept = apply(&t, p, &stages(&[800, 1600], 1)).unwrap();
        assert!(t.finished());
        let remembered: Remembered = kept.into_iter().collect();
        let caps = read_all(&MockTransport::new(vec![]), p, &remembered).unwrap();
        assert!(
            matches!(&caps[0], CapabilityState::DpiStages { stages, default: 1, fixed: false, .. }
                if stages == &[800, 1600])
        );
        assert!(matches!(
            caps[1],
            CapabilityState::PollingRate { hz: None, .. }
        ));
    }

    #[test]
    fn nothing_is_claimed_before_anygear_sets_it() {
        let caps = read_all(
            &MockTransport::new(vec![]),
            protocol("kinzu-v2"),
            &Remembered::new(),
        )
        .unwrap();
        assert!(
            matches!(&caps[0], CapabilityState::DpiStages { stages, choices, fixed: true, .. }
                if stages.is_empty() && choices == &[400, 800, 1600, 3200])
        );
        assert!(matches!(
            caps[1],
            CapabilityState::PollingRate { hz: None, .. }
        ));
    }

    #[test]
    fn a_sleeping_wireless_mouse_is_not_written_to() {
        let p = protocol("aerox-wireless");
        let t = MockTransport::new(vec![(vec![0, 0xd2], vec![])]);
        assert!(matches!(
            apply(&t, p, &CapabilityValue::PollingRate(500)),
            Err(MouseError::NoReply)
        ));
        assert_eq!(t.writes.lock().unwrap().len(), 1);
        let t = MockTransport::new(vec![
            (vec![0, 0xd2], vec![vec![0xd2, 0x80 | 17]]),
            (vec![0, 0x6b, 1], vec![vec![0; 64]]),
            (vec![0, 0x51, 0], vec![vec![0; 64]]),
        ]);
        apply(&t, p, &CapabilityValue::PollingRate(500)).unwrap();
        assert!(t.finished());
    }

    #[test]
    fn reads_both_kinds_of_battery() {
        let level = |name: &str, command: Vec<u8>, reply: Vec<u8>| {
            battery(
                &MockTransport::new(vec![(command, vec![reply])]),
                protocol(name),
            )
            .unwrap()
        };
        assert_eq!(
            level("aerox-wired", vec![0, 0x92], vec![0x92, 0x80 | 17]),
            Some((Some(80), true))
        );
        assert_eq!(
            level("aerox-wired", vec![0, 0x92], vec![0x92, 0]),
            Some((None, false))
        );
        assert_eq!(
            level("rival-3-wireless", vec![0, 0xaa, 1], vec![64, 0, 0]),
            Some((Some(64), false))
        );
        assert_eq!(battery(&MockTransport::new(vec![]), &PLAIN).unwrap(), None);
    }

    #[test]
    fn settings_go_to_the_right_collection() {
        let i = |interface_number, usage_page, path: &str| DeviceInterface {
            usage_page,
            usage: 1,
            interface_number,
            path: path.into(),
        };
        let mouse = [i(0, 1, "mouse"), i(3, 0x0c, "media"), i(3, 0xffc0, "own")];
        let at = |list: &[DeviceInterface], name| {
            collection(list, protocol(name)).map(|i| i.path.clone())
        };
        assert_eq!(at(&mouse, "aerox-3").as_deref(), Some("own"));
        assert_eq!(at(&mouse, "rival-100").as_deref(), Some("mouse"));
        assert_eq!(at(&mouse[..1], "aerox-3"), None);
        let web = [i(-1, 1, "mouse"), i(-1, 0xffc0, "own")];
        assert_eq!(at(&web, "aerox-3").as_deref(), Some("own"));
        assert_eq!(
            at(&[i(-1, 0xffc0, "a"), i(-1, 0xffc1, "b")], "aerox-3"),
            None
        );
    }
}
