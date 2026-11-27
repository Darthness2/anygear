//! `anygear`: the command-line client for the AnyGear service.

mod render;

use std::process::ExitCode;

use anygear_core::PhysicalDevice;
use anygear_ipc::{
    connect_or_start, find_daemon, Endpoint, ServiceStatus, METHOD_DEVICES_LIST,
    METHOD_SERVICE_STATUS,
};
use clap::{Parser, Subcommand};
use serde_json::Value;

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

async fn run(cli: Cli) -> Result<String, String> {
    let endpoint = Endpoint::default_for_user()
        .map_err(|e| format!("Could not work out where the AnyGear service listens: {e}"))?;
    let mut client = connect_or_start(&endpoint, find_daemon())
        .await
        .map_err(|e| e.to_string())?;

    match cli.command {
        Command::List { json } => {
            let devices: Vec<PhysicalDevice> = client
                .call(METHOD_DEVICES_LIST, Value::Null)
                .await
                .map_err(|e| e.to_string())?;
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
                .map_err(|e| e.to_string())?;
            Ok(format!("anygeard {} is running", status.version))
        }
    }
}
