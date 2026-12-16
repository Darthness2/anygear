//! Lighting on Logitech mice through HID++ 2.0 feature 0x8070 (colour LED effects). Layouts
//! follow Solaar's and libratbag's descriptions of the feature (protocol facts only, no code
//! copied):
//!
//! | Function | Parameters | Answer |
//! | --- | --- | --- |
//! | 0 get info | | zone count, 2 bytes demo capabilities, 2 bytes capabilities (bit 0: the current effect can be read) |
//! | 1 zone info | zone, 0xFF, 0 | zone, location (big-endian: 1 primary, 2 logo, 3 left, 4 right, 5 combined, 6-11 primary 1-6), effect count |
//! | 2 effect info | zone, effect index, 0 | zone, index, effect ID (big-endian), capabilities, period |
//! | 3 set effect | zone, effect index, 10 bytes of settings | |
//! | 0xE get effect | zone | zone, effect index, 10 bytes of settings |
//! | 8 LED control | 1: the host sets the lighting, 0: the mouse's own profile does | |
//!
//! Settings by effect ID: 0x01 static, colour at 0-2; 0x03 colour cycle, period in ms at 5-6
//! (big-endian) and intensity (1-100, 0 meaning 100) at 7; 0x0A breathing, colour at 0-2,
//! period at 3-4, waveform at 5, intensity at 6; 0x00 off. Other effects a mouse lists are
//! not offered. None of this has been tried on a real mouse.

use crate::capability::{LightEffect, LightZone};
use crate::hidpp::{Hidpp, HidppError};
use crate::transport::Transport;

pub const COLOR_LED_EFFECTS: u16 = 0x8070;

pub const OFF: u8 = 0x00;
pub const STATIC: u8 = 0x01;
pub const CYCLE: u8 = 0x03;
pub const BREATHING: u8 = 0x0a;

/// Speed as AnyGear shows it, 0 to this; turned into a period between these.
const SPEED_MAX: u8 = 100;
const PERIOD_SLOWEST: u16 = 20_000;
const PERIOD_FASTEST: u16 = 1_000;

/// One zone as the mouse describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub index: u8,
    /// AnyGear's name for where it sits: "primary", "logo", "left", "right", ...
    pub id: String,
    /// Logitech's effect IDs, in the mouse's own order (their position is the effect index).
    pub effects: Vec<u16>,
}

/// AnyGear's name for a zone's location; a second zone in the same place gets its number.
fn zone_id(location: u16, index: u8, taken: &[Zone]) -> String {
    let base = match location {
        1 => "primary".to_string(),
        2 => "logo".into(),
        3 => "left".into(),
        4 => "right".into(),
        5 => "combined".into(),
        6..=11 => format!("primary{}", location - 5),
        _ => format!("zone{}", index + 1),
    };
    if taken.iter().any(|z| z.id == base) {
        format!("{base}{}", index + 1)
    } else {
        base
    }
}

/// The mouse's zones and whether it can say which effect each shows. `None` without the feature.
pub fn zones<T: Transport>(dev: &mut Hidpp<T>) -> Result<Option<(Vec<Zone>, bool)>, HidppError> {
    if !dev.has(COLOR_LED_EFFECTS)? {
        return Ok(None);
    }
    let info = dev.call(COLOR_LED_EFFECTS, 0, &[])?;
    let readable = u16::from_be_bytes([info[3], info[4]]) & 1 != 0;
    let mut out: Vec<Zone> = Vec::new();
    for index in 0..info[0].min(8) {
        let z = dev.call(COLOR_LED_EFFECTS, 1, &[index, 0xff, 0])?;
        let location = u16::from_be_bytes([z[1], z[2]]);
        let mut effects = Vec::new();
        for e in 0..z[3].min(16) {
            let r = dev.call(COLOR_LED_EFFECTS, 2, &[index, e, 0])?;
            effects.push(u16::from_be_bytes([r[2], r[3]]));
        }
        let id = zone_id(location, index, &out);
        out.push(Zone { index, id, effects });
    }
    Ok(Some((out, readable)))
}

fn offered(id: u16) -> Option<LightEffect> {
    let (name, color, speed) = match u8::try_from(id).ok()? {
        OFF => ("Off", false, false),
        STATIC => ("Static", true, false),
        CYCLE => ("Spectrum", false, true),
        BREATHING => ("Breathing", true, true),
        _ => return None,
    };
    Some(LightEffect {
        id: id as u8,
        name: name.into(),
        color,
        speed,
        colorful: false,
        per_key: false,
    })
}

fn speed_of(period: u16) -> u8 {
    let p = period.clamp(PERIOD_FASTEST, PERIOD_SLOWEST);
    let span = u32::from(PERIOD_SLOWEST - PERIOD_FASTEST);
    ((u32::from(PERIOD_SLOWEST - p) * u32::from(SPEED_MAX) + span / 2) / span) as u8
}

fn period_of(speed: u8) -> u16 {
    let s = u32::from(speed.min(SPEED_MAX));
    let span = u32::from(PERIOD_SLOWEST - PERIOD_FASTEST);
    PERIOD_SLOWEST - (s * span / u32::from(SPEED_MAX)) as u16
}

fn intensity_of(byte: u8) -> u8 {
    if byte == 0 {
        100
    } else {
        byte.min(100)
    }
}

/// A zone's state from the mouse's 10 setting bytes for effect `id`.
fn zone_state(zone: &Zone, id: u16, s: &[u8]) -> LightZone {
    let effects: Vec<LightEffect> = zone.effects.iter().filter_map(|e| offered(*e)).collect();
    let rgb = [s[0], s[1], s[2]];
    let (color, brightness, speed) = match u8::try_from(id).unwrap_or(0xff) {
        STATIC => (rgb, 100, SPEED_MAX / 2),
        CYCLE => (
            [255, 255, 255],
            intensity_of(s[7]),
            speed_of(u16::from_be_bytes([s[5], s[6]])),
        ),
        BREATHING => (
            rgb,
            intensity_of(s[6]),
            speed_of(u16::from_be_bytes([s[3], s[4]])),
        ),
        _ => ([255, 255, 255], 100, SPEED_MAX / 2),
    };
    let effect = offered(id).map_or_else(|| effects.first().map_or(OFF, |e| e.id), |e| e.id);
    LightZone {
        id: zone.id.clone(),
        effect,
        effects,
        brightness,
        brightness_max: 100,
        speed,
        speed_max: SPEED_MAX,
        color,
        colorful: false,
    }
}

/// Every zone that offers at least one effect AnyGear knows, as the mouse shows it now (or, when
/// it can't say, static white).
pub fn read<T: Transport>(dev: &mut Hidpp<T>) -> Result<Option<Vec<LightZone>>, HidppError> {
    let Some((zones, readable)) = zones(dev)? else {
        return Ok(None);
    };
    let mut out = Vec::new();
    for zone in &zones {
        if !zone.effects.iter().any(|e| offered(*e).is_some()) {
            continue;
        }
        let (id, settings) = if readable {
            let r = dev.call(COLOR_LED_EFFECTS, 0x0e, &[zone.index])?;
            let id = zone
                .effects
                .get(usize::from(r[1]))
                .copied()
                .unwrap_or(0xffff);
            let mut s = [0u8; 10];
            s.copy_from_slice(&r[2..12]);
            (id, s)
        } else {
            (u16::from(STATIC), [255, 255, 255, 0, 0, 0, 0, 0, 0, 0])
        };
        out.push(zone_state(zone, id, &settings));
    }
    Ok((!out.is_empty()).then_some(out))
}

/// The 10 setting bytes for an effect.
pub fn settings(effect: u8, brightness: u8, speed: u8, color: [u8; 3]) -> [u8; 10] {
    let mut s = [0u8; 10];
    let intensity = brightness.clamp(1, 100);
    let [ph, pl] = period_of(speed).to_be_bytes();
    match effect {
        STATIC => s[..3].copy_from_slice(&color),
        CYCLE => {
            s[5] = ph;
            s[6] = pl;
            s[7] = intensity;
        }
        BREATHING => {
            s[..3].copy_from_slice(&color);
            s[3] = ph;
            s[4] = pl;
            s[6] = intensity;
        }
        _ => {}
    }
    s
}

/// Sets one zone. The zone and effect must be ones the mouse lists.
pub fn set<T: Transport>(
    dev: &mut Hidpp<T>,
    zone: &str,
    effect: u8,
    brightness: u8,
    speed: u8,
    color: [u8; 3],
) -> Result<(), HidppError> {
    let Some((zones, _)) = zones(dev)? else {
        return Err(HidppError::Unsupported);
    };
    let z = zones
        .iter()
        .find(|z| z.id == zone)
        .ok_or(HidppError::InvalidValue)?;
    let index = z
        .effects
        .iter()
        .position(|e| *e == u16::from(effect))
        .filter(|_| offered(u16::from(effect)).is_some())
        .ok_or(HidppError::InvalidValue)?;
    // The host sets the lighting from now on; older mice don't have this switch.
    match dev.call(COLOR_LED_EFFECTS, 8, &[1]) {
        Ok(_) | Err(HidppError::Unsupported | HidppError::InvalidValue) => {}
        Err(e) => return Err(e),
    }
    let mut params = vec![z.index, index as u8];
    params.extend_from_slice(&settings(effect, brightness, speed, color));
    dev.call(COLOR_LED_EFFECTS, 3, &params)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::tests::{rep, req, root};
    use crate::transport::MockTransport;

    /// A G203 Lightsync-like mouse: one primary zone (off, static, cycle, breathing, and an
    /// effect AnyGear doesn't offer), readable.
    pub fn g203() -> Vec<crate::transport::Exchange> {
        let mut out = vec![
            root(1, COLOR_LED_EFFECTS, 9),
            (req(1, 9, 0, &[]), vec![rep(1, 9, 0, &[1, 0, 0, 0, 1])]),
            (
                req(1, 9, 1, &[0, 0xff, 0]),
                vec![rep(1, 9, 1, &[0, 0, 1, 5])],
            ),
        ];
        for (i, id) in [0u8, 1, 3, 0x0a, 0x0b].into_iter().enumerate() {
            out.push((
                req(1, 9, 2, &[0, i as u8, 0]),
                vec![rep(1, 9, 2, &[0, i as u8, 0, id])],
            ));
        }
        out
    }

    #[test]
    fn reads_each_zone_and_its_effect() {
        let mut script = g203();
        // Breathing, red, 5 s, 50%.
        script.push((
            req(1, 9, 0x0e, &[0]),
            vec![rep(
                1,
                9,
                0x0e,
                &[0, 3, 255, 0, 0, 0x13, 0x88, 0, 50, 0, 0, 0],
            )],
        ));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        let zones = read(&mut dev).unwrap().unwrap();
        assert_eq!(zones.len(), 1);
        let z = &zones[0];
        assert_eq!(z.id, "primary");
        assert_eq!(z.effect, BREATHING);
        assert_eq!((z.color, z.brightness, z.speed), ([255, 0, 0], 50, 79));
        assert_eq!(
            z.effects.iter().map(|e| e.id).collect::<Vec<_>>(),
            vec![OFF, STATIC, CYCLE, BREATHING]
        );
        assert!(dev.transport().finished());
    }

    #[test]
    fn sets_an_effect_by_its_index() {
        let mut script = g203();
        script.push((req(1, 9, 8, &[1]), vec![rep(1, 9, 8, &[])]));
        let mut params = vec![0, 2];
        params.extend_from_slice(&[0, 0, 0, 0, 0, 0x29, 0x04, 80, 0, 0]);
        script.push((req(1, 9, 3, &params), vec![rep(1, 9, 3, &[])]));
        let mut dev = Hidpp::new(MockTransport::new(script), 1);
        // Colour cycle at half speed (a 10.5 s period) and 80%.
        set(&mut dev, "primary", CYCLE, 80, 50, [0; 3]).unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn refuses_a_zone_or_effect_the_mouse_lacks() {
        let mut dev = Hidpp::new(MockTransport::new(g203()), 1);
        assert!(set(&mut dev, "logo", STATIC, 100, 0, [0; 3]).is_err());
        let mut dev = Hidpp::new(MockTransport::new(g203()), 1);
        assert!(set(&mut dev, "primary", 0x0b, 100, 0, [0; 3]).is_err());
    }

    #[test]
    fn speed_and_period_round_trip() {
        assert_eq!(period_of(0), 20_000);
        assert_eq!(period_of(100), 1_000);
        for s in [0, 10, 50, 99, 100] {
            assert_eq!(speed_of(period_of(s)), s);
        }
    }
}
