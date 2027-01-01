//! Makes the audio device with the given ID the default for its direction.
fn main() {
    let id = std::env::args().nth(1).expect("device id");
    let audio = anygear_core::audio::system("equalizer.json".into());
    audio
        .set(&id, anygear_core::audio::AudioValue::MakeDefault)
        .expect("set default");
    for d in audio.list().unwrap().into_iter().filter(|d| d.is_default) {
        println!("default {:?}: {}", d.direction, d.name);
    }
}
