//! Driving Equalizer APO (<https://sourceforge.net/projects/equalizerapo/>), the free equaliser
//! that runs inside Windows' audio engine. Its installer lets every user change the files in its
//! config folder, so this needs no administrator rights. Facts from its wiki, "Configuration
//! reference" and "Developer documentation".
//!
//! AnyGear keeps its settings in a file of its own, `AnyGear.txt`, and adds one line to
//! `config.txt` that includes it. Nothing else in `config.txt` is touched: it may hold the
//! user's own work, or another app's.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use super::equalizer::{preamp, Setting, BANDS, Q};

const OURS: &str = "AnyGear.txt";
const MAIN: &str = "config.txt";

/// The `{guid}` at the end of a Windows endpoint id (`{0.0.0.00000000}.{guid}`), which is what
/// Equalizer APO's `Device:` line matches. Anything else is refused, as it goes in a config file.
pub(super) fn guid(id: &str) -> Option<&str> {
    let guid = &id[id.rfind('{')?..];
    let inner = guid.strip_prefix('{')?.strip_suffix('}')?;
    (inner.len() == 36 && inner.chars().all(|c| c.is_ascii_hexdigit() || c == '-')).then_some(guid)
}

/// The whole of `AnyGear.txt`.
fn render(all: &BTreeMap<String, Setting>) -> String {
    let mut lines = vec![
        "# Written by AnyGear, which replaces it on every change. Use the app instead.".into(),
    ];
    for (id, setting) in all.iter().filter(|(_, s)| s.on) {
        let Some(guid) = guid(id) else { continue };
        lines.push(format!("Device: {guid}"));
        // Undo whatever an earlier line in config.txt left selected.
        lines.push("Stage: post-mix".into());
        lines.push("Channel: all".into());
        lines.push(format!("Preamp: {:.1} dB", preamp(&setting.gains)));
        for (i, (hz, gain)) in BANDS.iter().zip(&setting.gains).enumerate() {
            if *gain != 0 {
                lines.push(format!(
                    "Filter {}: ON PK Fc {hz} Hz Gain {gain}.0 dB Q {Q}",
                    i + 1
                ));
            }
        }
    }
    // Leave later lines in config.txt applying to everything again.
    lines.push("Device: all".into());
    lines.join("\r\n") + "\r\n"
}

/// The lines of a config file that do something.
fn commands(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(':'))
        .map(|(command, rest)| (command.trim(), rest.trim()))
}

fn is_ours((command, rest): (&str, &str)) -> bool {
    command.eq_ignore_ascii_case("include") && rest.eq_ignore_ascii_case(OURS)
}

fn read_main(dir: &Path) -> Result<Vec<u8>, String> {
    match std::fs::read(dir.join(MAIN)) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("Couldn't read Equalizer APO's settings: {e}")),
    }
}

pub struct Found {
    /// `config.txt` includes AnyGear's file.
    pub included: bool,
    /// It also does other things, which add to AnyGear's.
    pub others: bool,
}

pub fn look(dir: &Path) -> Result<Found, String> {
    let bytes = read_main(dir)?;
    let text = String::from_utf8_lossy(&bytes);
    let changes_sound = |c: &(&str, &str)| {
        let name = c.0.to_ascii_lowercase();
        !is_ours(*c) && !matches!(name.as_str(), "device" | "stage" | "channel")
    };
    let included = commands(&text).any(is_ours);
    let others = commands(&text).any(|c| changes_sound(&c));
    Ok(Found { included, others })
}

/// The commands in the `config.txt` a new installation starts with: a demonstration that boosts
/// the bass, which would add to AnyGear's.
const EXAMPLE: [(&str, &str); 3] = [
    ("Preamp", "-6 dB"),
    ("Include", "example.txt"),
    ("GraphicEQ", "25 0; 40 0; 63 0; 100 0; 160 0; 250 0; 400 0; 630 0; 1000 0; 1600 0; 2500 0; 4000 0; 6300 0; 10000 0; 16000 0"),
];

/// Takes that demonstration out of an installation AnyGear has just made. Any other config is
/// the user's, and stays.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn clear_example(dir: &Path) {
    let Ok(bytes) = read_main(dir) else { return };
    if commands(&String::from_utf8_lossy(&bytes)).eq(EXAMPLE) {
        let _ = std::fs::write(dir.join(MAIN), format!("Include: {OURS}\r\n"));
        let _ = std::fs::write(dir.join(OURS), render(&BTreeMap::new()));
    }
}

/// Writes every output's setting and makes sure Equalizer APO reads it. It notices by itself.
pub fn write(dir: &Path, all: &BTreeMap<String, Setting>) -> Result<(), String> {
    let refused = |e: std::io::Error| {
        format!("Equalizer APO's settings folder didn't accept the change: {e}")
    };
    std::fs::write(dir.join(OURS), render(all)).map_err(refused)?;
    let bytes = read_main(dir)?;
    if commands(&String::from_utf8_lossy(&bytes)).any(is_ours) {
        return Ok(());
    }
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        return Err(format!(
            "Equalizer APO's config.txt is saved as UTF-16, so AnyGear left it alone. Add the line “Include: {OURS}” to it."
        ));
    }
    // Added to the end, never rewritten, so nothing already there can be lost.
    let gap = match bytes.last() {
        None | Some(b'\n') => "",
        Some(_) => "\r\n",
    };
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(MAIN))
        .and_then(|mut f| {
            f.write_all(format!("{gap}Device: all\r\nInclude: {OURS}\r\n").as_bytes())
        })
        .map_err(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "{0.0.0.00000000}.{1f2e3d4c-0011-2233-4455-66778899aabb}";

    fn on(gains: [i8; 10]) -> Setting {
        Setting {
            on: true,
            gains: gains.to_vec(),
        }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anygear-apo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_filters_for_the_outputs_that_are_on() {
        let off = Setting {
            on: false,
            gains: vec![5; 10],
        };
        let text = render(&BTreeMap::from([
            (ID.to_string(), on([0, 0, 0, 0, 0, 6, 0, -3, 0, 0])),
            (
                "{0.0.0.00000000}.{00000000-0011-2233-4455-66778899aabb}".to_string(),
                off,
            ),
        ]));
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(
            lines,
            [
                "Device: {1f2e3d4c-0011-2233-4455-66778899aabb}",
                "Stage: post-mix",
                "Channel: all",
                &format!("Preamp: {:.1} dB", preamp(&[0, 0, 0, 0, 0, 6, 0, -3, 0, 0])),
                "Filter 6: ON PK Fc 1000 Hz Gain 6.0 dB Q 1.41",
                "Filter 8: ON PK Fc 4000 Hz Gain -3.0 dB Q 1.41",
                "Device: all",
            ]
        );
    }

    #[test]
    fn an_id_that_isnt_an_endpoint_never_reaches_the_file() {
        for bad in ["", "speakers", "{0}.{x}\r\nInclude: evil.txt", "{é}"] {
            assert_eq!(guid(bad), None, "{bad}");
        }
    }

    #[test]
    fn adds_one_line_to_the_users_config_and_keeps_the_rest() {
        let dir = folder("keeps");
        // Not UTF-8, and no line ending at the end.
        let before = b"# caf\xe9\r\nPreamp: -6 dB\r\nInclude: example.txt".to_vec();
        std::fs::write(dir.join(MAIN), &before).unwrap();
        let all = BTreeMap::from([(ID.to_string(), on([1; 10]))]);
        write(&dir, &all).unwrap();
        write(&dir, &all).unwrap();
        let after = std::fs::read(dir.join(MAIN)).unwrap();
        assert!(after.starts_with(&before));
        assert_eq!(
            &after[before.len()..],
            b"\r\nDevice: all\r\nInclude: AnyGear.txt\r\n"
        );
        let found = look(&dir).unwrap();
        assert!(found.included && found.others);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn clears_only_the_example_a_new_installation_comes_with() {
        let dir = folder("example");
        let shipped = EXAMPLE.map(|(c, r)| format!("{c}: {r}")).join("\r\n");
        std::fs::write(dir.join(MAIN), format!("{shipped}\r\nPreamp: -1 dB")).unwrap();
        clear_example(&dir);
        assert!(
            look(&dir).unwrap().others,
            "a config with anything more stays"
        );

        std::fs::write(dir.join(MAIN), &shipped).unwrap();
        clear_example(&dir);
        let found = look(&dir).unwrap();
        assert!(found.included && !found.others);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn starts_a_config_when_there_is_none_and_leaves_utf16_alone() {
        let dir = folder("none");
        write(&dir, &BTreeMap::new()).unwrap();
        let found = look(&dir).unwrap();
        assert!(found.included && !found.others);

        let utf16 = [0xff, 0xfe, b'#', 0];
        std::fs::write(dir.join(MAIN), utf16).unwrap();
        assert!(write(&dir, &BTreeMap::new()).is_err());
        assert_eq!(std::fs::read(dir.join(MAIN)).unwrap(), utf16);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
