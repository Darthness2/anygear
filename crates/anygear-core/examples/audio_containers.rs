//! Prints each audio endpoint with the physical device (container) it belongs to.
fn main() {
    for d in anygear_core::audio::system("equalizer.json".into())
        .list()
        .unwrap()
    {
        println!(
            "{:<6} {:<40} {}",
            format!("{:?}", d.direction),
            d.name,
            d.container.unwrap_or_default()
        );
    }
}
