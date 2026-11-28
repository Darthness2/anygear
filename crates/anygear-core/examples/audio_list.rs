//! Lists this computer's audio devices with their current settings (read-only).
fn main() {
    match anygear_core::audio::system().list() {
        Ok(devices) => {
            for d in devices {
                println!(
                    "{:<6} {}{}  vol {:>3}%{} bal {:?} fmt {:?} kind {:?}\n       id {}",
                    format!("{:?}", d.direction),
                    d.name,
                    if d.is_default { " (default)" } else { "" },
                    d.volume,
                    if d.muted { " muted" } else { "" },
                    d.balance,
                    d.format
                        .map(|f| format!("{}-bit {} Hz {}ch", f.bits, f.sample_rate, f.channels)),
                    d.form_factor,
                    d.id
                );
            }
        }
        Err(e) => println!("error: {e}"),
    }
}
