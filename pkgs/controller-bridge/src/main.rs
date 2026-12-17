#[allow(dead_code)]
mod hidraw;
mod protocol;
#[allow(dead_code)]
mod uhid;

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "controller-bridge",
    about = "Low-latency Steam Controller hidraw -> uhid bridge over TCP"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run on the headless host PC to expose virtual controller(s) via /dev/uhid
    Host {
        /// IP:PORT to listen on (e.g. 0.0.0.0:45123)
        #[arg(long)]
        bind: SocketAddr,
    },
    /// Run on the client laptop to forward a local /dev/hidraw* controller
    Client {
        /// Host IP:PORT to connect to
        #[arg(long)]
        connect: SocketAddr,

        /// Explicit /dev/hidrawX device path (auto-discovers Valve VID 0x28de if omitted)
        #[arg(long)]
        device: Option<PathBuf>,

        /// Initial reconnect delay in milliseconds (0 disables reconnect)
        #[arg(long, default_value_t = 1000)]
        reconnect_ms: u64,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Host { bind } => {
            anyhow::bail!("host mode not yet implemented (bind={bind})");
        }
        Command::Client {
            connect,
            device,
            reconnect_ms,
        } => {
            anyhow::bail!(
                "client mode not yet implemented (connect={connect}, device={device:?}, reconnect_ms={reconnect_ms})"
            );
        }
    }
}
