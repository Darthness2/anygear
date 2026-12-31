//! The Logitech wheel family (G29 and relatives): rotation range, centring spring, rev lights and
//! the constant test force that measuring a force feedback curve needs.
//!
//! These wheels take 7-byte output reports on their joystick interface and never report the
//! settings back, so the service remembers what it last set. Command layouts follow the Linux
//! kernel's hid-lg4ff driver (checked 2026-11-27); this is an independent implementation.

use std::io;

use crate::transport::Transport;

/// The joystick interface the commands go to: (usage page, usage, report ID).
pub const COLLECTION: [(u16, u16, Option<u8>); 1] = [(0x0001, 0x0004, Some(0x00))];

/// The G29 in its native (PC) mode.
const G29: u16 = 0xc24f;

/// Prefixes the "no report ID" byte hidapi expects.
fn report(body: [u8; 7]) -> [u8; 8] {
    let mut r = [0u8; 8];
    r[1..].copy_from_slice(&body);
    r
}

/// Sets how far the wheel turns, lock to lock, in degrees.
pub fn range_report(degrees: u16) -> [u8; 8] {
    let [lo, hi] = degrees.to_le_bytes();
    report([0xf8, 0x81, lo, hi, 0, 0, 0])
}

/// The reports that set the centring spring to `percent` (0 turns it off).
pub fn centering_reports(percent: u8) -> Vec<[u8; 8]> {
    let percent = u32::from(percent.min(100));
    if percent == 0 {
        return vec![report([0xf5, 0, 0, 0, 0, 0, 0])];
    }
    let magnitude = percent * 0xffff / 100;
    let (mut a, b) = if magnitude <= 0xaaaa {
        (0x0c * magnitude, 0x80 * magnitude)
    } else {
        (
            0x0c * 0xaaaa + 0x06 * (magnitude - 0xaaaa),
            0x80 * 0xaaaa + 0xff * (magnitude - 0xaaaa),
        )
    };
    a >>= 1; // Every wheel except the old MOMO uses half the first coefficient.
    let byte = |v: u32| (v / 0xaaaa).min(255) as u8;
    vec![
        report([0xfe, 0x0d, byte(a), byte(a), byte(b), 0, 0]),
        report([0x14, 0, 0, 0, 0, 0, 0]),
    ]
}

/// Lights the first `count` of the wheel's rev lights (bit 0 is the first), the rest off.
pub fn lights_report(count: u8) -> [u8; 8] {
    let mask = ((1u16 << count.min(8)) - 1) as u8;
    report([0xf8, 0x12, mask, 0, 0, 0, 0])
}

/// Pushes the wheel with a constant force in slot 1: `level` from -1 to 1, the sign picking the
/// direction. 0x80 is no force, as in hid-lg4ff's `FF_CONSTANT`; a level of 0 stops the force.
pub fn constant_force_report(level: f32) -> [u8; 8] {
    let x = (128.0 + level.clamp(-1.0, 1.0) * 127.0).round() as u8;
    if x == 0x80 {
        return stop_force_report();
    }
    report([0x11, 0x08, x, 0x80, 0, 0, 0])
}

/// Stops the force in slot 1.
pub fn stop_force_report() -> [u8; 8] {
    report([0x13, 0, 0, 0, 0, 0, 0])
}

/// Slot 1 playing a constant force of zero, the state the wheel's drivers leave it in: they
/// start slot 1 once when the wheel connects and from then on only update its force (op `0xc`),
/// never start it again. Stopping it (`stop_force_report`) and leaving it stopped makes a game's
/// steering forces vanish until the wheel is turned off and on, so measuring ends with this.
/// Layout as new-lg4ff's slot setup (checked 2026-12-13): `11 00 <force> 00 00 00 00`, with
/// 0x80 for no force.
pub fn idle_force_report() -> [u8; 8] {
    report([0x11, 0x00, 0x80, 0, 0, 0, 0])
}

/// Makes a G29 drop off USB and come back, as if it had been unplugged and plugged in again, so
/// that the system's driver and games set it up afresh. `None` for wheels it isn't known for.
///
/// These are the two reports hid-lg4ff sends to put a G29 in its native mode "with detach"
/// (`lg4ff_mode_switch_ext09_g29`, checked 2026-12-25): go back to the starting mode on a USB
/// reset, then switch to the native mode and reconnect. AnyGear only knows the G29 in its native
/// mode, so the mode itself doesn't change. The driver never sends it to a wheel already in that
/// mode, so whether the wheel then reconnects has to be watched for, not assumed.
pub fn reconnect_reports(product_id: u16) -> Option<[[u8; 8]; 2]> {
    (product_id == G29).then(|| {
        [
            report([0xf8, 0x0a, 0, 0, 0, 0, 0]),
            report([0xf8, 0x09, 0x05, 0x01, 0x01, 0, 0]),
        ]
    })
}

pub fn set_lights<T: Transport>(t: &T, count: u8) -> io::Result<()> {
    t.write(&lights_report(count))
}

pub fn set_range<T: Transport>(t: &T, degrees: u16) -> io::Result<()> {
    t.write(&range_report(degrees))
}

pub fn set_centering<T: Transport>(t: &T, percent: u8) -> io::Result<()> {
    for r in centering_reports(percent) {
        t.write(&r)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MockTransport;

    #[test]
    fn range_is_little_endian_degrees() {
        assert_eq!(range_report(900), [0, 0xf8, 0x81, 0x84, 0x03, 0, 0, 0]);
        assert_eq!(range_report(40), [0, 0xf8, 0x81, 40, 0, 0, 0, 0]);
    }

    #[test]
    fn centering_off_is_one_report() {
        assert_eq!(centering_reports(0), vec![[0, 0xf5, 0, 0, 0, 0, 0, 0]]);
    }

    #[test]
    fn centering_matches_the_kernel_formula() {
        // 50%: magnitude 32767 (below 0xaaaa): a = (12 * 32767) >> 1 = 196602, b = 128 * 32767.
        let r = centering_reports(50);
        assert_eq!(r[0], [0, 0xfe, 0x0d, 4, 4, 95, 0, 0]);
        assert_eq!(r[1], [0, 0x14, 0, 0, 0, 0, 0, 0]);
        // 100%: magnitude 0xffff, above 0xaaaa.
        assert_eq!(centering_reports(100)[0], [0, 0xfe, 0x0d, 7, 7, 255, 0, 0]);
    }

    #[test]
    fn centering_above_100_is_capped() {
        assert_eq!(centering_reports(250), centering_reports(100));
    }

    #[test]
    fn lights_the_first_count_and_no_more() {
        assert_eq!(lights_report(0), [0, 0xf8, 0x12, 0, 0, 0, 0, 0]);
        assert_eq!(lights_report(1), [0, 0xf8, 0x12, 0x01, 0, 0, 0, 0]);
        assert_eq!(lights_report(5), [0, 0xf8, 0x12, 0x1f, 0, 0, 0, 0]);
        assert_eq!(lights_report(8), [0, 0xf8, 0x12, 0xff, 0, 0, 0, 0]);
        assert_eq!(lights_report(200), lights_report(8), "capped");
    }

    #[test]
    fn constant_force_follows_hid_lg4ff() {
        assert_eq!(
            constant_force_report(1.0),
            [0, 0x11, 0x08, 0xff, 0x80, 0, 0, 0]
        );
        assert_eq!(
            constant_force_report(-1.0),
            [0, 0x11, 0x08, 0x01, 0x80, 0, 0, 0]
        );
        assert_eq!(
            constant_force_report(0.5),
            [0, 0x11, 0x08, 0xc0, 0x80, 0, 0, 0]
        );
        assert_eq!(
            constant_force_report(9.0),
            constant_force_report(1.0),
            "capped"
        );
        assert_eq!(constant_force_report(0.0), stop_force_report());
        assert_eq!(stop_force_report(), [0, 0x13, 0, 0, 0, 0, 0, 0]);
        assert_eq!(idle_force_report(), [0, 0x11, 0x00, 0x80, 0, 0, 0, 0]);
    }

    #[test]
    fn only_a_g29_is_reconnected_and_stays_in_its_native_mode() {
        assert_eq!(
            reconnect_reports(0xc24f),
            Some([
                [0, 0xf8, 0x0a, 0, 0, 0, 0, 0],
                [0, 0xf8, 0x09, 0x05, 0x01, 0x01, 0, 0],
            ])
        );
        // The same report would turn another wheel into something else.
        assert_eq!(reconnect_reports(0xc29b), None, "G27");
    }

    #[test]
    fn sends_reports_in_order() {
        let mock = MockTransport::new(vec![
            (centering_reports(50)[0].to_vec(), vec![]),
            (centering_reports(50)[1].to_vec(), vec![]),
            (range_report(540).to_vec(), vec![]),
        ]);
        set_centering(&mock, 50).unwrap();
        set_range(&mock, 540).unwrap();
        assert!(mock.finished());
    }
}
