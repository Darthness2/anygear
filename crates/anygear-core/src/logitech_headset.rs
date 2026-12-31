//! Logitech headsets through HID++ 2.0: battery voltage, sidetone, the equaliser and turning
//! off when unused. Layouts follow Solaar's descriptions of these features (protocol facts only,
//! no code copied):
//!
//! | Feature | Function | Parameters | Answer |
//! | --- | --- | --- | --- |
//! | 0x1F20 ADC measurement | 0 | | voltage in mV (big-endian), flags (bit 0 on, bit 1 charging) |
//! | 0x1F20 | 1 / 2 | (set: minutes) | minutes before turning off, 0 never (version 2 and later) |
//! | 0x8300 sidetone | 0 / 1 | (set: level) | level 0-100 |
//! | 0x8310 equaliser | 0 | | band count, dB range, -, lowest dB, highest dB (0 meaning minus or plus the range) |
//! | 0x8310 | 1 | first band (0, 7, 14, ...) | from byte 1, 7 centre frequencies in Hz (big-endian) |
//! | 0x8310 | 2 / 3 | read: 0; set: 2, then one gain per band | signed gains in dB, one byte each |
//!
//! Lighting on headsets is 0x8070, in `logitech_lights`. None of this has been tried on a real
//! headset.

use crate::capability::{CapabilityState, EqBand};
use crate::hidpp::{Hidpp, HidppError};
use crate::logitech::percent_from_millivolts;
use crate::transport::Transport;

pub const ADC_MEASUREMENT: u16 = 0x1f20;
pub const SIDETONE: u16 = 0x8300;
pub const EQUALIZER: u16 = 0x8310;

/// The headset's battery. A headset that is plugged in but switched off answers with an error,
/// or with the on flag clear: then there's nothing to show.
pub fn battery<T: Transport>(dev: &mut Hidpp<T>) -> Result<Option<CapabilityState>, HidppError> {
    let r = match dev.call(ADC_MEASUREMENT, 0, &[]) {
        Ok(r) => r,
        Err(HidppError::Rejected(_) | HidppError::InvalidValue | HidppError::Unsupported) => {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    if r[2] & 1 == 0 {
        return Ok(None);
    }
    Ok(Some(CapabilityState::Battery {
        percent: Some(percent_from_millivolts(u16::from_be_bytes([r[0], r[1]]))),
        charging: r[2] & 2 != 0,
    }))
}

/// The equaliser's bands with their gains, and the lowest and highest gain.
fn equalizer<T: Transport>(dev: &mut Hidpp<T>) -> Result<(Vec<EqBand>, i8, i8), HidppError> {
    let info = dev.call(EQUALIZER, 0, &[])?;
    let count = usize::from(info[0]).min(20);
    let range = info[1] as i8;
    let min = if info[3] == 0 { -range } else { info[3] as i8 };
    let max = if info[4] == 0 { range } else { info[4] as i8 };
    let mut freqs = Vec::new();
    for group in 0..count.div_ceil(7) {
        let r = dev.call(EQUALIZER, 1, &[(group * 7) as u8])?;
        for b in 0..7 {
            if freqs.len() == count {
                break;
            }
            freqs.push(u16::from_be_bytes([r[1 + 2 * b], r[2 + 2 * b]]));
        }
    }
    let gains = dev.call(EQUALIZER, 2, &[0])?;
    let bands = freqs
        .into_iter()
        .enumerate()
        .map(|(i, hz)| EqBand {
            hz,
            db: Some((gains[i] as i8).clamp(min, max)),
        })
        .collect();
    Ok((bands, min, max))
}

/// Sidetone, equaliser and turning off, as far as the headset has them.
pub fn read<T: Transport>(dev: &mut Hidpp<T>) -> Result<Vec<CapabilityState>, HidppError> {
    let mut out = Vec::new();
    if dev.has(SIDETONE)? {
        let r = dev.call(SIDETONE, 0, &[])?;
        out.push(CapabilityState::Sidetone {
            percent: Some(r[0].min(100)),
            levels: 0,
        });
    }
    if dev.has(EQUALIZER)? {
        let (bands, min, max) = equalizer(dev)?;
        if !bands.is_empty() && min < max {
            out.push(CapabilityState::Equalizer { bands, min, max });
        }
    }
    if dev.has(ADC_MEASUREMENT)? {
        // Only version 2 has it; older ones refuse the call.
        if let Ok(r) = dev.call(ADC_MEASUREMENT, 1, &[]) {
            out.push(CapabilityState::AutoOff {
                minutes: Some(r[0]),
                choices: Vec::new(),
            });
        }
    }
    Ok(out)
}

pub fn set_sidetone<T: Transport>(dev: &mut Hidpp<T>, percent: u8) -> Result<(), HidppError> {
    if !dev.has(SIDETONE)? {
        return Err(HidppError::Unsupported);
    }
    if percent > 100 {
        return Err(HidppError::InvalidValue);
    }
    dev.call(SIDETONE, 1, &[percent])?;
    if dev.call(SIDETONE, 0, &[])?[0] != percent {
        return Err(HidppError::NotKept);
    }
    Ok(())
}

pub fn set_equalizer<T: Transport>(dev: &mut Hidpp<T>, gains: &[i8]) -> Result<(), HidppError> {
    if !dev.has(EQUALIZER)? {
        return Err(HidppError::Unsupported);
    }
    let (bands, min, max) = equalizer(dev)?;
    if gains.len() != bands.len() || gains.iter().any(|g| !(min..=max).contains(g)) {
        return Err(HidppError::InvalidValue);
    }
    let mut params = vec![2];
    params.extend(gains.iter().map(|g| *g as u8));
    dev.call(EQUALIZER, 3, &params)?;
    Ok(())
}

pub fn set_auto_off<T: Transport>(dev: &mut Hidpp<T>, minutes: u8) -> Result<(), HidppError> {
    if !dev.has(ADC_MEASUREMENT)? {
        return Err(HidppError::Unsupported);
    }
    dev.call(ADC_MEASUREMENT, 2, &[minutes])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::tests::{rep, req, root};
    use crate::transport::MockTransport;

    fn eq_script(index: u8) -> Vec<crate::transport::Exchange> {
        vec![
            // 5 bands, plus or minus 6 dB.
            (
                req(1, index, 0, &[]),
                vec![rep(1, index, 0, &[5, 6, 0, 0, 0])],
            ),
            (
                req(1, index, 1, &[0]),
                vec![rep(
                    1,
                    index,
                    1,
                    &[0, 0, 80, 0, 240, 0x02, 0xee, 0x07, 0xd0, 0x1b, 0x58],
                )],
            ),
            (
                req(1, index, 2, &[0]),
                vec![rep(1, index, 2, &[0, 2, 0xfe, 0, 9])],
            ),
        ]
    }

    #[test]
    fn reads_a_headset() {
        let mut script = vec![
            root(1, SIDETONE, 7),
            (req(1, 7, 0, &[]), vec![rep(1, 7, 0, &[40])]),
        ];
        script.push(root(1, EQUALIZER, 8));
        script.extend(eq_script(8));
        script.push(root(1, ADC_MEASUREMENT, 9));
        script.push((req(1, 9, 1, &[]), vec![rep(1, 9, 1, &[30])]));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        let caps = read(&mut dev).unwrap();
        assert_eq!(
            caps[0],
            CapabilityState::Sidetone {
                percent: Some(40),
                levels: 0
            }
        );
        let CapabilityState::Equalizer { bands, min, max } = &caps[1] else {
            panic!("no equaliser");
        };
        assert_eq!((*min, *max), (-6, 6));
        assert_eq!(
            bands.iter().map(|b| (b.hz, b.db)).collect::<Vec<_>>(),
            // A gain past the range is shown at its end.
            vec![
                (80, Some(0)),
                (240, Some(2)),
                (750, Some(-2)),
                (2000, Some(0)),
                (7000, Some(6))
            ]
        );
        assert_eq!(
            caps[2],
            CapabilityState::AutoOff {
                minutes: Some(30),
                choices: Vec::new()
            }
        );
        assert!(dev.transport().finished());
    }

    #[test]
    fn sets_the_equaliser_within_its_range() {
        let mut script = vec![root(1, EQUALIZER, 8)];
        script.extend(eq_script(8));
        script.push((
            req(1, 8, 3, &[2, 0, 3, 0xfd, 0, 6]),
            vec![rep(1, 8, 3, &[])],
        ));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        set_equalizer(&mut dev, &[0, 3, -3, 0, 6]).unwrap();
        assert!(dev.transport().finished());

        let mut script = vec![root(1, EQUALIZER, 8)];
        script.extend(eq_script(8));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        assert_eq!(
            set_equalizer(&mut dev, &[0, 7, 0, 0, 0]),
            Err(HidppError::InvalidValue)
        );
    }

    #[test]
    fn a_switched_off_headset_shows_no_battery() {
        let script = vec![
            root(1, ADC_MEASUREMENT, 9),
            (req(1, 9, 0, &[]), vec![rep(1, 9, 0, &[0x0f, 0x0a, 0])]),
        ];
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        assert_eq!(battery(&mut dev).unwrap(), None);
    }
}
