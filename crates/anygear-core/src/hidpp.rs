//! Logitech HID++: version 2.0 feature requests, plus the few version 1.0 receiver register
//! reads needed to find out what is paired to a receiver.
//!
//! Message layout (long report): `[0x11, device_index, feature_index, function << 4 | swid,
//! params...]`, 20 bytes. Replies echo the first four bytes. Errors come back as
//! `[_, index, 0xFF, feature_index, function|swid, code]` (2.0) or
//! `[0x10, index, 0x8F, sub_id, address, code]` (1.0, also used by receivers for asleep devices).

use std::collections::HashMap;
use std::time::Duration;

use crate::clock::Instant;

use crate::transport::Transport;

pub const SHORT: u8 = 0x10;
pub const LONG: u8 = 0x11;
/// Device index of a device plugged in by cable, or of the receiver itself.
pub const WIRED: u8 = 0xff;
/// Identifies AnyGear's requests among other software talking to the same device.
const SWID: u8 = 0x0b;
const TIMEOUT: Duration = Duration::from_millis(600);

/// The HID collections a HID++ device uses: (usage page, usage, report ID written to it).
pub const COLLECTIONS: [(u16, u16, Option<u8>); 2] =
    [(0xff00, 0x0002, Some(LONG)), (0xff00, 0x0001, Some(SHORT))];

/// The collections to open for HID++ on this device. Mice and receivers use [`COLLECTIONS`].
/// Headsets and G keyboards put HID++ on another vendor page (which one isn't recorded in any
/// source AnyGear uses), so there every vendor collection is opened, a usage ending in 2 taking
/// long reports and one ending in 1 short ones. Not yet tried on a real one.
pub fn collections(device: &crate::device::PhysicalDevice) -> Vec<(u16, u16, Option<u8>)> {
    let standard = device
        .interfaces
        .iter()
        .any(|i| i.usage_page == 0xff00 && (i.usage == 1 || i.usage == 2));
    if standard {
        return COLLECTIONS.to_vec();
    }
    let mut out: Vec<(u16, u16, Option<u8>)> = device
        .interfaces
        .iter()
        .filter(|i| i.usage_page >= 0xff00)
        .map(|i| {
            let report = match i.usage & 0xff {
                2 => Some(LONG),
                1 => Some(SHORT),
                _ => None,
            };
            (i.usage_page, i.usage, report)
        })
        .collect();
    // Long reports first: requests go out as long reports.
    out.sort_by_key(|(_, _, r)| match r {
        Some(LONG) => 0,
        Some(_) => 1,
        None => 2,
    });
    out.dedup();
    out
}

#[derive(thiserror::Error, Debug, PartialEq, Eq)]
pub enum HidppError {
    #[error("the device isn't responding. It may be asleep or switched off")]
    NotResponding,
    #[error("the device doesn't support this feature")]
    Unsupported,
    #[error("the device rejected the request (HID++ error {0:#04x})")]
    Rejected(u8),
    #[error("the value isn't one this device accepts")]
    InvalidValue,
    #[error("onboard memory is on, so the device uses the settings saved in it. Turn onboard memory off to change this")]
    OnboardMemoryOn,
    #[error("the device didn't keep the change: reading it back gave something else")]
    NotKept,
    #[error("one button has to stay the left click, or the mouse couldn't click anything")]
    NeedsLeftClick,
    #[error("could not talk to the device: {0}")]
    Io(String),
}

impl From<std::io::Error> for HidppError {
    fn from(e: std::io::Error) -> Self {
        HidppError::Io(e.to_string())
    }
}

/// HID++ 1.0 error codes that mean "the paired device can't be reached right now".
fn is_unreachable(code: u8) -> bool {
    matches!(code, 0x04 | 0x08 | 0x09)
}

/// One HID++ 2.0 device (behind a receiver or wired).
pub struct Hidpp<T: Transport> {
    transport: T,
    index: u8,
    features: HashMap<u16, u8>,
}

impl<T: Transport> Hidpp<T> {
    pub fn new(transport: T, index: u8) -> Self {
        Self {
            transport,
            index,
            features: HashMap::new(),
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Calls `function` of the feature with ID `feature` and returns the 16 parameter bytes.
    pub fn call(
        &mut self,
        feature: u16,
        function: u8,
        params: &[u8],
    ) -> Result<[u8; 16], HidppError> {
        let index = self.feature_index(feature)?;
        self.raw(index, function, params)
    }

    /// Whether the device has a feature, asking it once and remembering the answer.
    pub fn has(&mut self, feature: u16) -> Result<bool, HidppError> {
        match self.feature_index(feature) {
            Ok(_) => Ok(true),
            Err(HidppError::Unsupported) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn feature_index(&mut self, feature: u16) -> Result<u8, HidppError> {
        if feature == 0x0000 {
            return Ok(0);
        }
        if let Some(index) = self.features.get(&feature) {
            return if *index == 0 {
                Err(HidppError::Unsupported)
            } else {
                Ok(*index)
            };
        }
        // Root (index 0), function 0: GetFeature(feature id) -> index, 0 if absent.
        let reply = self.raw(0, 0, &feature.to_be_bytes())?;
        self.features.insert(feature, reply[0]);
        if reply[0] == 0 {
            Err(HidppError::Unsupported)
        } else {
            Ok(reply[0])
        }
    }

    fn raw(&self, feature_index: u8, function: u8, params: &[u8]) -> Result<[u8; 16], HidppError> {
        let mut request = [0u8; 20];
        request[0] = LONG;
        request[1] = self.index;
        request[2] = feature_index;
        request[3] = (function << 4) | SWID;
        request[4..4 + params.len()].copy_from_slice(params);
        self.transport.write(&request)?;

        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            let Some(reply) = self.transport.read(deadline - Instant::now())? else {
                break;
            };
            if reply.len() < 6 || reply[1] != self.index {
                continue;
            }
            // HID++ 2.0 error for our request.
            if reply[2] == 0xff && reply[3] == feature_index && reply[4] == request[3] {
                return Err(match reply[5] {
                    0x02 | 0x03 => HidppError::InvalidValue,
                    0x05 | 0x07 => HidppError::Unsupported,
                    code => HidppError::Rejected(code),
                });
            }
            // HID++ 1.0 error from the receiver about our request (device unreachable).
            if reply[0] == SHORT
                && reply[2] == 0x8f
                && reply[3] == feature_index
                && reply[4] == request[3]
            {
                return Err(if is_unreachable(reply[5]) {
                    HidppError::NotResponding
                } else {
                    HidppError::Rejected(reply[5])
                });
            }
            if reply[2] == feature_index && reply[3] == request[3] {
                let mut out = [0u8; 16];
                let n = (reply.len() - 4).min(16);
                out[..n].copy_from_slice(&reply[4..4 + n]);
                return Ok(out);
            }
            // Anything else (movement, other software's replies) is not ours.
        }
        Err(HidppError::NotResponding)
    }
}

/// Logitech Bolt receivers list what is paired to them in another register than Unifying and
/// Lightspeed receivers do.
pub const BOLT_RECEIVER: u16 = 0xc548;

/// Logitech receivers' USB product IDs (Bolt, Unifying, Nano and Lightspeed), as Solaar lists
/// them (GPL, facts only), plus 0xc543, the G Pro 2 Lightspeed's (from logirgb issue 1). Only these are asked what is paired to them: a mouse or keyboard
/// plugged in by cable also has HID++ collections, but receiver register requests aren't meant
/// for it, and one AnyGear has no definition for must be left alone.
pub const RECEIVERS: [u16; 24] = [
    0xc548, // Bolt
    0xc52b, 0xc532, // Unifying
    0xc518, 0xc51a, 0xc51b, 0xc521, 0xc525, 0xc526, 0xc52e, 0xc52f, 0xc531, 0xc534, 0xc535,
    0xc537, // Nano
    0xc539, 0xc53a, 0xc53d, 0xc53f, 0xc541, 0xc543, 0xc545, 0xc547, 0xc54d, // Lightspeed
];

/// Whether this Logitech product ID is a receiver.
pub fn is_receiver(product_id: u16) -> bool {
    RECEIVERS.contains(&product_id)
}

/// Reads the wireless product IDs paired to a Logitech receiver, by slot (1 to 6).
/// Uses only HID++ 1.0 register reads, which never change the receiver.
///
/// Long register 0xB5 (pairing information) answers per slot: Unifying and Lightspeed receivers
/// at sub-address 0x1F + slot, with the ID big-endian at bytes 3-4 of the data; Bolt receivers at
/// 0x50 + slot, little-endian at bytes 2-3 (as Solaar documents; GPL, facts only).
pub fn receiver_paired_wpids<T: Transport>(
    transport: &T,
    bolt: bool,
) -> Result<Vec<(u8, u16)>, HidppError> {
    let mut paired = Vec::new();
    for slot in 1..=6u8 {
        let sub = if bolt { 0x50 + slot } else { 0x1f + slot };
        let request = [SHORT, WIRED, 0x83, 0xb5, sub, 0, 0];
        transport.write(&request)?;
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            let Some(reply) = transport.read(deadline - Instant::now())? else {
                break;
            };
            if reply.len() < 6 || reply[1] != WIRED {
                continue;
            }
            if reply[2] == 0x8f && reply[3] == 0x83 && reply[4] == 0xb5 {
                break; // Empty slot.
            }
            if reply[0] == LONG && reply[2] == 0x83 && reply[3] == 0xb5 && reply[4] == sub {
                if reply.len() >= 9 {
                    let wpid = if bolt {
                        u16::from_le_bytes([reply[6], reply[7]])
                    } else {
                        u16::from_be_bytes([reply[7], reply[8]])
                    };
                    paired.push((slot, wpid));
                }
                break;
            }
        }
    }
    Ok(paired)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::transport::MockTransport;

    #[test]
    fn only_receivers_count_as_receivers() {
        assert!(is_receiver(0xc547)); // Lightspeed
        assert!(is_receiver(0xc54d)); // Lightspeed (Superlight 2's)
        assert!(is_receiver(BOLT_RECEIVER));
        assert!(!is_receiver(0xc09b)); // Superlight 2 by cable
        assert!(!is_receiver(0xc094)); // Superlight by cable
        assert!(!is_receiver(0xc24f)); // G29
    }

    /// A long request to device 1 for (feature index, function) with params.
    pub fn req(index: u8, feature_index: u8, function: u8, params: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; 20];
        r[0] = LONG;
        r[1] = index;
        r[2] = feature_index;
        r[3] = (function << 4) | SWID;
        r[4..4 + params.len()].copy_from_slice(params);
        r
    }

    /// The matching long reply with payload.
    pub fn rep(index: u8, feature_index: u8, function: u8, payload: &[u8]) -> Vec<u8> {
        req(index, feature_index, function, payload)
    }

    /// Root.GetFeature exchange: `feature` lives at `at` (0 = absent).
    pub fn root(index: u8, feature: u16, at: u8) -> (Vec<u8>, Vec<Vec<u8>>) {
        (
            req(index, 0, 0, &feature.to_be_bytes()),
            vec![rep(index, 0, 0, &[at, 0, 0])],
        )
    }

    #[test]
    fn resolves_feature_then_calls_it() {
        let mock = MockTransport::new(vec![
            root(1, 0x8060, 7),
            (req(1, 7, 1, &[]), vec![rep(1, 7, 1, &[1])]),
        ]);
        let mut dev = Hidpp::new(mock, 1);
        assert_eq!(dev.call(0x8060, 1, &[]).unwrap()[0], 1);
        assert!(dev.transport().finished());
    }

    #[test]
    fn feature_index_is_cached() {
        let mock = MockTransport::new(vec![
            root(1, 0x8060, 7),
            (req(1, 7, 1, &[]), vec![rep(1, 7, 1, &[2])]),
            (req(1, 7, 1, &[]), vec![rep(1, 7, 1, &[2])]),
        ]);
        let mut dev = Hidpp::new(mock, 1);
        dev.call(0x8060, 1, &[]).unwrap();
        dev.call(0x8060, 1, &[]).unwrap();
        assert!(dev.transport().finished());
    }

    #[test]
    fn missing_feature_is_unsupported() {
        let mock = MockTransport::new(vec![root(1, 0x1004, 0)]);
        let mut dev = Hidpp::new(mock, 1);
        assert!(!dev.has(0x1004).unwrap());
        assert_eq!(
            dev.call(0x1004, 1, &[]).unwrap_err(),
            HidppError::Unsupported
        );
    }

    #[test]
    fn unrelated_reports_are_skipped() {
        let movement = vec![0x02, 0x01, 0x00, 0x05, 0x00, 0xfe, 0x00];
        let other_software = rep(1, 7, 1, &[9])
            .iter()
            .enumerate()
            .map(|(i, b)| if i == 3 { 0x1a } else { *b })
            .collect();
        let mock = MockTransport::new(vec![
            root(1, 0x8060, 7),
            (
                req(1, 7, 1, &[]),
                vec![movement, other_software, rep(1, 7, 1, &[4])],
            ),
        ]);
        let mut dev = Hidpp::new(mock, 1);
        assert_eq!(dev.call(0x8060, 1, &[]).unwrap()[0], 4);
    }

    #[test]
    fn asleep_device_is_not_responding() {
        // Real reply from the owner's receiver while the Superlight was asleep.
        let mock = MockTransport::new(vec![(
            req(1, 0, 0, &[0x80, 0x60]),
            vec![vec![0x10, 0x01, 0x8f, 0x00, 0x0b, 0x08, 0x00]],
        )]);
        let mut dev = Hidpp::new(mock, 1);
        assert_eq!(
            dev.call(0x8060, 1, &[]).unwrap_err(),
            HidppError::NotResponding
        );
    }

    #[test]
    fn hidpp20_error_is_reported() {
        let mut error = vec![LONG, 1, 0xff, 7, (2 << 4) | SWID, 0x02];
        error.resize(20, 0);
        let mock = MockTransport::new(vec![root(1, 0x8060, 7), (req(1, 7, 2, &[3]), vec![error])]);
        let mut dev = Hidpp::new(mock, 1);
        assert_eq!(
            dev.call(0x8060, 2, &[3]).unwrap_err(),
            HidppError::InvalidValue
        );
    }

    #[test]
    fn silence_is_not_responding() {
        let mock = MockTransport::new(vec![(req(1, 0, 0, &[0x80, 0x60]), vec![])]);
        let mut dev = Hidpp::new(mock, 1);
        assert_eq!(
            dev.call(0x8060, 1, &[]).unwrap_err(),
            HidppError::NotResponding
        );
    }

    #[test]
    fn reads_receiver_pairings() {
        // Slot 1 reply recorded from the owner's receiver: wireless ID 0x4093 (Superlight).
        let slot1 = vec![
            0x11, 0xff, 0x83, 0xb5, 0x20, 0x07, 0x08, 0x40, 0x93, 0x11, 0x00, 0x02, 0xb1, 0, 0, 0,
            0, 0xa4, 0, 0,
        ];
        let empty = |sub: u8| vec![0x10, 0xff, 0x8f, 0x83, 0xb5, 0x09, 0x00, sub];
        let mut script = vec![(vec![SHORT, WIRED, 0x83, 0xb5, 0x20, 0, 0], vec![slot1])];
        for slot in 2..=6u8 {
            script.push((
                vec![SHORT, WIRED, 0x83, 0xb5, 0x1f + slot, 0, 0],
                vec![empty(slot)],
            ));
        }
        let mock = MockTransport::new(script);
        assert_eq!(
            receiver_paired_wpids(&mock, false).unwrap(),
            vec![(1, 0x4093)]
        );
    }

    #[test]
    fn reads_bolt_receiver_pairings() {
        // Slot 2 holds a mouse with wireless ID 0xB034 (MX Master 3S), little-endian.
        let empty = |sub: u8| vec![0x10, 0xff, 0x8f, 0x83, 0xb5, 0x02, 0x00, sub];
        let slot2 = vec![
            0x11, 0xff, 0x83, 0xb5, 0x52, 0x02, 0x34, 0xb0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let script = (1..=6u8)
            .map(|slot| {
                let sub = 0x50 + slot;
                let reply = if slot == 2 { slot2.clone() } else { empty(sub) };
                (vec![SHORT, WIRED, 0x83, 0xb5, sub, 0, 0], vec![reply])
            })
            .collect();
        let mock = MockTransport::new(script);
        assert_eq!(
            receiver_paired_wpids(&mock, true).unwrap(),
            vec![(2, 0xb034)]
        );
    }
}
