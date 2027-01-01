//! Prints which audio devices have sound passing through them right now.
fn main() {
    for d in anygear_core::audio::system("equalizer.json".into())
        .list()
        .unwrap()
    {
        println!(
            "{:<6} active={} {}",
            format!("{:?}", d.direction),
            d.active,
            d.name
        );
    }
}
