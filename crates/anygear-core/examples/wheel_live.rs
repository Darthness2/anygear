//! Prints a wheel's live steering, pedals and buttons a few times a second, through the same
//! definition-gated path as the app (read-only).
//!
//! cargo run -p anygear-core --example wheel_live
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
    for _ in 0..8 {
        let t = std::time::Instant::now();
        match controls.inputs(&device) {
            Ok(Some(live)) => println!("{:>4} ms  {live:?}", t.elapsed().as_millis()),
            Ok(None) => println!("no live input for this device"),
            Err(e) => println!("error: {e}"),
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}
