//! Sets an audio device's format: audio_format <id> <sample rate> <bits>. Prints it afterwards.
use anygear_core::audio::{system, AudioFormat, AudioValue};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let audio = system("equalizer.json".into());
    let wanted = AudioFormat {
        sample_rate: a[2].parse().unwrap(),
        bits: a[3].parse().unwrap(),
        channels: 2,
    };
    match audio.set(&a[1], AudioValue::Format(wanted)) {
        Ok(()) => {
            let now = audio
                .list()
                .unwrap()
                .into_iter()
                .find(|d| d.id == a[1])
                .and_then(|d| d.format);
            println!("now {:?}", now);
        }
        Err(e) => println!("error: {e}"),
    }
}
