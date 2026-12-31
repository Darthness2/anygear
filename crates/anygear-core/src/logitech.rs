//! The Logitech HID++ 2.0 family: battery, DPI, polling rate, onboard memory and lighting
//! (`logitech_lights`), plus the
//! profile saved in onboard memory (DPI steps, polling rate and buttons, `logitech_onboard`).
//! Command layouts follow Solaar's implementation (see the milestone 1 plan).

use crate::capability::{CapabilityState, CapabilityValue, MouseButton};
use crate::hidpp::{Hidpp, HidppError};
use crate::logitech_onboard::{self as onboard, Profile};
use crate::transport::Transport;

pub const BATTERY_STATUS: u16 = 0x1000;
pub const BATTERY_VOLTAGE: u16 = 0x1001;
pub const UNIFIED_BATTERY: u16 = 0x1004;
pub const ADJUSTABLE_DPI: u16 = 0x2201;
/// Newer mice (Superlight 2, G Pro 2): separate X and Y, and a lift-off distance.
pub const EXTENDED_DPI: u16 = 0x2202;
pub const REPORT_RATE: u16 = 0x8060;
/// Newer mice: rates above 1000 Hz, up to 8000 Hz.
pub const EXTENDED_REPORT_RATE: u16 = 0x8061;
pub const ONBOARD_PROFILES: u16 = 0x8100;

const ONBOARD_MODE: u8 = 1;
const HOST_MODE: u8 = 2;

/// Battery charge estimated from voltage (Solaar's table for Logitech lithium cells).
pub fn percent_from_millivolts(mv: u16) -> u8 {
    const TABLE: [(u16, u8); 13] = [
        (4186, 100),
        (4067, 90),
        (3989, 80),
        (3922, 70),
        (3859, 60),
        (3811, 50),
        (3778, 40),
        (3751, 30),
        (3717, 20),
        (3671, 10),
        (3646, 5),
        (3579, 2),
        (3500, 0),
    ];
    if mv >= TABLE[0].0 {
        return 100;
    }
    for pair in TABLE.windows(2) {
        let ((hi_mv, hi_pc), (lo_mv, lo_pc)) = (pair[0], pair[1]);
        if mv >= lo_mv {
            let span = f32::from(hi_mv - lo_mv);
            let into = f32::from(mv - lo_mv);
            return lo_pc + ((f32::from(hi_pc - lo_pc) * into / span).round() as u8);
        }
    }
    0
}

/// Decodes a DPI list: plain values, where an entry with the top three bits set means "step by
/// the low 13 bits up to the next value". Stops at a zero entry.
pub fn decode_dpi_list(bytes: &[u8]) -> Vec<u16> {
    let words: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|w| u16::from_be_bytes(*w))
        .take_while(|&v| v != 0)
        .collect();
    let mut list: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let v = words[i];
        if v >> 13 == 0b111 {
            let step = v & 0x1fff;
            let (Some(&last), Some(&end)) = (list.last(), words.get(i + 1)) else {
                break;
            };
            if step == 0 || end <= last {
                break;
            }
            let mut next = last + step;
            while next <= end {
                list.push(next);
                next += step;
            }
            i += 2;
        } else {
            list.push(v);
            i += 1;
        }
    }
    list
}

/// The profile saved in onboard memory, or nothing when its layout is one AnyGear doesn't
/// know or its checksum is wrong: then it is shown and changed no further.
fn saved_profile<T: Transport>(dev: &mut Hidpp<T>) -> Result<Option<Profile>, HidppError> {
    match onboard::read_profile(dev) {
        Ok(p) => Ok(Some(p)),
        Err(HidppError::Unsupported | HidppError::Rejected(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Reads every capability the device has, in display order.
pub fn read_all<T: Transport>(dev: &mut Hidpp<T>) -> Result<Vec<CapabilityState>, HidppError> {
    let mut out = Vec::new();
    if let Some(b) = battery(dev)? {
        out.push(b);
    }
    let onboard = if dev.has(ONBOARD_PROFILES)? {
        let enabled = onboard_enabled(dev)?;
        Some(enabled)
    } else {
        None
    };
    let profile = match onboard {
        Some(_) => saved_profile(dev)?,
        None => None,
    };
    let host = onboard != Some(true);
    let mut dpi_list = Vec::new();
    if dev.has(ADJUSTABLE_DPI)? {
        let choices = dpi_choices(dev)?;
        let value = dpi(dev)?;
        dpi_list.clone_from(&choices);
        out.push(CapabilityState::Dpi {
            value,
            choices,
            changeable: host,
        });
    } else if dev.has(EXTENDED_DPI)? {
        let choices = ext_dpi_choices(dev)?;
        let (value, _, _) = ext_dpi(dev)?;
        dpi_list.clone_from(&choices);
        out.push(CapabilityState::Dpi {
            value,
            choices,
            changeable: host,
        });
    }
    if dev.has(REPORT_RATE)? {
        let choices = polling_choices(dev)?;
        let hz = polling_rate(dev)?;
        out.push(CapabilityState::PollingRate {
            hz: Some(hz),
            choices,
            // With onboard memory on, the rate is changed in the saved profile.
            changeable: host || profile.is_some(),
        });
    } else if dev.has(EXTENDED_REPORT_RATE)? {
        let choices = ext_polling_choices(dev)?;
        let hz = ext_polling_rate(dev)?;
        out.push(CapabilityState::PollingRate {
            hz: Some(hz),
            choices,
            // How these mice keep rates above 1000 Hz in onboard memory isn't known yet.
            changeable: host,
        });
    }
    if let Some(enabled) = onboard {
        out.push(CapabilityState::OnboardMemory { enabled });
    }
    if let Some(p) = profile {
        let (stages, default, shift) = p.stages();
        if let [first, second, ..] = dpi_list[..] {
            if !stages.is_empty() {
                out.push(CapabilityState::DpiStages {
                    stages,
                    default,
                    shift,
                    min: first,
                    max: *dpi_list.last().unwrap_or(&first),
                    step: second.saturating_sub(first).max(1),
                    choices: Vec::new(),
                    fixed: false,
                });
            }
        }
        out.push(CapabilityState::MouseButtons {
            buttons: p
                .buttons()
                .into_iter()
                .enumerate()
                .map(|(i, action)| MouseButton {
                    // The definition names them; see `controls`.
                    name: format!("Button {}", i + 1),
                    action,
                })
                .collect(),
        });
    }
    out.extend(crate::logitech_headset::read(dev)?);
    out.extend(crate::logitech_hidpp_wheel::read(dev)?);
    if let Some(zones) = crate::logitech_lights::read(dev)? {
        out.push(CapabilityState::Lighting { zones });
    }
    Ok(out)
}

fn battery<T: Transport>(dev: &mut Hidpp<T>) -> Result<Option<CapabilityState>, HidppError> {
    if dev.has(UNIFIED_BATTERY)? {
        let r = dev.call(UNIFIED_BATTERY, 1, &[])?;
        let percent = (r[0] > 0).then_some(r[0].min(100));
        return Ok(Some(CapabilityState::Battery {
            percent,
            charging: matches!(r[2], 1..=3),
        }));
    }
    if dev.has(BATTERY_VOLTAGE)? {
        let r = dev.call(BATTERY_VOLTAGE, 0, &[])?;
        let mv = u16::from_be_bytes([r[0], r[1]]);
        return Ok(Some(CapabilityState::Battery {
            percent: Some(percent_from_millivolts(mv)),
            charging: r[2] & 0x80 != 0,
        }));
    }
    if dev.has(BATTERY_STATUS)? {
        let r = dev.call(BATTERY_STATUS, 0, &[])?;
        let percent = (r[0] > 0).then_some(r[0].min(100));
        return Ok(Some(CapabilityState::Battery {
            percent,
            charging: matches!(r[2], 1..=3),
        }));
    }
    // Headsets report a voltage through their own feature.
    if dev.has(crate::logitech_headset::ADC_MEASUREMENT)? {
        return crate::logitech_headset::battery(dev);
    }
    Ok(None)
}

fn dpi_choices<T: Transport>(dev: &mut Hidpp<T>) -> Result<Vec<u16>, HidppError> {
    let mut bytes = Vec::new();
    for page in 0..16u8 {
        let r = dev.call(ADJUSTABLE_DPI, 1, &[0, 0, page])?;
        // The first byte echoes the sensor; the rest is list data.
        bytes.extend_from_slice(&r[1..]);
        if bytes.as_chunks::<2>().0.contains(&[0, 0]) {
            break;
        }
    }
    Ok(decode_dpi_list(&bytes))
}

fn dpi<T: Transport>(dev: &mut Hidpp<T>) -> Result<u16, HidppError> {
    let r = dev.call(ADJUSTABLE_DPI, 2, &[0])?;
    let current = u16::from_be_bytes([r[1], r[2]]);
    Ok(if current == 0 {
        u16::from_be_bytes([r[3], r[4]])
    } else {
        current
    })
}

fn polling_choices<T: Transport>(dev: &mut Hidpp<T>) -> Result<Vec<u16>, HidppError> {
    let flags = dev.call(REPORT_RATE, 0, &[])?[0];
    // Bit i means a report every i+1 milliseconds. Listed slowest first.
    let mut hz: Vec<u16> = (0..8)
        .filter(|i| flags >> i & 1 == 1)
        .map(|i| 1000 / (i + 1))
        .collect();
    hz.sort_unstable();
    Ok(hz)
}

fn polling_rate<T: Transport>(dev: &mut Hidpp<T>) -> Result<u16, HidppError> {
    let ms = dev.call(REPORT_RATE, 1, &[])?[0];
    if ms == 0 {
        return Err(HidppError::Rejected(0));
    }
    Ok(1000 / u16::from(ms))
}

/// Extended DPI (0x2202), as Solaar uses it (GPL, facts only). Function 2 lists the DPI
/// choices for sensor 0, X axis, a page at a time; each answer starts by echoing those three.
fn ext_dpi_choices<T: Transport>(dev: &mut Hidpp<T>) -> Result<Vec<u16>, HidppError> {
    let mut bytes = Vec::new();
    for page in 0..16u8 {
        let r = dev.call(EXTENDED_DPI, 2, &[0, 0, page])?;
        bytes.extend_from_slice(&r[3..]);
        if bytes.as_chunks::<2>().0.contains(&[0, 0]) {
            break;
        }
    }
    Ok(decode_dpi_list(&bytes))
}

/// Function 5: sensor 0's DPI now: X, Y (0 when the mouse has no separate Y) and lift-off
/// distance, kept as read so a change of DPI leaves them as they were.
fn ext_dpi<T: Transport>(dev: &mut Hidpp<T>) -> Result<(u16, u16, u8), HidppError> {
    let r = dev.call(EXTENDED_DPI, 5, &[0])?;
    let word = |at: usize| u16::from_be_bytes([r[at], r[at + 1]]);
    let x = if word(1) == 0 { word(3) } else { word(1) };
    let y = if word(5) == 0 { word(7) } else { word(5) };
    Ok((x, y, r[9]))
}

/// Function 6: X, Y and lift-off distance for sensor 0. Y follows X when the mouse has one.
fn set_ext_dpi<T: Transport>(dev: &mut Hidpp<T>, dpi: u16) -> Result<(), HidppError> {
    let (_, y, lod) = ext_dpi(dev)?;
    let [hi, lo] = dpi.to_be_bytes();
    let [yhi, ylo] = if y == 0 { [0, 0] } else { [hi, lo] };
    dev.call(EXTENDED_DPI, 6, &[0, hi, lo, yhi, ylo, lod])?;
    Ok(())
}

/// Extended report rate (0x8061): rate number i means 125 × 2^i Hz (125 Hz to 8000 Hz).
fn ext_rate_hz(i: u8) -> Option<u16> {
    (i <= 6).then(|| 125u16 << i)
}

/// Function 1: which rates the mouse offers, a bit each, in a big-endian 16-bit mask.
fn ext_polling_choices<T: Transport>(dev: &mut Hidpp<T>) -> Result<Vec<u16>, HidppError> {
    let r = dev.call(EXTENDED_REPORT_RATE, 1, &[])?;
    let flags = u16::from_be_bytes([r[0], r[1]]);
    Ok((0..=6u8)
        .filter(|i| flags >> i & 1 == 1)
        .filter_map(ext_rate_hz)
        .collect())
}

/// Function 2: the rate now, by number.
fn ext_polling_rate<T: Transport>(dev: &mut Hidpp<T>) -> Result<u16, HidppError> {
    let i = dev.call(EXTENDED_REPORT_RATE, 2, &[])?[0];
    ext_rate_hz(i).ok_or(HidppError::Rejected(0))
}

fn onboard_enabled<T: Transport>(dev: &mut Hidpp<T>) -> Result<bool, HidppError> {
    Ok(dev.call(ONBOARD_PROFILES, 2, &[])?[0] == ONBOARD_MODE)
}

/// Changes the saved profile and writes it back, unless nothing actually changed (onboard
/// memory is flash, so it is never written for nothing).
fn change_profile<T: Transport>(
    dev: &mut Hidpp<T>,
    reload: bool,
    change: impl FnOnce(&mut Profile) -> Result<(), HidppError>,
) -> Result<(), HidppError> {
    if !dev.has(ONBOARD_PROFILES)? {
        return Err(HidppError::Unsupported);
    }
    let before = onboard::read_profile(dev)?;
    let mut after = before.clone();
    change(&mut after)?;
    if after.bytes == before.bytes {
        return Ok(());
    }
    onboard::write_profile(dev, &after, reload)
}

/// Applies one change after checking it against what the device itself reports.
pub fn apply<T: Transport>(dev: &mut Hidpp<T>, value: CapabilityValue) -> Result<(), HidppError> {
    let onboard = dev.has(ONBOARD_PROFILES)? && onboard_enabled(dev)?;
    match value {
        CapabilityValue::Dpi(dpi) if !dev.has(ADJUSTABLE_DPI)? && dev.has(EXTENDED_DPI)? => {
            if onboard {
                return Err(HidppError::OnboardMemoryOn);
            }
            if !ext_dpi_choices(dev)?.contains(&dpi) {
                return Err(HidppError::InvalidValue);
            }
            set_ext_dpi(dev, dpi)?;
        }
        CapabilityValue::PollingRate(hz)
            if !dev.has(REPORT_RATE)? && dev.has(EXTENDED_REPORT_RATE)? =>
        {
            if onboard {
                return Err(HidppError::OnboardMemoryOn);
            }
            if !ext_polling_choices(dev)?.contains(&hz) {
                return Err(HidppError::InvalidValue);
            }
            let i = (0..=6u8)
                .find(|&i| ext_rate_hz(i) == Some(hz))
                .ok_or(HidppError::InvalidValue)?;
            dev.call(EXTENDED_REPORT_RATE, 3, &[i])?;
        }
        CapabilityValue::Dpi(dpi) => {
            if !dev.has(ADJUSTABLE_DPI)? {
                return Err(HidppError::Unsupported);
            }
            if onboard {
                return Err(HidppError::OnboardMemoryOn);
            }
            if !dpi_choices(dev)?.contains(&dpi) {
                return Err(HidppError::InvalidValue);
            }
            let [hi, lo] = dpi.to_be_bytes();
            dev.call(ADJUSTABLE_DPI, 3, &[0, hi, lo])?;
        }
        CapabilityValue::PollingRate(hz) => {
            if !dev.has(REPORT_RATE)? {
                return Err(HidppError::Unsupported);
            }
            if !polling_choices(dev)?.contains(&hz) {
                return Err(HidppError::InvalidValue);
            }
            if onboard {
                change_profile(dev, true, |p| {
                    p.set_rate_hz(hz);
                    Ok(())
                })?;
            } else {
                let ms = (1000 / hz) as u8;
                dev.call(REPORT_RATE, 2, &[ms])?;
            }
        }
        CapabilityValue::DpiStages {
            stages,
            default,
            shift,
        } => {
            if !dev.has(ADJUSTABLE_DPI)? {
                return Err(HidppError::Unsupported);
            }
            let n = stages.len();
            let choices = dpi_choices(dev)?;
            if !(1..=5).contains(&n)
                || usize::from(default) >= n
                || usize::from(shift) >= n
                || !stages.iter().all(|s| choices.contains(s))
            {
                return Err(HidppError::InvalidValue);
            }
            change_profile(dev, onboard, |p| {
                p.set_stages(&stages, default, shift);
                Ok(())
            })?;
        }
        CapabilityValue::MouseButton { button, action } => {
            if !onboard::action_allowed(action) {
                return Err(HidppError::InvalidValue);
            }
            change_profile(dev, onboard, |p| {
                p.set_button(button, action)?;
                if p.keeps_left_click() {
                    Ok(())
                } else {
                    Err(HidppError::NeedsLeftClick)
                }
            })?;
        }
        CapabilityValue::ClickFeel {
            button,
            actuation,
            rapid_trigger,
            haptics,
        } => crate::logitech_buttons::set(dev, button, [actuation, rapid_trigger, haptics])?,
        CapabilityValue::WheelRange(degrees) => {
            crate::logitech_hidpp_wheel::set_range(dev, degrees)?
        }
        CapabilityValue::FfbStrength(percent) => {
            crate::logitech_hidpp_wheel::set_strength(dev, percent)?
        }
        CapabilityValue::WheelCentering(_)
        | CapabilityValue::WheelTuning { .. }
        | CapabilityValue::FfbCurve(_)
        | CapabilityValue::PedalRange(_)
        | CapabilityValue::RimLights(_)
        | CapabilityValue::Actuation { .. }
        | CapabilityValue::RapidTrigger { .. }
        | CapabilityValue::DeadZone { .. }
        | CapabilityValue::KeyPair(_)
        | CapabilityValue::ClearKeyPair(_)
        | CapabilityValue::TapHold { .. }
        | CapabilityValue::Dks { .. }
        | CapabilityValue::PlainKey { .. }
        | CapabilityValue::KeyColors(_)
        | CapabilityValue::KeyboardOptions(_)
        | CapabilityValue::Debounce(_)
        | CapabilityValue::KeyMap { .. }
        | CapabilityValue::LayoutOptions(_) => {
            return Err(HidppError::Unsupported);
        }
        CapabilityValue::Lighting {
            zone,
            effect,
            brightness,
            speed,
            color,
            ..
        } => crate::logitech_lights::set(dev, &zone, effect, brightness, speed, color)?,
        CapabilityValue::Sidetone(percent) => crate::logitech_headset::set_sidetone(dev, percent)?,
        CapabilityValue::Equalizer(gains) => crate::logitech_headset::set_equalizer(dev, &gains)?,
        CapabilityValue::AutoOff(minutes) => crate::logitech_headset::set_auto_off(dev, minutes)?,
        CapabilityValue::OnboardMemory(enabled) => {
            if !dev.has(ONBOARD_PROFILES)? {
                return Err(HidppError::Unsupported);
            }
            dev.call(
                ONBOARD_PROFILES,
                1,
                &[if enabled { ONBOARD_MODE } else { HOST_MODE }],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{ButtonAction, DpiAction};
    use crate::hidpp::tests::{rep, req, root};
    use crate::logitech_onboard::seal;
    use crate::logitech_onboard::tests::superlight as recorded;
    use crate::transport::{Exchange, MockTransport};

    #[test]
    fn voltage_table() {
        assert_eq!(percent_from_millivolts(4200), 100);
        assert_eq!(percent_from_millivolts(3811), 50);
        assert_eq!(percent_from_millivolts(3840), 56);
        assert_eq!(percent_from_millivolts(3400), 0);
    }

    #[test]
    fn dpi_list_with_step() {
        // 100, then steps of 50 up to 300, then 400, then end.
        let bytes = [0x00, 100, 0xe0, 50, 0x01, 0x2c, 0x01, 0x90, 0, 0];
        assert_eq!(decode_dpi_list(&bytes), vec![100, 150, 200, 250, 300, 400]);
    }

    #[test]
    fn dpi_list_ignores_malformed_step() {
        // A step entry with nothing before it is not trusted.
        assert_eq!(
            decode_dpi_list(&[0xe0, 50, 0x01, 0x2c, 0, 0]),
            Vec::<u16>::new()
        );
    }

    /// Script for a Superlight-like device: voltage battery, DPI 100..25600 step 50,
    /// rates 1/2/4/8 ms, onboard memory in host mode.
    fn superlight_reads(onboard_mode: u8) -> Vec<crate::transport::Exchange> {
        vec![
            root(1, UNIFIED_BATTERY, 0),
            root(1, BATTERY_VOLTAGE, 6),
            (req(1, 6, 0, &[]), vec![rep(1, 6, 0, &[0x0f, 0x0a, 0x00])]), // 3850 mV, not charging
            root(1, ONBOARD_PROFILES, 12),
            (req(1, 12, 2, &[]), vec![rep(1, 12, 2, &[onboard_mode])]),
            (req(1, 12, 0, &[]), vec![rep(1, 12, 0, &[0])]),
            root(1, ADJUSTABLE_DPI, 9),
            (
                req(1, 9, 1, &[0, 0, 0]),
                vec![rep(1, 9, 1, &[0, 0x00, 0x64, 0xe0, 0x32, 0x64, 0x00, 0, 0])],
            ),
            (
                req(1, 9, 2, &[0]),
                vec![rep(1, 9, 2, &[0, 0x03, 0x20, 0x03, 0x20])],
            ), // 800
            root(1, REPORT_RATE, 10),
            (req(1, 10, 0, &[]), vec![rep(1, 10, 0, &[0b1000_1011])]),
            (req(1, 10, 1, &[]), vec![rep(1, 10, 1, &[1])]),
            root(1, crate::logitech_headset::SIDETONE, 0),
            root(1, crate::logitech_headset::EQUALIZER, 0),
            root(1, crate::logitech_headset::ADC_MEASUREMENT, 0),
            root(1, crate::logitech_hidpp_wheel::FORCE_FEEDBACK, 0),
            root(1, crate::logitech_lights::COLOR_LED_EFFECTS, 0),
        ]
    }

    #[test]
    fn reads_a_superlight() {
        let mock = MockTransport::new(superlight_reads(HOST_MODE));
        let mut dev = Hidpp::new(mock, 1);
        let caps = read_all(&mut dev).unwrap();
        assert_eq!(
            caps[0],
            CapabilityState::Battery {
                percent: Some(58),
                charging: false
            }
        );
        let CapabilityState::Dpi {
            value,
            choices,
            changeable,
        } = &caps[1]
        else {
            panic!()
        };
        assert_eq!(*value, 800);
        assert_eq!(
            (choices[0], *choices.last().unwrap(), choices.len()),
            (100, 25600, 511)
        );
        assert!(*changeable);
        assert_eq!(
            caps[2],
            CapabilityState::PollingRate {
                hz: Some(1000),
                choices: vec![125, 250, 500, 1000],
                changeable: true
            }
        );
        assert_eq!(caps[3], CapabilityState::OnboardMemory { enabled: false });
        assert!(dev.transport().finished());
    }

    /// A Superlight 2-like mouse: unified battery, extended DPI 100..32000 step 50 (X and Y,
    /// lift-off distance), extended rates 125..8000 Hz, no onboard memory.
    fn superlight_2_dpi_rate() -> Vec<crate::transport::Exchange> {
        vec![
            root(1, ADJUSTABLE_DPI, 0),
            root(1, EXTENDED_DPI, 9),
            (
                req(1, 9, 2, &[0, 0, 0]),
                vec![rep(
                    1,
                    9,
                    2,
                    &[0, 0, 0, 0x00, 0x64, 0xe0, 0x32, 0x7d, 0x00, 0, 0],
                )],
            ),
        ]
    }

    fn ext_dpi_now(x: u16) -> crate::transport::Exchange {
        let [hi, lo] = x.to_be_bytes();
        (
            req(1, 9, 5, &[0]),
            vec![rep(1, 9, 5, &[0, hi, lo, 0, 0, hi, lo, 0, 0, 2])],
        )
    }

    #[test]
    fn reads_and_sets_a_superlight_2() {
        let mut script = vec![root(1, UNIFIED_BATTERY, 0), root(1, BATTERY_VOLTAGE, 0)];
        script.push(root(1, BATTERY_STATUS, 0));
        script.push(root(1, crate::logitech_headset::ADC_MEASUREMENT, 0));
        script.push(root(1, ONBOARD_PROFILES, 0));
        script.extend(superlight_2_dpi_rate());
        script.push(ext_dpi_now(1600));
        script.extend([
            root(1, REPORT_RATE, 0),
            root(1, EXTENDED_REPORT_RATE, 10),
            // 125, 250, 500, 1000, 2000, 4000 and 8000 Hz.
            (req(1, 10, 1, &[]), vec![rep(1, 10, 1, &[0x00, 0x7f])]),
            (req(1, 10, 2, &[]), vec![rep(1, 10, 2, &[3])]),
            root(1, crate::logitech_headset::SIDETONE, 0),
            root(1, crate::logitech_headset::EQUALIZER, 0),
            root(1, crate::logitech_hidpp_wheel::FORCE_FEEDBACK, 0),
            root(1, crate::logitech_lights::COLOR_LED_EFFECTS, 0),
        ]);
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        let caps = read_all(&mut dev).unwrap();
        let CapabilityState::Dpi {
            value,
            choices,
            changeable,
        } = &caps[0]
        else {
            panic!("{caps:?}")
        };
        assert_eq!(*value, 1600);
        assert_eq!((choices[0], *choices.last().unwrap()), (100, 32000));
        assert!(*changeable);
        assert_eq!(
            caps[1],
            CapabilityState::PollingRate {
                hz: Some(1000),
                choices: vec![125, 250, 500, 1000, 2000, 4000, 8000],
                changeable: true
            }
        );
        assert!(dev.transport().finished());

        // DPI to 800: Y follows X, the lift-off distance stays as read.
        let mut script = vec![root(1, ONBOARD_PROFILES, 0)];
        script.extend(superlight_2_dpi_rate());
        script.push(ext_dpi_now(1600));
        script.push((
            req(1, 9, 6, &[0, 0x03, 0x20, 0x03, 0x20, 2]),
            vec![rep(1, 9, 6, &[])],
        ));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        apply(&mut dev, CapabilityValue::Dpi(800)).unwrap();
        assert!(dev.transport().finished());

        // 8000 Hz is rate number 6.
        let script = vec![
            root(1, ONBOARD_PROFILES, 0),
            root(1, REPORT_RATE, 0),
            root(1, EXTENDED_REPORT_RATE, 10),
            (req(1, 10, 1, &[]), vec![rep(1, 10, 1, &[0x00, 0x7f])]),
            (req(1, 10, 3, &[6]), vec![rep(1, 10, 3, &[])]),
        ];
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        apply(&mut dev, CapabilityValue::PollingRate(8000)).unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn refuses_an_extended_rate_the_mouse_lacks() {
        let script = vec![
            root(1, ONBOARD_PROFILES, 0),
            root(1, REPORT_RATE, 0),
            root(1, EXTENDED_REPORT_RATE, 10),
            // Up to 1000 Hz only.
            (req(1, 10, 1, &[]), vec![rep(1, 10, 1, &[0x00, 0x0f])]),
        ];
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        assert_eq!(
            apply(&mut dev, CapabilityValue::PollingRate(8000)).unwrap_err(),
            HidppError::InvalidValue
        );
        assert!(dev.transport().finished());
    }

    /// Where the real Superlight has onboard profiles.
    const OB: u8 = 7;

    /// The real Superlight's memory description: model 1, profile format 4, macro format 1,
    /// 5 profiles, 1 factory profile, 5 buttons, 16 sectors of 255 bytes.
    fn describe() -> Exchange {
        (
            req(1, OB, 0, &[]),
            vec![rep(1, OB, 0, &[1, 4, 1, 5, 1, 5, 16, 0, 255])],
        )
    }

    fn current(sector: u8) -> Exchange {
        (req(1, OB, 4, &[]), vec![rep(1, OB, 4, &[0, sector])])
    }

    /// Reading a whole sector, 16 bytes at a time; the last read ends at the sector's end.
    fn sector_reads(sector: u16, bytes: &[u8]) -> Vec<Exchange> {
        let size = bytes.len() as u16;
        let mut out = Vec::new();
        let mut offset = 0u16;
        while offset < size {
            let at = offset.min(size - 16);
            let [sh, sl] = sector.to_be_bytes();
            let [oh, ol] = at.to_be_bytes();
            let from = usize::from(at);
            out.push((
                req(1, OB, 5, &[sh, sl, oh, ol]),
                vec![rep(1, OB, 5, &bytes[from..from + 16])],
            ));
            offset = at + 16;
        }
        out
    }

    /// The directory: profile 1 enabled, 2 to 5 not.
    fn directory() -> Vec<u8> {
        let mut d = vec![0xffu8; 255];
        d[..20].copy_from_slice(&[
            0, 1, 1, 0xff, 0, 2, 0, 0xff, 0, 3, 0, 0xff, 0, 4, 0, 0xff, 0, 5, 0, 0xff,
        ]);
        seal(&mut d);
        d
    }

    /// Writing sector 1 with `bytes`, reading it back, and (onboard memory on) reloading it.
    fn sector_write(bytes: &[u8], reload: bool) -> Vec<Exchange> {
        let mut out = vec![current(1)];
        out.extend(sector_reads(0, &directory()));
        out.push((
            req(1, OB, 6, &[0, 1, 0, 0, 0, 255]),
            vec![rep(1, OB, 6, &[])],
        ));
        for chunk in bytes.chunks(16) {
            let mut data = [0xffu8; 16];
            data[..chunk.len()].copy_from_slice(chunk);
            out.push((req(1, OB, 7, &data), vec![rep(1, OB, 7, &[])]));
        }
        out.push((req(1, OB, 8, &[]), vec![rep(1, OB, 8, &[])]));
        out.extend(sector_reads(1, bytes));
        if reload {
            out.push((req(1, OB, 3, &[0, 1]), vec![rep(1, OB, 3, &[])]));
        }
        out
    }

    fn profile_read() -> Vec<Exchange> {
        let mut out = vec![describe(), current(1)];
        out.extend(sector_reads(1, &recorded().bytes));
        out
    }

    /// The start of every change: onboard memory found, and whether it is on.
    fn mode(on: bool) -> Vec<Exchange> {
        vec![
            root(1, ONBOARD_PROFILES, OB),
            (
                req(1, OB, 2, &[]),
                vec![rep(1, OB, 2, &[if on { ONBOARD_MODE } else { HOST_MODE }])],
            ),
        ]
    }

    fn dpi_list() -> Vec<Exchange> {
        vec![
            root(1, ADJUSTABLE_DPI, 10),
            (
                req(1, 10, 1, &[0, 0, 0]),
                vec![rep(
                    1,
                    10,
                    1,
                    &[0, 0x00, 0x64, 0xe0, 0x32, 0x64, 0x00, 0, 0],
                )],
            ),
        ]
    }

    /// Mirrors the owner's real Superlight on 2026-11-27: HID++ 4.2, unified battery at
    /// index 6 (91%), onboard profiles at 7 (on), report rate at 9 (1 ms), DPI at 10 (800,
    /// 100 to 25600 in steps of 50), and the profile in its memory as read on 2026-12-02.
    #[test]
    fn reads_the_real_superlight_layout() {
        let mut script = vec![
            root(1, UNIFIED_BATTERY, 6),
            (req(1, 6, 1, &[]), vec![rep(1, 6, 1, &[91, 8, 0, 0])]),
        ];
        script.extend(mode(true));
        script.extend(profile_read());
        script.extend([
            root(1, ADJUSTABLE_DPI, 10),
            (
                req(1, 10, 1, &[0, 0, 0]),
                vec![rep(
                    1,
                    10,
                    1,
                    &[0, 0x00, 0x64, 0xe0, 0x32, 0x64, 0x00, 0, 0],
                )],
            ),
            (
                req(1, 10, 2, &[0]),
                vec![rep(1, 10, 2, &[0, 0x03, 0x20, 0x03, 0x20])],
            ),
            root(1, REPORT_RATE, 9),
            (req(1, 9, 0, &[]), vec![rep(1, 9, 0, &[0b1000_1011])]),
            (req(1, 9, 1, &[]), vec![rep(1, 9, 1, &[1])]),
            root(1, crate::logitech_headset::SIDETONE, 0),
            root(1, crate::logitech_headset::EQUALIZER, 0),
            root(1, crate::logitech_headset::ADC_MEASUREMENT, 0),
            root(1, crate::logitech_hidpp_wheel::FORCE_FEEDBACK, 0),
            root(1, crate::logitech_lights::COLOR_LED_EFFECTS, 0),
        ]);
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        let caps = read_all(&mut dev).unwrap();
        assert!(dev.transport().finished());
        assert_eq!(
            caps[0],
            CapabilityState::Battery {
                percent: Some(91),
                charging: false
            }
        );
        assert!(matches!(
            &caps[1],
            CapabilityState::Dpi {
                value: 800,
                changeable: false,
                ..
            }
        ));
        // Onboard memory is on, so the rate is changed in the saved profile.
        assert!(matches!(
            &caps[2],
            CapabilityState::PollingRate {
                hz: Some(1000),
                changeable: true,
                ..
            }
        ));
        assert_eq!(caps[3], CapabilityState::OnboardMemory { enabled: true });
        assert_eq!(
            caps[4],
            CapabilityState::DpiStages {
                stages: vec![400, 800, 1600, 3200, 6400],
                default: 1,
                shift: 1,
                min: 100,
                max: 25600,
                step: 50,
                choices: Vec::new(),
                fixed: false,
            }
        );
        let CapabilityState::MouseButtons { buttons } = &caps[5] else {
            panic!()
        };
        assert_eq!(
            buttons.iter().map(|b| b.action).collect::<Vec<_>>(),
            (1..=5)
                .map(|button| ButtonAction::Mouse { button })
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_bad_checksum_hides_the_saved_profile() {
        let mut bytes = recorded().bytes;
        bytes[3] ^= 1;
        let mut script = vec![root(1, UNIFIED_BATTERY, 0), root(1, BATTERY_VOLTAGE, 0)];
        script.push(root(1, BATTERY_STATUS, 0));
        script.push(root(1, crate::logitech_headset::ADC_MEASUREMENT, 0));
        script.extend(mode(true));
        script.extend([describe(), current(1)]);
        script.extend(sector_reads(1, &bytes));
        script.extend([
            root(1, ADJUSTABLE_DPI, 0),
            root(1, EXTENDED_DPI, 0),
            root(1, REPORT_RATE, 0),
            root(1, EXTENDED_REPORT_RATE, 0),
            root(1, crate::logitech_headset::SIDETONE, 0),
            root(1, crate::logitech_headset::EQUALIZER, 0),
            root(1, crate::logitech_hidpp_wheel::FORCE_FEEDBACK, 0),
            root(1, crate::logitech_lights::COLOR_LED_EFFECTS, 0),
        ]);
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        let caps = read_all(&mut dev).unwrap();
        assert_eq!(caps, vec![CapabilityState::OnboardMemory { enabled: true }]);
        assert!(dev.transport().finished());
    }

    #[test]
    fn sets_dpi_steps_in_the_saved_profile() {
        let mut want = recorded();
        want.set_stages(&[800, 1600, 3200], 1, 2);
        seal(&mut want.bytes);
        let mut script = mode(true);
        script.extend(dpi_list());
        script.extend(profile_read());
        script.extend(sector_write(&want.bytes, true));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        apply(
            &mut dev,
            CapabilityValue::DpiStages {
                stages: vec![800, 1600, 3200],
                default: 1,
                shift: 2,
            },
        )
        .unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn sets_a_button_without_reloading_in_host_mode() {
        let mut want = recorded();
        want.set_button(
            4,
            ButtonAction::Dpi {
                action: DpiAction::Cycle,
            },
        )
        .unwrap();
        seal(&mut want.bytes);
        let mut script = mode(false);
        script.extend(profile_read());
        script.extend(sector_write(&want.bytes, false));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        apply(
            &mut dev,
            CapabilityValue::MouseButton {
                button: 4,
                action: ButtonAction::Dpi {
                    action: DpiAction::Cycle,
                },
            },
        )
        .unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn sets_the_polling_rate_in_the_saved_profile_while_onboard_memory_is_on() {
        let mut want = recorded();
        want.set_rate_hz(500);
        seal(&mut want.bytes);
        let mut script = mode(true);
        script.extend([
            root(1, REPORT_RATE, 9),
            (req(1, 9, 0, &[]), vec![rep(1, 9, 0, &[0b1000_1011])]),
        ]);
        script.extend(profile_read());
        script.extend(sector_write(&want.bytes, true));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        apply(&mut dev, CapabilityValue::PollingRate(500)).unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn writes_nothing_when_nothing_changes() {
        let mut script = mode(true);
        script.extend(dpi_list());
        script.extend(profile_read());
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        apply(
            &mut dev,
            CapabilityValue::DpiStages {
                stages: vec![400, 800, 1600, 3200, 6400],
                default: 1,
                shift: 1,
            },
        )
        .unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn keeps_a_left_click() {
        let mut script = mode(true);
        script.extend(profile_read());
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        assert_eq!(
            apply(
                &mut dev,
                CapabilityValue::MouseButton {
                    button: 0,
                    action: ButtonAction::Mouse { button: 2 },
                },
            )
            .unwrap_err(),
            HidppError::NeedsLeftClick
        );
        assert!(dev.transport().finished(), "nothing was written");
    }

    #[test]
    fn refuses_steps_off_the_list_and_actions_it_does_not_offer() {
        let mut script = mode(true);
        script.extend(dpi_list());
        script.extend(mode(true).into_iter().skip(1));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        assert_eq!(
            apply(
                &mut dev,
                CapabilityValue::DpiStages {
                    stages: vec![800, 1234],
                    default: 0,
                    shift: 0,
                },
            )
            .unwrap_err(),
            HidppError::InvalidValue
        );
        assert_eq!(
            apply(
                &mut dev,
                CapabilityValue::MouseButton {
                    button: 3,
                    action: ButtonAction::Other,
                },
            )
            .unwrap_err(),
            HidppError::InvalidValue
        );
        assert!(dev.transport().finished());
    }

    /// A rewritten sector that reads back differently is reported, not taken as done.
    #[test]
    fn notices_a_write_that_did_not_land() {
        let mut want = recorded();
        want.set_rate_hz(500);
        seal(&mut want.bytes);
        let mut script = mode(true);
        script.extend([
            root(1, REPORT_RATE, 9),
            (req(1, 9, 0, &[]), vec![rep(1, 9, 0, &[0b1000_1011])]),
        ]);
        script.extend(profile_read());
        let mut write = sector_write(&want.bytes, true);
        write.pop(); // no reload
        let n = write.len();
        let back = &mut write[n - 16..];
        let mut old = recorded().bytes;
        old[0] = 1;
        back.clone_from_slice(&sector_reads(1, &old));
        script.extend(write);
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        assert_eq!(
            apply(&mut dev, CapabilityValue::PollingRate(500)).unwrap_err(),
            HidppError::NotKept
        );
    }

    #[test]
    fn onboard_memory_locks_dpi_and_rate() {
        let mock = MockTransport::new(superlight_reads(ONBOARD_MODE));
        let caps = read_all(&mut Hidpp::new(mock, 1)).unwrap();
        assert!(matches!(
            caps[1],
            CapabilityState::Dpi {
                changeable: false,
                ..
            }
        ));
        assert!(matches!(
            caps[2],
            CapabilityState::PollingRate {
                changeable: false,
                ..
            }
        ));
    }

    #[test]
    fn sets_dpi_from_the_list() {
        let mock = MockTransport::new(vec![
            root(1, ONBOARD_PROFILES, 12),
            (req(1, 12, 2, &[]), vec![rep(1, 12, 2, &[HOST_MODE])]),
            root(1, ADJUSTABLE_DPI, 9),
            (
                req(1, 9, 1, &[0, 0, 0]),
                vec![rep(1, 9, 1, &[0, 0x00, 0x64, 0xe0, 0x32, 0x64, 0x00, 0, 0])],
            ),
            (
                req(1, 9, 3, &[0, 0x06, 0x40]),
                vec![rep(1, 9, 3, &[0, 0x06, 0x40])],
            ), // 1600
        ]);
        let mut dev = Hidpp::new(mock, 1);
        apply(&mut dev, CapabilityValue::Dpi(1600)).unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn refuses_unlisted_dpi_without_writing_it() {
        let mock = MockTransport::new(vec![
            root(1, ONBOARD_PROFILES, 12),
            (req(1, 12, 2, &[]), vec![rep(1, 12, 2, &[HOST_MODE])]),
            root(1, ADJUSTABLE_DPI, 9),
            (
                req(1, 9, 1, &[0, 0, 0]),
                vec![rep(1, 9, 1, &[0, 0x00, 0x64, 0xe0, 0x32, 0x64, 0x00, 0, 0])],
            ),
        ]);
        let mut dev = Hidpp::new(mock, 1);
        assert_eq!(
            apply(&mut dev, CapabilityValue::Dpi(123)).unwrap_err(),
            HidppError::InvalidValue
        );
        let writes = dev.transport().writes.lock().unwrap();
        assert!(
            writes.iter().all(|w| !(w[2] == 9 && w[3] >> 4 == 3)),
            "no DPI write was sent"
        );
    }

    #[test]
    fn refuses_dpi_while_onboard_memory_is_on() {
        let mock = MockTransport::new(vec![
            root(1, ONBOARD_PROFILES, 12),
            (req(1, 12, 2, &[]), vec![rep(1, 12, 2, &[ONBOARD_MODE])]),
            root(1, ADJUSTABLE_DPI, 10),
        ]);
        let mut dev = Hidpp::new(mock, 1);
        assert_eq!(
            apply(&mut dev, CapabilityValue::Dpi(1600)).unwrap_err(),
            HidppError::OnboardMemoryOn
        );
    }

    #[test]
    fn sets_polling_rate_and_onboard_mode() {
        let mock = MockTransport::new(vec![
            root(1, ONBOARD_PROFILES, 12),
            (req(1, 12, 2, &[]), vec![rep(1, 12, 2, &[HOST_MODE])]),
            root(1, REPORT_RATE, 10),
            (req(1, 10, 0, &[]), vec![rep(1, 10, 0, &[0b1000_1011])]),
            (req(1, 10, 2, &[2]), vec![rep(1, 10, 2, &[])]), // 500 Hz = 2 ms
            (req(1, 12, 2, &[]), vec![rep(1, 12, 2, &[HOST_MODE])]),
            (req(1, 12, 1, &[ONBOARD_MODE]), vec![rep(1, 12, 1, &[])]),
        ]);
        let mut dev = Hidpp::new(mock, 1);
        apply(&mut dev, CapabilityValue::PollingRate(500)).unwrap();
        apply(&mut dev, CapabilityValue::OnboardMemory(true)).unwrap();
        assert!(dev.transport().finished());
    }
}
