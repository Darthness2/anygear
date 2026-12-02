//! Lights the G29's rev lights one more at a time, then turns them off, through the same
//! definition-gated path as the service (`device.lights`), and checks that a sixth is refused.
//! Harmless: games take the lights over, and the wheel forgets them when unplugged.
//!
//! cargo run -p anygear-core --example g29_leds
use anygear_core::controls::{Controls, HidControls};
use anygear_core::store::Store;
use anygear_core::{group_devices, Discovery, HidDiscovery};

fn main() {
    let device = group_devices(&HidDiscovery.enumerate().expect("list devices"))
        .into_iter()
        .find(|d| d.vendor_id == 0x046d && d.product_id == 0xc24f)
        .expect("G29 plugged in");
    let controls = HidControls::new(Store::new(
        std::env::temp_dir().join("anygear-wheel").join("s.json"),
    ));
    let mut ok = true;
    for count in [1u8, 2, 3, 4, 5, 0] {
        match controls.lights(&device, count) {
            Ok(()) => println!("{count} lit: accepted"),
            Err(e) => {
                println!("{count} lit: FAILED: {e}");
                ok = false;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    match controls.lights(&device, 6) {
        Err(e) => println!("6 lit: refused as it should be ({e})"),
        Ok(()) => {
            println!("6 lit: ACCEPTED, but the G29 has five");
            ok = false;
            let _ = controls.lights(&device, 0);
        }
    }
    println!("{}", if ok { "ALL PASSED" } else { "SOME FAILED" });
}
