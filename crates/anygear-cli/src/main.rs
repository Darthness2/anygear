//! `anygear`: the command-line client for the AnyGear service.

mod render;

use std::process::ExitCode;

use anygear_core::audio::{AudioDevice, AudioValue, Direction};
use anygear_core::report::{self, Check, CheckKind, CheckResult, Observed};
use anygear_core::{CapabilityValue, DeviceControls, PhysicalDevice};
use anygear_ipc::{
    connect_or_start, find_daemon, Client, ClientError, DeviceRef, Endpoint, ServiceStatus,
    METHOD_DEVICES_LIST, METHOD_DEVICE_CONTROLS, METHOD_DEVICE_SET, METHOD_SERVICE_STATUS,
};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{json, Value};

#[derive(Parser)]
#[command(
    name = "anygear",
    version,
    about = "Configure any plugged-in accessory."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List connected devices
    List {
        /// Print JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// Show whether the AnyGear service is running
    Status,
    /// Show a device's settings, such as battery, DPI and polling rate
    Controls {
        /// The device ID from `anygear list`, for example 046d:c547
        device: String,
        #[arg(long)]
        json: bool,
    },
    /// List audio outputs and inputs with their volume and format
    Audio,
    /// Change an audio device: volume 0-100, mute on/off, balance -100..100, or default
    AudioSet {
        /// Part of the device's name, for example "IEMs" or "EMEET"
        name: String,
        setting: AudioSetting,
        /// The new value (not needed for default)
        value: Option<String>,
        /// Pick the input (microphone) when an output and an input share a name
        #[arg(long)]
        input: bool,
    },
    /// Try a few settings on a device, put each back, and write a report for the evidence
    /// library (see evidence/README.md in AnyGear's repository)
    Report {
        /// The device ID from `anygear list`, for example 046d:c547
        device: String,
        /// Print only the report's JSON
        #[arg(long)]
        json: bool,
        /// Save the report to this file instead of printing it
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        /// Anything else worth saying, in plain words (no serial numbers or personal details)
        #[arg(long)]
        notes: Option<String>,
    },
    /// Change one of a device's settings
    Set {
        /// The device ID from `anygear list`, for example 046d:c547
        device: String,
        setting: Setting,
        /// DPI, polling rate in Hz, wheel range in degrees or centring 0-100 as a number; onboard memory as on or off
        value: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum AudioSetting {
    Volume,
    Mute,
    Balance,
    Default,
}

#[derive(Clone, Copy, ValueEnum)]
enum Setting {
    Dpi,
    PollingRate,
    OnboardMemory,
    WheelRange,
    WheelCentering,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(Cli::parse()).await {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(1)
        }
    }
}

/// Parses `046d:c547` into vendor and product IDs.
fn parse_device(text: &str) -> Result<DeviceRef, String> {
    let bad = || {
        format!(
            "“{text}” isn't a device ID. Use the ID column from `anygear list`, like 046d:c547."
        )
    };
    let (vid, pid) = text.split_once(':').ok_or_else(bad)?;
    Ok(DeviceRef {
        vendor_id: u16::from_str_radix(vid, 16).map_err(|_| bad())?,
        product_id: u16::from_str_radix(pid, 16).map_err(|_| bad())?,
    })
}

fn parse_value(setting: Setting, text: &str) -> Result<CapabilityValue, String> {
    let number = || {
        text.parse::<u16>()
            .map_err(|_| format!("“{text}” isn't a number."))
    };
    Ok(match setting {
        Setting::Dpi => CapabilityValue::Dpi(number()?),
        Setting::PollingRate => CapabilityValue::PollingRate(number()?),
        Setting::WheelRange => CapabilityValue::WheelRange(number()?),
        Setting::WheelCentering => {
            let n = number()?;
            if n > 100 {
                return Err("Centring strength goes from 0 (off) to 100.".into());
            }
            CapabilityValue::WheelCentering(n as u8)
        }
        Setting::OnboardMemory => CapabilityValue::OnboardMemory(match text {
            "on" | "true" => true,
            "off" | "false" => false,
            _ => return Err("Onboard memory takes on or off.".into()),
        }),
    })
}

fn message(e: ClientError) -> String {
    match e {
        ClientError::Rpc { message, .. } => message,
        other => other.to_string(),
    }
}

async fn run(cli: Cli) -> Result<String, String> {
    let endpoint = Endpoint::default_for_user()
        .map_err(|e| format!("Could not work out where the AnyGear service listens: {e}"))?;
    let mut client: Client = connect_or_start(&endpoint, find_daemon())
        .await
        .map_err(|e| e.to_string())?;

    match cli.command {
        Command::List { json } => {
            let devices: Vec<PhysicalDevice> = client
                .call(METHOD_DEVICES_LIST, Value::Null)
                .await
                .map_err(message)?;
            Ok(if json {
                render::render_json(&devices)
            } else {
                render::render_table(&devices)
            })
        }
        Command::Status => {
            let status: ServiceStatus = client
                .call(METHOD_SERVICE_STATUS, Value::Null)
                .await
                .map_err(message)?;
            Ok(format!("anygeard {} is running", status.version))
        }
        Command::Controls { device, json } => {
            let device = parse_device(&device)?;
            let controls: Option<DeviceControls> = client
                .call(
                    METHOD_DEVICE_CONTROLS,
                    serde_json::to_value(device).unwrap(),
                )
                .await
                .map_err(message)?;
            Ok(match controls {
                None if json => "null".to_string(),
                None => "AnyGear can't change settings on this device yet.".to_string(),
                Some(c) if json => serde_json::to_string_pretty(&c).unwrap(),
                Some(c) => render::render_controls(&c),
            })
        }
        Command::Audio => {
            let devices: Vec<AudioDevice> = client
                .call("audio.list", Value::Null)
                .await
                .map_err(message)?;
            Ok(render::render_audio(&devices))
        }
        Command::AudioSet {
            name,
            setting,
            value,
            input,
        } => {
            let devices: Vec<AudioDevice> = client
                .call("audio.list", Value::Null)
                .await
                .map_err(message)?;
            let needle = name.to_lowercase();
            let wanted = if input {
                Direction::Input
            } else {
                Direction::Output
            };
            let named: Vec<&AudioDevice> = devices
                .iter()
                .filter(|d| d.name.to_lowercase().contains(&needle))
                .collect();
            // With --input only microphones count; otherwise an output wins over a same-named input.
            let matches: Vec<&AudioDevice> = if input || named.iter().any(|d| d.direction == wanted)
            {
                named
                    .into_iter()
                    .filter(|d| d.direction == wanted)
                    .collect()
            } else {
                named
            };
            let device = match matches.as_slice() {
                [one] => *one,
                [] => {
                    return Err(format!(
                        "No audio device matches “{name}”. Run `anygear audio` to see them."
                    ))
                }
                // An output and an input often share a name (a headset); prefer the output.
                many => {
                    let names: Vec<&str> = many.iter().map(|d| d.name.as_str()).collect();
                    return Err(format!(
                        "“{name}” matches more than one device: {}. Use more of the name.",
                        names.join(", ")
                    ));
                }
            };
            let number = |text: &Option<String>| -> Result<i32, String> {
                text.as_deref()
                    .ok_or("Give a value.")?
                    .parse::<i32>()
                    .map_err(|_| "That isn't a number.".to_string())
            };
            let audio_value = match setting {
                AudioSetting::Volume => AudioValue::Volume(number(&value)?.clamp(0, 100) as u8),
                AudioSetting::Balance => {
                    AudioValue::Balance(number(&value)?.clamp(-100, 100) as i8)
                }
                AudioSetting::Mute => {
                    AudioValue::Muted(matches!(value.as_deref(), Some("on" | "true" | "1")))
                }
                AudioSetting::Default => AudioValue::MakeDefault,
            };
            let after: Vec<AudioDevice> = client
                .call(
                    "audio.set",
                    json!({ "id": device.id, "value": audio_value }),
                )
                .await
                .map_err(message)?;
            Ok(format!(
                "Applied to {}.\n\n{}",
                device.name,
                render::render_audio(&after)
            ))
        }
        Command::Report {
            device,
            json,
            out,
            notes,
        } => {
            let device = parse_device(&device)?;
            let report = guided_report(&mut client, device, notes, json).await?;
            let text = serde_json::to_string_pretty(&report).unwrap();
            match out {
                Some(path) => {
                    std::fs::write(&path, format!("{text}\n"))
                        .map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
                    Ok(format!(
                        "Saved the report to {}. To add it to the evidence library, see evidence/README.md in AnyGear's repository.",
                        path.display()
                    ))
                }
                None => Ok(text),
            }
        }
        Command::Set {
            device,
            setting,
            value,
        } => {
            let device = parse_device(&device)?;
            let value = parse_value(setting, &value)?;
            let params = json!({
                "vendor_id": device.vendor_id,
                "product_id": device.product_id,
                "value": value,
            });
            let controls: DeviceControls = client
                .call(METHOD_DEVICE_SET, params)
                .await
                .map_err(message)?;
            Ok(format!(
                "Applied.\n\n{}",
                render::render_controls(&controls)
            ))
        }
    }
}

/// Reads one answer to a yes/no question: y, n or s (not sure).
fn ask(question: &str) -> Observed {
    use std::io::{BufRead, Write};
    loop {
        eprint!("{question} [y]es / [n]o / [s]kip: ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
            return Observed::NotChecked;
        }
        if let Some(answer) = answer(&line) {
            return answer;
        }
    }
}

fn answer(line: &str) -> Option<Observed> {
    match line.trim().to_lowercase().as_str() {
        "y" | "yes" => Some(Observed::Yes),
        "n" | "no" => Some(Observed::No),
        "s" | "skip" | "not sure" | "" => Some(Observed::NotChecked),
        _ => None,
    }
}

/// Runs a device's guided checks one at a time: each change is made, read back, asked about
/// and put back before the next. If something can't be put back, it stops and says how to undo
/// everything.
async fn guided_report(
    client: &mut Client,
    device: DeviceRef,
    notes: Option<String>,
    quiet: bool,
) -> Result<Value, String> {
    let at = json!({ "vendor_id": device.vendor_id, "product_id": device.product_id });
    let plan: Value = client
        .call("device.report_plan", at.clone())
        .await
        .map_err(message)?;
    let checks: Vec<Check> = serde_json::from_value(plan["checks"].clone())
        .map_err(|e| format!("The service sent a plan this anygear doesn't understand: {e}"))?;
    if checks.is_empty() {
        return Err("AnyGear has no checks it can run on this device.".into());
    }
    if !quiet {
        eprintln!(
            "Checking {} ({} steps). Every change is put back before the next one.\n",
            plan["name"].as_str().unwrap_or("the device"),
            checks.len()
        );
    }
    let mut results: Vec<CheckResult> = Vec::new();
    for check in &checks {
        match check.kind {
            CheckKind::Read => {
                if !quiet {
                    let ok = if check.plausible == Some(true) {
                        "looks right"
                    } else {
                        "doesn't look right"
                    };
                    eprintln!("  {}: {ok}", check.question);
                }
                results.push(report::record_read(check));
            }
            CheckKind::Write => {
                let (Some(change), Some(restore)) = (&check.change, &check.restore) else {
                    continue;
                };
                let step = |value| {
                    let mut p = at.clone();
                    p["value"] = serde_json::to_value(value).unwrap();
                    p
                };
                let changed: Value = client
                    .call("device.report_check", step(change))
                    .await
                    .map_err(message)?;
                let matched = changed["matched"] == true;
                if !matched {
                    eprintln!("  The device didn't read back what was set.");
                }
                let observed = ask(&format!("\n{}", check.question));
                let restored: Result<bool, String> = client
                    .call::<Value>("device.report_check", step(restore))
                    .await
                    .map(|v| v["matched"] == true)
                    .map_err(message);
                results.push(report::record(check, matched, observed, restored)?);
            }
        }
    }
    let mut params = at;
    params["checks"] = serde_json::to_value(&results).unwrap();
    if let Some(notes) = notes {
        params["notes"] = notes.into();
    }
    client.call("device.report", params).await.map_err(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_parse() {
        assert_eq!(answer("Y\n"), Some(Observed::Yes));
        assert_eq!(answer("no"), Some(Observed::No));
        assert_eq!(answer(""), Some(Observed::NotChecked));
        assert_eq!(answer("maybe"), None);
    }

    #[test]
    fn device_ids_parse() {
        assert_eq!(
            parse_device("046d:c547").unwrap(),
            DeviceRef {
                vendor_id: 0x046d,
                product_id: 0xc547
            }
        );
        assert!(parse_device("046dc547").is_err());
        assert!(parse_device("zz:c547").is_err());
    }

    #[test]
    fn values_parse() {
        assert_eq!(
            parse_value(Setting::Dpi, "1600").unwrap(),
            CapabilityValue::Dpi(1600)
        );
        assert_eq!(
            parse_value(Setting::OnboardMemory, "off").unwrap(),
            CapabilityValue::OnboardMemory(false)
        );
        assert!(parse_value(Setting::PollingRate, "fast").is_err());
        assert!(parse_value(Setting::OnboardMemory, "maybe").is_err());
    }
}
