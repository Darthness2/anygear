//! MOZA wheel bases: rotation range and force feedback strength.
//!
//! The base is a game controller over HID, but takes its settings on a serial port of the same
//! USB device (115200 baud). A message is `7E, length of what follows the next two bytes, group,
//! device, setting, value (big-endian), checksum`, the checksum being 13 plus every byte before
//! it. The base is device 0x13. Group 0x28 reads one of its settings and 0x29 writes one; the
//! answer carries the group with bit 7 set and the device's halves swapped (0x31). A read still
//! carries a value's worth of zeros.
//!
//! | Setting | Value |
//! | --- | --- |
//! | 1 rotation limit | half the degrees |
//! | 2 force feedback strength | percent times 10 |
//! | 23 largest angle | half the degrees, set together with the limit |
//!
//! Source, facts only: Lawstorant/boxflat (GPL-3.0). AnyGear sends nothing else: no calibration,
//! motor, firmware or display commands. The port is opened for each request and closed again; on
//! Windows only one program can have it, so MOZA Pit House must be closed. Websites can't reach
//! it. Not tried on a real base.

use std::fmt;
use std::io::{self, Read, Write};
use std::time::Duration;

use crate::capability::{CapabilityState, CapabilityValue};
use crate::clock::Instant;

const START: u8 = 0x7e;
const BASE: u8 = 0x13;
const READ: u8 = 0x28;
const WRITE: u8 = 0x29;
const LIMIT: u8 = 1;
const STRENGTH: u8 = 2;
const MAX_ANGLE: u8 = 23;

/// How long the base gets to answer; it may be telling other things meanwhile.
const PATIENCE: Duration = Duration::from_millis(400);
const ATTEMPTS: usize = 3;

pub const MIN_RANGE: u16 = 90;
pub const MAX_RANGE: u16 = 2700;

#[derive(Debug)]
pub enum MozaError {
    Io(io::Error),
    /// The port couldn't be opened, most likely because another program has it.
    Busy,
    NoPort,
    Silent,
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

fn message(group: u8, setting: u8, value: u16) -> [u8; 8] {
    let [hi, lo] = value.to_be_bytes();
    let mut m = [START, 3, group, BASE, setting, hi, lo, 0];
    m[7] = checksum(&m[..7]);
    m
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(13u8, |a, b| a.wrapping_add(*b))
}

/// The value in the first whole answer about `setting`, if `bytes` holds one.
fn answer(bytes: &[u8], setting: u8) -> Option<u16> {
    let head = [START, 3, READ | 0x80, BASE.rotate_left(4), setting];
    bytes
        .windows(8)
        .find(|w| w[..5] == head && w[7] == checksum(&w[..7]))
        .map(|w| u16::from_be_bytes([w[5], w[6]]))
}

/// A wheel base's settings port. `P` gives up a read after a short time (`TimedOut`).
pub struct Moza<P: Read + Write> {
    port: P,
}

impl<P: Read + Write> Moza<P> {
    pub fn new(port: P) -> Self {
        Self { port }
    }

    fn get(&mut self, setting: u8) -> Result<u16, MozaError> {
        for _ in 0..ATTEMPTS {
            self.port.write_all(&message(READ, setting, 0))?;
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
                        ) => {}
                    Err(e) => return Err(e.into()),
                }
                if let Some(value) = answer(&heard, setting) {
                    return Ok(value);
                }
            }
        }
        Err(MozaError::Silent)
    }

    fn put(&mut self, setting: u8, value: u16) -> Result<(), MozaError> {
        self.port.write_all(&message(WRITE, setting, value))?;
        Ok(())
    }

    /// Writes settings, then reads the first one back.
    fn set(&mut self, settings: &[u8], value: u16) -> Result<(), MozaError> {
        // Asked first, so a base that isn't answering is never written to.
        self.get(settings[0])?;
        for s in settings {
            self.put(*s, value)?;
        }
        for s in settings {
            if self.get(*s)? != value {
                return Err(MozaError::NotKept);
            }
        }
        Ok(())
    }
}

pub fn read_all<P: Read + Write>(base: &mut Moza<P>) -> Result<Vec<CapabilityState>, MozaError> {
    let limit = base.get(LIMIT)?;
    let strength = base.get(STRENGTH)?;
    Ok(vec![
        CapabilityState::WheelRange {
            degrees: Some(limit.saturating_mul(2)),
            min: MIN_RANGE,
            max: MAX_RANGE,
        },
        CapabilityState::FfbStrength {
            percent: ((strength.min(1000) + 5) / 10) as u8,
        },
    ])
}

pub fn apply<P: Read + Write>(
    base: &mut Moza<P>,
    value: &CapabilityValue,
) -> Result<(), MozaError> {
    match value {
        CapabilityValue::WheelRange(degrees) if (MIN_RANGE..=MAX_RANGE).contains(degrees) => {
            base.set(&[LIMIT, MAX_ANGLE], degrees / 2)
        }
        CapabilityValue::FfbStrength(percent) if *percent <= 100 => {
            base.set(&[STRENGTH], u16::from(*percent) * 10)
        }
        _ => Err(MozaError::Invalid),
    }
}

/// Opens the serial port of the USB device with these IDs.
#[cfg(not(target_arch = "wasm32"))]
pub fn open(
    vendor_id: u16,
    product_id: u16,
) -> Result<Moza<Box<dyn serialport::SerialPort>>, MozaError> {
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
    use std::collections::{HashMap, VecDeque};

    /// A base that behaves as boxflat describes, chattering between its answers.
    #[derive(Default)]
    struct Base {
        settings: HashMap<u8, u16>,
        out: VecDeque<u8>,
        writes: Vec<(u8, u16)>,
        silent: bool,
        stubborn: bool,
    }

    impl Write for Base {
        fn write(&mut self, m: &[u8]) -> io::Result<usize> {
            assert_eq!((m.len(), m[0], m[1], m[3]), (8, 0x7e, 3, 0x13));
            assert_eq!(m[7], checksum(&m[..7]));
            let value = u16::from_be_bytes([m[5], m[6]]);
            match m[2] {
                READ => {
                    assert_eq!(value, 0);
                    if !self.silent {
                        // Something unasked, then a damaged answer's start, then the answer.
                        self.out.extend([0x7e, 2, 0x8e, 0x21, 5, 6, 0x7e, 3, 0xa8]);
                        let [hi, lo] = self.settings[&m[4]].to_be_bytes();
                        let mut r = vec![0x7e, 3, 0xa8, 0x31, m[4], hi, lo];
                        r.push(checksum(&r));
                        self.out.extend(r);
                    }
                }
                WRITE => {
                    self.writes.push((m[4], value));
                    if !self.stubborn {
                        self.settings.insert(m[4], value);
                    }
                }
                other => panic!("never sends group {other:02x}"),
            }
            Ok(m.len())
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

    fn base() -> Moza<Base> {
        Moza::new(Base {
            settings: HashMap::from([(LIMIT, 450), (MAX_ANGLE, 450), (STRENGTH, 700)]),
            ..Base::default()
        })
    }

    #[test]
    fn builds_messages() {
        assert_eq!(
            message(READ, LIMIT, 0),
            [0x7e, 3, 0x28, 0x13, 1, 0, 0, 0xca]
        );
        assert_eq!(message(WRITE, STRENGTH, 1000)[4..7], [2, 0x03, 0xe8]);
    }

    #[test]
    fn reads_range_and_strength() {
        let caps = read_all(&mut base()).unwrap();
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
    }

    #[test]
    fn sets_range_and_strength() {
        let mut b = base();
        apply(&mut b, &CapabilityValue::WheelRange(540)).unwrap();
        apply(&mut b, &CapabilityValue::FfbStrength(55)).unwrap();
        assert_eq!(
            b.port.writes,
            [(LIMIT, 270), (MAX_ANGLE, 270), (STRENGTH, 550)]
        );
    }

    #[test]
    fn refuses_values_out_of_range() {
        for bad in [
            CapabilityValue::WheelRange(80),
            CapabilityValue::WheelRange(2710),
            CapabilityValue::FfbStrength(101),
            CapabilityValue::WheelCentering(10),
        ] {
            let mut b = base();
            assert!(matches!(apply(&mut b, &bad), Err(MozaError::Invalid)));
            assert!(b.port.writes.is_empty());
        }
    }

    #[test]
    fn never_writes_to_a_base_that_does_not_answer() {
        let mut b = base();
        b.port.silent = true;
        assert!(matches!(
            apply(&mut b, &CapabilityValue::FfbStrength(50)),
            Err(MozaError::Silent)
        ));
        assert!(b.port.writes.is_empty());
    }

    #[test]
    fn says_when_a_change_was_not_kept() {
        let mut b = base();
        b.port.stubborn = true;
        assert!(matches!(
            apply(&mut b, &CapabilityValue::FfbStrength(50)),
            Err(MozaError::NotKept)
        ));
    }

    #[test]
    fn ignores_a_damaged_answer() {
        let mut m = [0x7e, 3, 0xa8, 0x31, 1, 1, 0xc2, 0];
        assert_eq!(answer(&m, 1), None);
        m[7] = checksum(&m[..7]);
        assert_eq!(answer(&m, 1), Some(450));
        assert_eq!(answer(&m, 2), None);
    }
}
