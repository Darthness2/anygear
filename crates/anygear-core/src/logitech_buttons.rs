//! Logitech's analog main buttons (HID++ 2.0 feature 0x1B0C), as in the PRO X2 Superstrike: how
//! far each has to go down to click, how little it has to move for rapid trigger, and how strong
//! the click it plays back feels. The layout follows Solaar's description of the feature and
//! kazehana99k's notes on the mouse (protocol facts only, no code copied):
//!
//! | Function | Parameters | Answer |
//! | --- | --- | --- |
//! | 0 | | flags, button count, highest actuation, rapid trigger and haptics |
//! | 1 | button, actuation, rapid trigger, haptics | the same |
//! | 2 | button | button, actuation, rapid trigger, haptics |
//!
//! Every level is stored times four; the two low bits belong to the firmware and go back as they
//! were read. The mouse counts three buttons but only the left and right are analog. Rapid
//! trigger can't be turned off. While G HUB runs the mouse refuses changes. Not tried on a real
//! mouse.

use crate::capability::{CapabilityState, ClickButton};
use crate::hidpp::{Hidpp, HidppError};
use crate::transport::Transport;

pub const ANALOG_BUTTONS: u16 = 0x1b0c;

const NAMES: [&str; 2] = ["Left", "Right"];

/// How many buttons there are, and the highest actuation, rapid trigger and haptics level.
fn limits<T: Transport>(dev: &mut Hidpp<T>) -> Result<(u8, [u8; 3]), HidppError> {
    let r = dev.call(ANALOG_BUTTONS, 0, &[])?;
    Ok((
        r[1].min(NAMES.len() as u8),
        [r[2] >> 2, r[3] >> 2, r[4] >> 2],
    ))
}

/// One button's three levels as stored.
fn stored<T: Transport>(dev: &mut Hidpp<T>, button: u8) -> Result<[u8; 3], HidppError> {
    let r = dev.call(ANALOG_BUTTONS, 2, &[button])?;
    if r[0] != button {
        return Err(HidppError::Rejected(0));
    }
    Ok([r[1], r[2], r[3]])
}

/// The buttons' settings, or nothing on a mouse with ordinary buttons.
pub fn read<T: Transport>(dev: &mut Hidpp<T>) -> Result<Option<CapabilityState>, HidppError> {
    if !dev.has(ANALOG_BUTTONS)? {
        return Ok(None);
    }
    let (count, [actuation_max, rapid_trigger_max, haptics_max]) = limits(dev)?;
    if count == 0 || actuation_max == 0 || rapid_trigger_max == 0 {
        return Ok(None);
    }
    let mut buttons = Vec::new();
    for (button, name) in (0..count).zip(NAMES) {
        let [actuation, rapid_trigger, haptics] = stored(dev, button)?.map(|v| v >> 2);
        buttons.push(ClickButton {
            name: name.into(),
            actuation,
            rapid_trigger,
            haptics,
        });
    }
    Ok(Some(CapabilityState::ClickFeel {
        buttons,
        actuation_max,
        rapid_trigger_max,
        haptics_max,
    }))
}

/// Sets one button's levels and reads them back.
pub fn set<T: Transport>(
    dev: &mut Hidpp<T>,
    button: u8,
    levels: [u8; 3],
) -> Result<(), HidppError> {
    if !dev.has(ANALOG_BUTTONS)? {
        return Err(HidppError::Unsupported);
    }
    let (count, max) = limits(dev)?;
    let [actuation, rapid_trigger, haptics] = levels;
    if button >= count
        || !(1..=max[0]).contains(&actuation)
        || !(1..=max[1]).contains(&rapid_trigger)
        || haptics > max[2]
    {
        return Err(HidppError::InvalidValue);
    }
    let before = stored(dev, button)?;
    let mut params = [button, 0, 0, 0];
    for i in 0..3 {
        params[i + 1] = levels[i] << 2 | before[i] & 0b11;
    }
    if params[1..] == before {
        return Ok(());
    }
    dev.call(ANALOG_BUTTONS, 1, &params)?;
    if stored(dev, button)?.map(|v| v >> 2) != levels {
        return Err(HidppError::NotKept);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::tests::{rep, req, root};
    use crate::transport::{Exchange, MockTransport};

    /// Up to 10, 5 and 5, as the Superstrike says.
    fn info() -> Vec<Exchange> {
        vec![
            root(1, ANALOG_BUTTONS, 9),
            (
                req(1, 9, 0, &[]),
                vec![rep(1, 9, 0, &[0, 3, 0x28, 0x14, 0x14])],
            ),
        ]
    }

    fn button(b: u8, levels: [u8; 3]) -> Exchange {
        let [x, y, z] = levels;
        (req(1, 9, 2, &[b]), vec![rep(1, 9, 2, &[b, x, y, z])])
    }

    #[test]
    fn reads_both_buttons() {
        let mut script = info();
        script.push(button(0, [0x14, 0x09, 0x0c]));
        script.push(button(1, [0x28, 0x14, 0]));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        let Some(CapabilityState::ClickFeel {
            buttons,
            actuation_max,
            rapid_trigger_max,
            haptics_max,
        }) = read(&mut dev).unwrap()
        else {
            panic!("no analog buttons")
        };
        assert_eq!((actuation_max, rapid_trigger_max, haptics_max), (10, 5, 5));
        let levels: Vec<_> = buttons
            .iter()
            .map(|b| (b.name.as_str(), b.actuation, b.rapid_trigger, b.haptics))
            .collect();
        assert_eq!(levels, [("Left", 5, 2, 3), ("Right", 10, 5, 0)]);
        assert!(dev.transport().finished());
    }

    #[test]
    fn a_change_keeps_the_firmwares_own_bits() {
        let mut script = info();
        script.push(button(0, [0x14, 0x09, 0x0c]));
        let new = [0, 0x04, 0x15, 0x00];
        script.push((req(1, 9, 1, &new), vec![rep(1, 9, 1, &new)]));
        script.push(button(0, [0x04, 0x15, 0x00]));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        set(&mut dev, 0, [1, 5, 0]).unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn refuses_levels_the_mouse_lacks() {
        for (b, levels) in [
            (0, [0, 1, 0]),
            (0, [11, 1, 0]),
            (0, [1, 0, 0]),
            (0, [1, 6, 0]),
            (0, [1, 1, 6]),
            (2, [1, 1, 0]),
        ] {
            let mut dev = Hidpp::new(MockTransport::new(info()), 1);
            assert_eq!(set(&mut dev, b, levels), Err(HidppError::InvalidValue));
            assert!(dev.transport().finished(), "nothing was written");
        }
    }

    #[test]
    fn says_when_a_change_was_not_kept() {
        let mut script = info();
        script.push(button(1, [0x14, 0x08, 0x0c]));
        let new = [1, 0x18, 0x08, 0x0c];
        script.push((req(1, 9, 1, &new), vec![rep(1, 9, 1, &new)]));
        script.push(button(1, [0x14, 0x08, 0x0c]));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        assert_eq!(set(&mut dev, 1, [6, 2, 3]), Err(HidppError::NotKept));
    }
}
