//! Logitech wheels that speak HID++ 2.0 instead of the classic wheel commands: the G920 and the
//! G923 for Xbox and PC. Both keep their rotation range and overall force feedback strength in
//! feature 0x8123 (force feedback), as the Linux kernel's hid-logitech-hidpp driver uses it
//! (protocol facts only, no code copied):
//!
//! | Function | Parameters | Answer |
//! | --- | --- | --- |
//! | 5 get range | | degrees (big-endian) |
//! | 6 set range | degrees (big-endian), 180 to 900 | |
//! | 7 get gains | | strength 0-65535 (big-endian), boost (big-endian) |
//! | 8 set gains | strength (big-endian), boost (big-endian) | |
//!
//! AnyGear never downloads or plays effects here: those belong to games. Boost is sent back as
//! the wheel reported it. None of this has been tried on a real wheel.

use crate::capability::CapabilityState;
use crate::hidpp::{Hidpp, HidppError};
use crate::transport::Transport;

pub const FORCE_FEEDBACK: u16 = 0x8123;
pub const MIN_RANGE: u16 = 180;
pub const MAX_RANGE: u16 = 900;

fn to_percent(gain: u16) -> u8 {
    ((u32::from(gain) * 100 + 32767) / 65535) as u8
}

fn from_percent(percent: u8) -> u16 {
    (u32::from(percent.min(100)) * 65535 / 100) as u16
}

/// Rotation range and force feedback strength, where the wheel has the feature.
pub fn read<T: Transport>(dev: &mut Hidpp<T>) -> Result<Vec<CapabilityState>, HidppError> {
    if !dev.has(FORCE_FEEDBACK)? {
        return Ok(Vec::new());
    }
    let range = dev.call(FORCE_FEEDBACK, 5, &[])?;
    let gains = dev.call(FORCE_FEEDBACK, 7, &[])?;
    Ok(vec![
        CapabilityState::WheelRange {
            degrees: Some(u16::from_be_bytes([range[0], range[1]])),
            min: MIN_RANGE,
            max: MAX_RANGE,
        },
        CapabilityState::FfbStrength {
            percent: to_percent(u16::from_be_bytes([gains[0], gains[1]])),
        },
    ])
}

pub fn set_range<T: Transport>(dev: &mut Hidpp<T>, degrees: u16) -> Result<(), HidppError> {
    if !dev.has(FORCE_FEEDBACK)? {
        return Err(HidppError::Unsupported);
    }
    if !(MIN_RANGE..=MAX_RANGE).contains(&degrees) {
        return Err(HidppError::InvalidValue);
    }
    dev.call(FORCE_FEEDBACK, 6, &degrees.to_be_bytes())?;
    let r = dev.call(FORCE_FEEDBACK, 5, &[])?;
    if u16::from_be_bytes([r[0], r[1]]) != degrees {
        return Err(HidppError::NotKept);
    }
    Ok(())
}

pub fn set_strength<T: Transport>(dev: &mut Hidpp<T>, percent: u8) -> Result<(), HidppError> {
    if !dev.has(FORCE_FEEDBACK)? {
        return Err(HidppError::Unsupported);
    }
    if percent > 100 {
        return Err(HidppError::InvalidValue);
    }
    let now = dev.call(FORCE_FEEDBACK, 7, &[])?;
    let gain = from_percent(percent).to_be_bytes();
    dev.call(FORCE_FEEDBACK, 8, &[gain[0], gain[1], now[2], now[3]])?;
    let r = dev.call(FORCE_FEEDBACK, 7, &[])?;
    if to_percent(u16::from_be_bytes([r[0], r[1]])) != percent {
        return Err(HidppError::NotKept);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::tests::{rep, req, root};
    use crate::transport::MockTransport;

    #[test]
    fn percent_round_trips() {
        for p in 0..=100 {
            assert_eq!(to_percent(from_percent(p)), p);
        }
        assert_eq!(to_percent(0xffff), 100);
    }

    #[test]
    fn reads_range_and_strength() {
        let mut dev = Hidpp::new(
            MockTransport::new(vec![
                root(0xff, FORCE_FEEDBACK, 11),
                (req(0xff, 11, 5, &[]), vec![rep(0xff, 11, 5, &[0x03, 0x84])]),
                (
                    req(0xff, 11, 7, &[]),
                    vec![rep(0xff, 11, 7, &[0x80, 0x00, 0, 0])],
                ),
            ]),
            0xff,
        );
        assert_eq!(
            read(&mut dev).unwrap(),
            vec![
                CapabilityState::WheelRange {
                    degrees: Some(900),
                    min: 180,
                    max: 900
                },
                CapabilityState::FfbStrength { percent: 50 },
            ]
        );
        assert!(dev.transport().finished());
    }

    #[test]
    fn sets_range_and_reads_it_back() {
        let mut dev = Hidpp::new(
            MockTransport::new(vec![
                root(0xff, FORCE_FEEDBACK, 11),
                (req(0xff, 11, 6, &[0x01, 0xc2]), vec![rep(0xff, 11, 6, &[])]),
                (req(0xff, 11, 5, &[]), vec![rep(0xff, 11, 5, &[0x01, 0xc2])]),
            ]),
            0xff,
        );
        set_range(&mut dev, 450).unwrap();
        assert!(dev.transport().finished());
        assert!(matches!(
            set_range(&mut dev, 1080),
            Err(HidppError::InvalidValue)
        ));
    }

    #[test]
    fn keeps_the_boost_when_setting_strength() {
        let mut dev = Hidpp::new(
            MockTransport::new(vec![
                root(0xff, FORCE_FEEDBACK, 11),
                (
                    req(0xff, 11, 7, &[]),
                    vec![rep(0xff, 11, 7, &[0xff, 0xff, 0x12, 0x34])],
                ),
                (
                    req(0xff, 11, 8, &[0xbf, 0xff, 0x12, 0x34]),
                    vec![rep(0xff, 11, 8, &[])],
                ),
                (
                    req(0xff, 11, 7, &[]),
                    vec![rep(0xff, 11, 7, &[0xbf, 0xff, 0x12, 0x34])],
                ),
            ]),
            0xff,
        );
        set_strength(&mut dev, 75).unwrap();
        assert!(dev.transport().finished());
    }
}
