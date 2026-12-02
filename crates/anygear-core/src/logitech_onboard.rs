//! A Logitech mouse's onboard memory (HID++ feature 0x8100): the profile it uses while onboard
//! memory is on, with its DPI steps, polling rate and what each button does.
//!
//! Memory is a set of sectors. Sector 0 lists the profiles (4 bytes each: sector, enabled,
//! unused; 0xFFFF ends the list) and each profile has a sector of its own. Every sector ends
//! with a CRC-CCITT of the rest, big-endian. A profile sector holds, from the start: the
//! report period in ms, the starting DPI step, the shift DPI step, five DPI steps
//! (little-endian, 0 for unused), and from byte 32 four bytes per button. AnyGear changes only
//! those fields and writes every other byte back exactly as it read it.
//!
//! The layout follows libratbag (MIT), protocol facts only, and was confirmed against the
//! owner's Superlight on 2026-12-02 (`hidpp_onboard_probe`).

use crate::capability::{ButtonAction, DpiAction};
use crate::hidpp::{Hidpp, HidppError};
use crate::transport::Transport;

pub const ONBOARD_PROFILES: u16 = 0x8100;

const DESCRIBE: u8 = 0x0;
const SET_PROFILE: u8 = 0x3;
const GET_PROFILE: u8 = 0x4;
const READ: u8 = 0x5;
const WRITE_START: u8 = 0x6;
const WRITE: u8 = 0x7;
const WRITE_END: u8 = 0x8;

const STAGE_COUNT: usize = 5;
const BUTTONS_AT: usize = 32;
/// Buttons have 16 slots of 4 bytes, from byte 32 to 96.
const BUTTON_SLOTS: usize = 16;

/// Media and system keys a button may send (HID consumer usages).
pub const MEDIA_USAGES: &[u16] = &[
    0x00e2, // mute
    0x00e9, // volume up
    0x00ea, // volume down
    0x00cd, // play or pause
    0x00b5, // next track
    0x00b6, // previous track
    0x00b7, // stop
    0x006f, // brightness up
    0x0070, // brightness down
    0x018a, // mail
    0x0192, // calculator
    0x0194, // file explorer
    0x0221, // search
    0x0223, // browser home
    0x0224, // browser back
    0x0225, // browser forward
];

/// How the device's memory is laid out, from its own description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub sector_size: u16,
    pub buttons: u8,
    pub profiles: u8,
}

/// The profile the mouse uses, as read from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub sector: u16,
    pub bytes: Vec<u8>,
    pub layout: Layout,
}

/// CRC-CCITT (polynomial 0x1021, starting at 0xFFFF), as every sector ends with.
pub fn crc(bytes: &[u8]) -> u16 {
    let mut c: u16 = 0xffff;
    for &b in bytes {
        c ^= u16::from(b) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 {
                (c << 1) ^ 0x1021
            } else {
                c << 1
            };
        }
    }
    c
}

/// Whether a sector's last two bytes are the checksum of the rest.
pub fn sector_ok(bytes: &[u8]) -> bool {
    let n = bytes.len();
    n > 2 && crc(&bytes[..n - 2]).to_be_bytes() == [bytes[n - 2], bytes[n - 1]]
}

/// Writes the checksum into a sector's last two bytes.
pub fn seal(bytes: &mut [u8]) {
    let n = bytes.len();
    let [hi, lo] = crc(&bytes[..n - 2]).to_be_bytes();
    bytes[n - 2] = hi;
    bytes[n - 1] = lo;
}

impl Profile {
    /// The DPI steps in use (up to the first unused one), the starting step and the shift step.
    pub fn stages(&self) -> (Vec<u16>, u8, u8) {
        let stages: Vec<u16> = (0..STAGE_COUNT)
            .map(|i| u16::from_le_bytes([self.bytes[3 + 2 * i], self.bytes[4 + 2 * i]]))
            .take_while(|&d| d != 0 && d != 0xffff)
            .collect();
        let last = stages.len().saturating_sub(1) as u8;
        (stages, self.bytes[1].min(last), self.bytes[2].min(last))
    }

    pub fn set_stages(&mut self, stages: &[u16], default: u8, shift: u8) {
        for i in 0..STAGE_COUNT {
            let [lo, hi] = stages.get(i).copied().unwrap_or(0).to_le_bytes();
            self.bytes[3 + 2 * i] = lo;
            self.bytes[4 + 2 * i] = hi;
        }
        self.bytes[1] = default;
        self.bytes[2] = shift;
    }

    /// Reports per second, from the stored period in milliseconds.
    pub fn rate_hz(&self) -> u16 {
        1000 / u16::from(self.bytes[0].max(1))
    }

    pub fn set_rate_hz(&mut self, hz: u16) {
        self.bytes[0] = (1000 / hz.max(1)).clamp(1, 255) as u8;
    }

    fn slot(&self, button: u8) -> [u8; 4] {
        let at = BUTTONS_AT + 4 * usize::from(button);
        [
            self.bytes[at],
            self.bytes[at + 1],
            self.bytes[at + 2],
            self.bytes[at + 3],
        ]
    }

    pub fn button(&self, button: u8) -> ButtonAction {
        decode(self.slot(button))
    }

    pub fn buttons(&self) -> Vec<ButtonAction> {
        (0..self.layout.buttons).map(|b| self.button(b)).collect()
    }

    /// Sets what a button does. `Other` is never written: it means "leave it".
    pub fn set_button(&mut self, button: u8, action: ButtonAction) -> Result<(), HidppError> {
        let Some(bytes) = encode(action).filter(|_| button < self.layout.buttons) else {
            return Err(HidppError::InvalidValue);
        };
        let at = BUTTONS_AT + 4 * usize::from(button);
        self.bytes[at..at + 4].copy_from_slice(&bytes);
        Ok(())
    }

    /// At least one button still clicks the left mouse button, so the mouse stays usable.
    pub fn keeps_left_click(&self) -> bool {
        self.buttons().contains(&ButtonAction::Mouse { button: 1 })
    }
}

const DPI_CODES: [(DpiAction, u8); 5] = [
    (DpiAction::Up, 0x03),
    (DpiAction::Down, 0x04),
    (DpiAction::Cycle, 0x05),
    (DpiAction::Default, 0x06),
    (DpiAction::Shift, 0x07),
];

/// One button's 4 bytes: type 0x80 is a HID report (subtype 1 mouse buttons as a big-endian
/// bitmask, 2 a key with modifiers, 3 a consumer usage, 0 nothing), 0x90 a special function.
pub fn decode(b: [u8; 4]) -> ButtonAction {
    match b {
        [0x80, 0x00, 0, 0] => ButtonAction::Off,
        [0x80, 0x01, hi, lo] => {
            let mask = u16::from_be_bytes([hi, lo]);
            if mask.count_ones() == 1 {
                ButtonAction::Mouse {
                    button: mask.trailing_zeros() as u8 + 1,
                }
            } else {
                ButtonAction::Other
            }
        }
        [0x80, 0x02, modifiers, key] => ButtonAction::Key { modifiers, key },
        [0x80, 0x03, hi, lo] => ButtonAction::Media {
            usage: u16::from_be_bytes([hi, lo]),
        },
        [0x90, code, _, _] => DPI_CODES
            .iter()
            .find(|(_, c)| *c == code)
            .map_or(ButtonAction::Other, |(action, _)| ButtonAction::Dpi {
                action: *action,
            }),
        _ => ButtonAction::Other,
    }
}

pub fn encode(action: ButtonAction) -> Option<[u8; 4]> {
    Some(match action {
        ButtonAction::Off => [0x80, 0x00, 0, 0],
        ButtonAction::Mouse { button } if (1..=16).contains(&button) => {
            let [hi, lo] = (1u16 << (button - 1)).to_be_bytes();
            [0x80, 0x01, hi, lo]
        }
        ButtonAction::Mouse { .. } => return None,
        ButtonAction::Key { modifiers, key } => [0x80, 0x02, modifiers, key],
        ButtonAction::Media { usage } => {
            let [hi, lo] = usage.to_be_bytes();
            [0x80, 0x03, hi, lo]
        }
        ButtonAction::Dpi { action } => {
            let code = DPI_CODES.iter().find(|(a, _)| *a == action)?.1;
            [0x90, code, 0, 0]
        }
        ButtonAction::Other => return None,
    })
}

/// Whether AnyGear lets a button be given this action: the five mouse buttons, a plain key
/// (with any modifiers) or modifiers alone, a listed media key, a DPI action, or nothing.
pub fn action_allowed(action: ButtonAction) -> bool {
    match action {
        ButtonAction::Mouse { button } => (1..=5).contains(&button),
        ButtonAction::Key { modifiers, key } => {
            (key == 0 && modifiers != 0) || crate::keycodes::basic(u16::from(key))
        }
        ButtonAction::Media { usage } => MEDIA_USAGES.contains(&usage),
        ButtonAction::Dpi { .. } | ButtonAction::Off => true,
        ButtonAction::Other => false,
    }
}

/// The memory description, if it is a layout AnyGear knows (memory model 1, profile formats 1
/// to 5, sectors big enough to hold a profile). Anything else is left alone.
pub fn layout<T: Transport>(dev: &mut Hidpp<T>) -> Result<Layout, HidppError> {
    let r = dev.call(ONBOARD_PROFILES, DESCRIBE, &[])?;
    let sector_size = u16::from_be_bytes([r[7], r[8]]);
    let known = r[0] == 1 && (1..=5).contains(&r[1]) && r[2] == 1;
    if !known || !(0xd0..=0x1000).contains(&sector_size) || r[3] == 0 {
        return Err(HidppError::Unsupported);
    }
    Ok(Layout {
        sector_size,
        buttons: r[5].min(BUTTON_SLOTS as u8),
        profiles: r[3],
    })
}

pub fn read_sector<T: Transport>(
    dev: &mut Hidpp<T>,
    sector: u16,
    size: u16,
) -> Result<Vec<u8>, HidppError> {
    let mut out = Vec::with_capacity(usize::from(size));
    let mut offset = 0u16;
    while offset < size {
        // The last read starts 16 bytes before the end, so it never runs past the sector.
        let at = offset.min(size - 16);
        let [sh, sl] = sector.to_be_bytes();
        let [oh, ol] = at.to_be_bytes();
        let r = dev.call(ONBOARD_PROFILES, READ, &[sh, sl, oh, ol])?;
        out.extend_from_slice(&r[usize::from(offset - at)..16]);
        offset = at + 16;
    }
    Ok(out)
}

/// The profile sector the mouse uses now. The mouse numbers profiles from 1, the same as their
/// sectors; a factory profile (sector 0x0101 and up) is read-only, so it isn't offered.
fn active_sector<T: Transport>(dev: &mut Hidpp<T>, layout: Layout) -> Result<u16, HidppError> {
    let r = dev.call(ONBOARD_PROFILES, GET_PROFILE, &[])?;
    let sector = u16::from_be_bytes([r[0], r[1]]);
    if sector == 0 || sector > u16::from(layout.profiles) {
        return Err(HidppError::Unsupported);
    }
    Ok(sector)
}

fn listed_enabled(directory: &[u8], sector: u16) -> bool {
    directory
        .chunks(4)
        .take_while(|e| e.len() == 4 && u16::from_be_bytes([e[0], e[1]]) != 0xffff)
        .any(|e| u16::from_be_bytes([e[0], e[1]]) == sector && e[2] != 0)
}

/// The profile the mouse uses now, if its memory is one AnyGear understands and the sector's
/// checksum is right.
pub fn read_profile<T: Transport>(dev: &mut Hidpp<T>) -> Result<Profile, HidppError> {
    let layout = layout(dev)?;
    let sector = active_sector(dev, layout)?;
    let bytes = read_sector(dev, sector, layout.sector_size)?;
    if !sector_ok(&bytes) {
        return Err(HidppError::Unsupported);
    }
    Ok(Profile {
        sector,
        bytes,
        layout,
    })
}

/// Writes a changed profile back to its sector and reads it back to check every byte landed.
/// With `reload` (onboard memory on) the mouse then loads it again, so the change takes effect
/// at once. The sector must still be the one in use and listed as enabled in the directory.
pub fn write_profile<T: Transport>(
    dev: &mut Hidpp<T>,
    profile: &Profile,
    reload: bool,
) -> Result<(), HidppError> {
    let layout = profile.layout;
    if profile.bytes.len() != usize::from(layout.sector_size)
        || active_sector(dev, layout)? != profile.sector
    {
        return Err(HidppError::Unsupported);
    }
    let directory = read_sector(dev, 0, layout.sector_size)?;
    if !sector_ok(&directory) || !listed_enabled(&directory, profile.sector) {
        return Err(HidppError::Unsupported);
    }
    let mut bytes = profile.bytes.clone();
    seal(&mut bytes);
    let [sh, sl] = profile.sector.to_be_bytes();
    let [nh, nl] = layout.sector_size.to_be_bytes();
    dev.call(ONBOARD_PROFILES, WRITE_START, &[sh, sl, 0, 0, nh, nl])?;
    for chunk in bytes.chunks(16) {
        // A sector that isn't a whole number of chunks ends padded with 0xFF, as empty memory is.
        let mut data = [0xffu8; 16];
        data[..chunk.len()].copy_from_slice(chunk);
        dev.call(ONBOARD_PROFILES, WRITE, &data)?;
    }
    dev.call(ONBOARD_PROFILES, WRITE_END, &[])?;
    if read_sector(dev, profile.sector, layout.sector_size)? != bytes {
        return Err(HidppError::NotKept);
    }
    if reload {
        let [hi, lo] = profile.sector.to_be_bytes();
        dev.call(ONBOARD_PROFILES, SET_PROFILE, &[hi, lo])?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Profile sector 1 as read from the owner's Superlight on 2026-12-02 (255 bytes).
    pub(crate) fn superlight() -> Profile {
        let mut b = vec![0xffu8; 255];
        b[..17].copy_from_slice(&[
            0x01, 0x01, 0x01, 0x90, 0x01, 0x20, 0x03, 0x40, 0x06, 0x80, 0x0c, 0x00, 0x19, 0xff,
            0xff, 0xff, 0xff,
        ]);
        b[17] = 0x00;
        let buttons = [
            0x80, 0x01, 0x00, 0x01, 0x80, 0x01, 0x00, 0x02, 0x80, 0x01, 0x00, 0x04, 0x80, 0x01,
            0x00, 0x08, 0x80, 0x01, 0x00, 0x10,
        ];
        b[0x20..0x34].copy_from_slice(&buttons);
        b[0x60..0x74].copy_from_slice(&buttons);
        let name: Vec<u8> = "PROFILE_NAME_DEFAULT"
            .encode_utf16()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        b[0xa0..0xa0 + name.len()].copy_from_slice(&name);
        b[0xa0 + name.len()..0xd0].fill(0);
        b[0xfd] = 0x0b;
        b[0xfe] = 0xc5;
        Profile {
            sector: 1,
            bytes: b,
            layout: LAYOUT,
        }
    }

    pub(crate) const LAYOUT: Layout = Layout {
        sector_size: 255,
        buttons: 5,
        profiles: 5,
    };

    #[test]
    fn the_recorded_sector_checks_out() {
        assert!(sector_ok(&superlight().bytes));
    }

    #[test]
    fn reads_steps_rate_and_buttons() {
        let p = superlight();
        assert_eq!(p.stages(), (vec![400, 800, 1600, 3200, 6400], 1, 1));
        assert_eq!(p.rate_hz(), 1000);
        assert_eq!(
            p.buttons(),
            (1..=5)
                .map(|button| ButtonAction::Mouse { button })
                .collect::<Vec<_>>()
        );
        assert!(p.keeps_left_click());
    }

    #[test]
    fn changes_only_the_fields_it_owns() {
        let before = superlight();
        let mut p = before.clone();
        p.set_stages(&[800, 1600], 0, 1);
        p.set_rate_hz(500);
        p.set_button(
            4,
            ButtonAction::Dpi {
                action: DpiAction::Shift,
            },
        )
        .unwrap();
        assert_eq!(p.stages(), (vec![800, 1600], 0, 1));
        assert_eq!(p.rate_hz(), 500);
        assert_eq!(
            p.button(4),
            ButtonAction::Dpi {
                action: DpiAction::Shift
            }
        );
        let changed: Vec<usize> = (0..255)
            .filter(|&i| p.bytes[i] != before.bytes[i])
            .collect();
        // Rate, start step, the DPI words and button 5's four bytes; nothing else.
        assert!(changed
            .iter()
            .all(|&i| i <= 12 || (0x30..0x34).contains(&i)));
        seal(&mut p.bytes);
        assert!(sector_ok(&p.bytes));
    }

    #[test]
    fn button_actions_round_trip() {
        let actions = [
            ButtonAction::Mouse { button: 3 },
            ButtonAction::Key {
                modifiers: 0x01,
                key: 0x06,
            },
            ButtonAction::Media { usage: 0x00e9 },
            ButtonAction::Dpi {
                action: DpiAction::Cycle,
            },
            ButtonAction::Off,
        ];
        for a in actions {
            assert_eq!(decode(encode(a).unwrap()), a);
        }
        assert_eq!(encode(ButtonAction::Other), None);
        assert_eq!(decode([0x00, 0x01, 0x00, 0x20]), ButtonAction::Other);
        assert_eq!(decode([0xff, 0xff, 0xff, 0xff]), ButtonAction::Other);
    }

    #[test]
    fn refuses_what_it_does_not_offer() {
        assert!(action_allowed(ButtonAction::Key {
            modifiers: 0x01,
            key: 0x06
        }));
        assert!(action_allowed(ButtonAction::Key {
            modifiers: 0x02,
            key: 0
        }));
        assert!(!action_allowed(ButtonAction::Key {
            modifiers: 0,
            key: 0
        }));
        assert!(!action_allowed(ButtonAction::Key {
            modifiers: 0,
            key: 0xf0
        }));
        assert!(!action_allowed(ButtonAction::Media { usage: 0x0030 }));
        assert!(!action_allowed(ButtonAction::Mouse { button: 9 }));
        assert!(!action_allowed(ButtonAction::Other));
    }

    #[test]
    fn notices_a_mouse_without_a_left_click() {
        let mut p = superlight();
        p.set_button(0, ButtonAction::Off).unwrap();
        assert!(!p.keeps_left_click());
        p.set_button(3, ButtonAction::Mouse { button: 1 }).unwrap();
        assert!(p.keeps_left_click());
    }

    #[test]
    fn offers_the_same_media_keys_as_the_app() {
        #[derive(serde::Deserialize)]
        struct Fixture {
            usages: Vec<u16>,
        }
        let f: Fixture =
            serde_json::from_str(include_str!("../../../tests/fixtures/mouse_media.json")).unwrap();
        let mut ours = MEDIA_USAGES.to_vec();
        let mut theirs = f.usages;
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
    }

    #[test]
    fn the_directory_lists_enabled_sectors() {
        let mut d = vec![0xffu8; 255];
        d[..20].copy_from_slice(&[
            0, 1, 1, 0xff, 0, 2, 0, 0xff, 0, 3, 0, 0xff, 0, 4, 0, 0xff, 0, 5, 0, 0xff,
        ]);
        assert!(listed_enabled(&d, 1));
        assert!(!listed_enabled(&d, 2));
        assert!(!listed_enabled(&d, 9));
    }
}
