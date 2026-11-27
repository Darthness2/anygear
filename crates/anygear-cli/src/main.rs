//! `anygear`: the command-line client for the AnyGear service.

mod render;

use std::process::ExitCode;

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

#[cfg(test)]
mod tests {
    use super::*;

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
