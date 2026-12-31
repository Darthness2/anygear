//! How `anygear list` prints devices.

use anygear_core::PhysicalDevice;

const HEADER: [&str; 4] = ["ID", "NAME", "MANUFACTURER", "INTERFACES"];

/// A plain-text table, or a one-line message when there is nothing to show.
pub fn render_table(devices: &[PhysicalDevice]) -> String {
    if devices.is_empty() {
        return "No devices found.".to_string();
    }

    let rows: Vec<[String; 4]> = devices
        .iter()
        .map(|device| {
            [
                format!("{:04x}:{:04x}", device.vendor_id, device.product_id),
                device.display_name(),
                device
                    .manufacturer
                    .clone()
                    .unwrap_or_else(|| "-".to_string()),
                device.interfaces.len().to_string(),
            ]
        })
        .collect();

    let mut widths = HEADER.map(|title| title.chars().count());
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }

    let line = |cells: [&str; 4]| {
        let padded: Vec<String> = cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        padded.join("  ").trim_end().to_string()
    };

    let mut lines = vec![line(HEADER)];
    lines.extend(
        rows.iter()
            .map(|row| line([&row[0], &row[1], &row[2], &row[3]])),
    );
    lines.join("\n")
}

/// The same devices as pretty-printed JSON, for scripts.
pub fn render_json(devices: &[PhysicalDevice]) -> String {
    serde_json::to_string_pretty(devices).expect("devices are always serialisable")
}

/// Micrometres as millimetres, trimmed: 500 -> "0.5", 1 -> "0.001".
fn mm(um: u16) -> String {
    let text = format!("{:.3}", f64::from(um) / 1000.0);
    let text = text.trim_end_matches('0');
    text.strip_suffix('.').unwrap_or(text).to_string()
}

/// The value that appears most often in a sorted list.
fn most_common(sorted: &[u16]) -> u16 {
    let mut best = (0, 0);
    let mut i = 0;
    while i < sorted.len() {
        let run = sorted[i..].iter().take_while(|v| **v == sorted[i]).count();
        if run > best.1 {
            best = (sorted[i], run);
        }
        i += run;
    }
    best.0
}

/// For a setting the device can't report.
const UNSET: &str = "not set by AnyGear yet";

/// A device's settings as plain text.
pub fn render_controls(controls: &anygear_core::DeviceControls) -> String {
    use anygear_core::capability::RimMode;
    use anygear_core::{CapabilityState, ControlsState};
    let mut lines = vec![controls.name.clone()];
    if controls.experimental {
        lines.push("Support for this device is experimental.".to_string());
    }
    if let Some(notice) = &controls.notice {
        lines.push(notice.clone());
    }
    lines.push(String::new());
    match &controls.state {
        ControlsState::NotResponding => {
            lines.push("Not responding. It may be asleep or switched off: move it or switch it on, then try again.".to_string());
        }
        ControlsState::Ready { capabilities } => {
            for cap in capabilities {
                lines.push(match cap {
                    CapabilityState::Battery { percent, charging } => format!(
                        "Battery          {}{}",
                        percent.map_or("unknown".to_string(), |p| format!("{p}%")),
                        if *charging { ", charging" } else { "" }
                    ),
                    CapabilityState::Dpi {
                        value,
                        choices,
                        changeable,
                    } => format!(
                        "DPI              {value}  ({} to {}{})",
                        choices.first().copied().unwrap_or(0),
                        choices.last().copied().unwrap_or(0),
                        if *changeable {
                            ""
                        } else {
                            ", set by onboard memory"
                        }
                    ),
                    CapabilityState::PollingRate {
                        hz,
                        choices,
                        changeable,
                    } => format!(
                        "Polling rate     {}  ({}{})",
                        hz.map_or(UNSET.to_string(), |hz| format!("{hz} Hz")),
                        choices
                            .iter()
                            .map(|c| c.to_string())
                            .collect::<Vec<_>>()
                            .join(", "),
                        if *changeable {
                            ""
                        } else {
                            ", set by onboard memory"
                        }
                    ),
                    CapabilityState::OnboardMemory { enabled } => {
                        format!("Onboard memory   {}", if *enabled { "on" } else { "off" })
                    }
                    CapabilityState::WheelRange { degrees, min, max } => format!(
                        "Rotation range   {}  ({min}° to {max}°)",
                        degrees.map_or(UNSET.to_string(), |d| format!("{d}°"))
                    ),
                    CapabilityState::FfbStrength { percent } => {
                        format!("Force feedback   {percent}%")
                    }
                    CapabilityState::WheelTuning { settings } => settings
                        .iter()
                        .map(|s| format!("{:<17}{}", s.id.replace('_', " "), s.value))
                        .collect::<Vec<_>>()
                        .join("\n  "),
                    CapabilityState::FfbCurve { points } => format!(
                        "Force curve      {}",
                        points
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    CapabilityState::PedalRanges { pedals } => format!(
                        "Pedal ranges     {}",
                        pedals
                            .iter()
                            .map(|p| format!(
                                "{} {}-{}%{}",
                                p.pedal,
                                p.start,
                                p.end,
                                if p.reversed { ", reversed" } else { "" }
                            ))
                            .collect::<Vec<_>>()
                            .join("; ")
                    ),
                    CapabilityState::RimLights {
                        lights,
                        brightness_max,
                    } => format!(
                        "Rev lights       {}, {}, brightness {} of {brightness_max}",
                        lights.colors.len(),
                        match lights.mode {
                            RimMode::Off => "off",
                            RimMode::Revs => "lit by the engine's revs",
                            RimMode::On => "always on",
                        },
                        lights.brightness
                    ),
                    CapabilityState::Sidetone { percent, .. } => format!(
                        "Sidetone         {}",
                        percent.map_or(UNSET.to_string(), |p| format!("{p}%"))
                    ),
                    CapabilityState::Equalizer { bands, .. } => format!(
                        "Equaliser        {}",
                        bands
                            .iter()
                            .map(|b| match b.db {
                                Some(db) => format!("{} Hz {db:+} dB", b.hz),
                                None => format!("{} Hz {UNSET}", b.hz),
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    CapabilityState::AutoOff { minutes, .. } => match minutes {
                        None => format!("Turns off        {UNSET}"),
                        Some(0) => "Turns off        never".to_string(),
                        Some(m) => format!("Turns off        after {m} minutes idle"),
                    },
                    CapabilityState::WheelCentering { percent } => format!(
                        "Centring spring  {}",
                        match percent {
                            None => UNSET.to_string(),
                            Some(0) => "off".to_string(),
                            Some(p) => format!("{p}%"),
                        }
                    ),
                    CapabilityState::Actuation { keys, min, max } => {
                        let mut depths: Vec<u16> = keys.iter().map(|k| k.depth).collect();
                        depths.sort_unstable();
                        format!(
                            "Actuation        {} keys, {} to {} mm, most at {} mm  ({} to {} mm)",
                            keys.len(),
                            mm(depths.first().copied().unwrap_or(0)),
                            mm(depths.last().copied().unwrap_or(0)),
                            mm(most_common(&depths)),
                            mm(*min),
                            mm(*max)
                        )
                    }
                    CapabilityState::RapidTrigger { keys, .. } => format!(
                        "Rapid trigger    on for {} of {} keys",
                        keys.iter().filter(|k| k.enabled).count(),
                        keys.len()
                    ),
                    CapabilityState::DeadZone { top, bottom, .. } => format!(
                        "Dead zones       top {} mm, bottom {} mm",
                        mm(*top),
                        mm(*bottom)
                    ),
                    CapabilityState::TapHold { keys, slots } => format!(
                        "Mod-tap, toggle  {} keys (up to {slots} of each)",
                        keys.len()
                    ),
                    CapabilityState::Lighting { zones } => format!(
                        "Lighting         {}",
                        zones
                            .iter()
                            .map(|z| format!(
                                "{} {} at {}%",
                                z.id,
                                z.effects
                                    .iter()
                                    .find(|e| e.id == z.effect)
                                    .map_or("unknown effect", |e| e.name.as_str()),
                                u16::from(z.brightness) * 100 / u16::from(z.brightness_max.max(1))
                            ))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    CapabilityState::KeyColors { keys } => format!(
                        "Key colours      {} keys coloured",
                        keys.iter().filter(|k| k.color != [0, 0, 0]).count()
                    ),
                    CapabilityState::LiveInput { pedals } => format!(
                        "Live input       steering{}",
                        pedals
                            .iter()
                            .map(|p| format!(", {}", p.to_lowercase()))
                            .collect::<String>()
                    ),
                    CapabilityState::KeyboardOptions(o) => format!(
                        "Keyboard         Mac layout {}, Win lock {}, sleep {}",
                        if o.mac { "on" } else { "off" },
                        if o.win_lock { "on" } else { "off" },
                        if o.sleep == 0 {
                            "never".to_string()
                        } else {
                            format!("after {} min", o.sleep)
                        }
                    ),
                    CapabilityState::Debounce { enabled } => {
                        format!("Debounce         {}", if *enabled { "on" } else { "off" })
                    }
                    CapabilityState::KeyMap { layers, .. } => format!(
                        "Keymap           {} layers: {}",
                        layers.len(),
                        layers
                            .iter()
                            .map(|l| l.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    CapabilityState::Dks { keys, slots } => {
                        format!("DKS              {} keys (up to {slots})", keys.len())
                    }
                    CapabilityState::RevLights { leds } => {
                        format!("Rev lights       {leds}, lit by games (AnyGear can test them)")
                    }
                    CapabilityState::FfbLut => {
                        "Force feedback   can be measured to make a LUT (in the app)".to_string()
                    }
                    CapabilityState::Screen { width, height } => {
                        format!("Screen           {width} x {height} dots (draw on it in the app)")
                    }
                    CapabilityState::DpiStages { stages, .. } if stages.is_empty() => {
                        format!("DPI steps        {UNSET}")
                    }
                    CapabilityState::DpiStages {
                        stages,
                        fixed: true,
                        ..
                    } => format!(
                        "DPI steps        {}",
                        stages
                            .iter()
                            .map(|s| s.to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    CapabilityState::DpiStages {
                        stages,
                        default,
                        shift,
                        ..
                    } => format!(
                        "DPI steps        {}  (starts at {}, shift {})",
                        stages
                            .iter()
                            .map(|s| s.to_string())
                            .collect::<Vec<_>>()
                            .join(", "),
                        stages.get(usize::from(*default)).copied().unwrap_or(0),
                        stages.get(usize::from(*shift)).copied().unwrap_or(0)
                    ),
                    CapabilityState::ClickFeel { buttons, .. } => format!(
                        "Clicks           {}",
                        buttons
                            .iter()
                            .map(|b| format!(
                                "{}: actuation {}, rapid trigger {}, strength {}",
                                b.name, b.actuation, b.rapid_trigger, b.haptics
                            ))
                            .collect::<Vec<_>>()
                            .join("; ")
                    ),
                    CapabilityState::MouseButtons { buttons } => format!(
                        "Buttons          {}",
                        buttons
                            .iter()
                            .map(|b| format!("{}: {}", b.name, button_action(&b.action)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    CapabilityState::KeyPairs { pairs, slots } => format!(
                        "Key pairs        {} of {slots} in use{}",
                        pairs.len(),
                        pairs
                            .iter()
                            .map(|p| format!(
                                "\n                 row {} key {} with row {} key {}: {:?}",
                                p.first.row, p.first.col, p.second.row, p.second.col, p.mode
                            ))
                            .collect::<String>()
                    ),
                });
            }
        }
    }
    lines.join("\n")
}

/// What a mouse button does, in a few words.
fn button_action(action: &anygear_core::ButtonAction) -> String {
    use anygear_core::{ButtonAction, DpiAction};
    match action {
        ButtonAction::Mouse { button } => match button {
            1 => "left click".into(),
            2 => "right click".into(),
            3 => "middle click".into(),
            4 => "back".into(),
            5 => "forward".into(),
            n => format!("mouse button {n}"),
        },
        ButtonAction::Key { modifiers, key } => {
            format!("key {key:#04x} (modifiers {modifiers:#04x})")
        }
        ButtonAction::Media { usage } => format!("media key {usage:#06x}"),
        ButtonAction::Dpi { action } => match action {
            DpiAction::Up => "DPI up",
            DpiAction::Down => "DPI down",
            DpiAction::Cycle => "DPI cycle",
            DpiAction::Default => "DPI back to start",
            DpiAction::Shift => "DPI shift",
        }
        .into(),
        ButtonAction::Off => "nothing".into(),
        ButtonAction::Other => "something else".into(),
    }
}

/// Audio devices as plain text, outputs then inputs.
pub fn render_audio(devices: &[anygear_core::audio::AudioDevice]) -> String {
    use anygear_core::audio::Direction;
    let mut lines = Vec::new();
    for (direction, title) in [(Direction::Output, "Outputs"), (Direction::Input, "Inputs")] {
        lines.push(title.to_string());
        for d in devices.iter().filter(|d| d.direction == direction) {
            let format = d
                .format
                .map(|f| format!("  {}-bit {} kHz", f.bits, f.sample_rate as f32 / 1000.0))
                .unwrap_or_default();
            lines.push(format!(
                "  {} {}  {}%{}{}",
                if d.is_default { "*" } else { " " },
                d.name,
                d.volume,
                if d.muted { " muted" } else { "" },
                format
            ));
        }
        lines.push(String::new());
    }
    lines.push("* default device".to_string());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use anygear_core::DeviceInterface;

    fn device(pid: u16, product: Option<&str>, manufacturer: Option<&str>) -> PhysicalDevice {
        PhysicalDevice {
            vendor_id: 0x046D,
            product_id: pid,
            manufacturer: manufacturer.map(str::to_string),
            product: product.map(str::to_string),
            interfaces: vec![DeviceInterface {
                usage_page: 0xff00,
                usage: 1,
                interface_number: 0,
                path: "p".to_string(),
            }],
        }
    }

    #[test]
    fn table_has_header_and_one_row_per_device() {
        let table = render_table(&[
            device(0xC547, Some("USB Receiver"), Some("Logitech")),
            device(0xC24F, Some("G29"), Some("Logitech")),
        ]);
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("ID"));
        assert!(lines[0].contains("NAME"));
        assert!(lines[0].contains("MANUFACTURER"));
        assert!(lines[0].ends_with("INTERFACES"));
    }

    #[test]
    fn table_formats_id_as_lowercase_hex() {
        let table = render_table(&[device(0xC547, Some("USB Receiver"), Some("Logitech"))]);
        assert!(table.contains("046d:c547"));
    }

    #[test]
    fn table_shows_unknown_and_dash() {
        let table = render_table(&[device(0x0001, None, None)]);
        let row = table.lines().nth(1).unwrap();
        assert!(row.contains("Unknown device"));
        assert!(row.contains("  -  "));
    }

    #[test]
    fn table_columns_line_up() {
        let table = render_table(&[
            device(0xC547, Some("USB Receiver"), Some("Logitech")),
            device(
                0xC24F,
                Some("G29 Driving Force Racing Wheel"),
                Some("Logitech"),
            ),
        ]);
        let columns: Vec<usize> = table
            .lines()
            .skip(1)
            .map(|l| l.find("Logitech").unwrap())
            .collect();
        assert_eq!(columns[0], columns[1]);
        assert_eq!(
            table.lines().next().unwrap().find("MANUFACTURER"),
            Some(columns[0])
        );
    }

    #[test]
    fn table_for_no_devices() {
        assert_eq!(render_table(&[]), "No devices found.");
    }

    #[test]
    fn json_round_trips() {
        let devices = vec![device(0xC547, Some("USB Receiver"), None)];
        let parsed: Vec<PhysicalDevice> = serde_json::from_str(&render_json(&devices)).unwrap();
        assert_eq!(parsed, devices);
    }
}
