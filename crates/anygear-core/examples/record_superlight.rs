//! Records a read-only pass over a HID++ device behind a receiver (slot 1) and prints the
//! exchanges as a JSON fixture. Only reads are performed.
use anygear_core::hidpp::{Hidpp, COLLECTIONS};
use anygear_core::transport::{HidTransport, RecordingTransport};
use anygear_core::{group_devices, logitech, Discovery, HidDiscovery};

fn main() {
    let devices = group_devices(&HidDiscovery.enumerate().unwrap());
    let receiver = devices
        .iter()
        .find(|d| d.vendor_id == 0x046d && d.product_id == 0xc547)
        .expect("receiver");
    let transport = RecordingTransport::new(HidTransport::open(receiver, &COLLECTIONS).unwrap());
    let mut dev = Hidpp::new(transport, 1);
    // Wireless mice sleep after a minute idle: keep trying for a while so someone can wake it.
    let mut caps = None;
    for _ in 0..60 {
        match logitech::read_all(&mut dev) {
            Ok(c) => {
                caps = Some(c);
                break;
            }
            Err(anygear_core::hidpp::HidppError::NotResponding) => {
                eprintln!("asleep, move the mouse");
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            Err(e) => panic!("{e}"),
        }
    }
    let caps = caps.expect("the mouse never woke up");
    eprintln!("{caps:?}");
    // Keep only replies that answer the request (drop movement and other traffic).
    let exchanges: Vec<_> = dev
        .transport()
        .exchanges()
        .into_iter()
        .map(|(req, replies)| {
            let ours: Vec<Vec<u8>> = replies
                .into_iter()
                .filter(|r| {
                    r.len() >= 4
                        && r[1] == req[1]
                        && (r[2] == req[2] || r[2] == 0xff || r[2] == 0x8f)
                })
                .collect();
            (req, ours)
        })
        .collect();
    println!("{}", serde_json::to_string_pretty(&exchanges).unwrap());
}
