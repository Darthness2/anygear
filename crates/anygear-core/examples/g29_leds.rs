//! Lights the G29's rev LEDs one by one, then turns them off. Harmless; used to check that the
//! wheel's joystick interface accepts output reports on this OS.
use anygear_core::transport::{HidTransport, Transport};
use anygear_core::{group_devices, Discovery, HidDiscovery};

fn main() {
    let devices = group_devices(&HidDiscovery.enumerate().unwrap());
    let wheel = devices
        .iter()
        .find(|d| d.vendor_id == 0x046d && d.product_id == 0xc24f)
        .expect("G29");
    let t = HidTransport::open(wheel, &[(0x0001, 0x0004, Some(0x00))])
        .expect("open joystick interface");
    for mask in [0x01u8, 0x03, 0x07, 0x0f, 0x1f, 0x00] {
        match t.write(&[0x00, 0xf8, 0x12, mask, 0, 0, 0, 0]) {
            Ok(()) => println!("leds {mask:05b}: sent"),
            Err(e) => {
                println!("leds {mask:05b}: failed: {e}");
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
