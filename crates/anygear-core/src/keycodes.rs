//! Which keycodes AnyGear lets a key be set to.
//!
//! Keymaps use QMK's numbering as it has been since QMK 0.19, which VIA keyboards such as ATK's
//! use: basic keys are USB HID usages, media keys follow from 0xA5, and layer keys, modifier
//! combinations and lighting keys have their own ranges. Anything that could reach the
//! bootloader, clear the keyboard's memory or do something AnyGear can't name is refused. The
//! keyboard's own functions (ATK's 0x7Exx codes) are never offered, but a key can be put back
//! to what it was when AnyGear first saw it (see `controls`).

/// Does nothing.
pub const NO: u16 = 0x0000;
/// Falls through to the layer below.
pub const TRANSPARENT: u16 = 0x0001;

/// Letters, digits, symbols, function, navigation and keypad keys, and the modifiers.
pub fn basic(code: u16) -> bool {
    (0x04..=0xa4).contains(&code) || (0xe0..=0xe7).contains(&code)
}

/// A basic key that isn't itself a modifier: what a shortcut or layer-tap key can send.
fn plain(code: u16) -> bool {
    (0x04..=0xa4).contains(&code)
}

/// Power, media, browser and brightness keys (QMK's KC_SYSTEM_POWER to KC_LAUNCHPAD).
fn media(code: u16) -> bool {
    (0xa5..=0xc2).contains(&code)
}

/// Lighting keys: on/off, effect, hue, saturation, brightness and speed (QMK's RGB_TOG to
/// RGB_SPD).
fn lighting(code: u16) -> bool {
    (0x7820..=0x782a).contains(&code)
}

const MODS: std::ops::RangeInclusive<u16> = 0x0100..=0x1fff;
const LAYER_TAP: std::ops::RangeInclusive<u16> = 0x4000..=0x4fff;
const TO: u16 = 0x5200;
const MOMENTARY: u16 = 0x5220;
const TOGGLE: u16 = 0x5260;

/// The layer a TO, MO or TG key switches to.
fn layer_key(code: u16, base: u16) -> Option<u8> {
    (base..base + 0x20)
        .contains(&code)
        .then(|| (code - base) as u8)
}

/// Whether a key on `layer` of a keyboard with `layers` layers may be set to `code`.
pub fn assignable(code: u16, layer: u8, layers: u8) -> bool {
    if code == NO || basic(code) || media(code) || lighting(code) {
        return true;
    }
    if code == TRANSPARENT {
        return layer > 0;
    }
    if MODS.contains(&code) {
        // Modifiers (Ctrl, Shift, Alt, GUI and the right-hand flag) held with a plain key.
        return (code >> 8) & 0x0f != 0 && plain(code & 0xff);
    }
    if LAYER_TAP.contains(&code) {
        let target = ((code >> 8) & 0x0f) as u8;
        return target < layers && plain(code & 0xff);
    }
    [TO, MOMENTARY, TOGGLE]
        .into_iter()
        .find_map(|base| layer_key(code, base))
        .is_some_and(|target| target < layers)
}

/// Whether a key on `layer` may be set to `code` on firmware from before QMK 0.19 (VIA
/// protocol 11 and older), which numbers layer, lighting and newer media keys differently: only
/// plain keys, the media keys both numberings share, and modifier combinations.
pub fn assignable_legacy(code: u16, layer: u8) -> bool {
    match code {
        NO => true,
        TRANSPARENT => layer > 0,
        _ if basic(code) || (0xa5..=0xbe).contains(&code) => true,
        _ if MODS.contains(&code) => (code >> 8) & 0x0f != 0 && plain(code & 0xff),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Fixture {
        layers: u8,
        allowed: Vec<(u8, u16, String)>,
        refused: Vec<(u8, u16, String)>,
    }

    #[test]
    fn old_firmware_gets_only_codes_both_numberings_share() {
        assert!(assignable_legacy(0x04, 0));
        assert!(assignable_legacy(0x0204, 0)); // Shift+A
        assert!(assignable_legacy(0xa9, 0)); // Volume up
        assert!(!assignable_legacy(TRANSPARENT, 0));
        assert!(assignable_legacy(TRANSPARENT, 1));
        assert!(!assignable_legacy(0x5221, 0)); // MO(1) today, something else then
        assert!(!assignable_legacy(0x7820, 0)); // Lighting today, a mod-tap then
        assert!(!assignable_legacy(0xc1, 0)); // Mission Control today, a Fn key then
    }

    #[test]
    fn follows_the_shared_fixture() {
        let f: Fixture =
            serde_json::from_str(include_str!("../../../tests/fixtures/keycodes.json")).unwrap();
        for (layer, code, note) in &f.allowed {
            assert!(
                assignable(*code, *layer, f.layers),
                "{code:#06x} ({note}) should be allowed"
            );
        }
        for (layer, code, note) in &f.refused {
            assert!(
                !assignable(*code, *layer, f.layers),
                "{code:#06x} ({note}) should be refused"
            );
        }
    }
}
