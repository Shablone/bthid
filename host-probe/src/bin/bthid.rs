use arboard::Clipboard;
use clap::{Parser, ValueEnum};
use std::error::Error;
use std::time::Duration;

use bthid_host_probe::{BthidConnection, DEFAULT_DEVICE_NAME, TargetLayout};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum LayoutArg {
    Us,
    De,
}

impl From<LayoutArg> for TargetLayout {
    fn from(layout: LayoutArg) -> Self {
        match layout {
            LayoutArg::Us => TargetLayout::Us,
            LayoutArg::De => TargetLayout::De,
        }
    }
}

#[derive(Parser, Debug)]
#[command(name = "bthid")]
#[command(about = "Control an ESP32-S3 bthid USB HID dongle")]
struct Args {
    #[arg(long, value_enum, default_value = "us")]
    layout: LayoutArg,

    #[arg(long)]
    clipboard: bool,

    /// Ask the unpaired dongle to type its pairing PIN over USB HID; focus the target field first
    #[arg(long, conflicts_with_all = ["clipboard", "text"])]
    pair: bool,

    /// Print the dongle's in-RAM BLE event log; works without a bond
    #[arg(long, conflicts_with_all = ["clipboard", "text", "pair"])]
    log: bool,

    #[arg(trailing_var_arg = true)]
    text: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();
    let layout = TargetLayout::from(args.layout);

    if args.log {
        let connection =
            BthidConnection::connect(DEFAULT_DEVICE_NAME, Duration::from_secs(4)).await?;
        print!("{}", connection.read_log().await?);
        connection.disconnect().await?;
        return Ok(());
    }

    if args.pair {
        let connection =
            BthidConnection::connect(DEFAULT_DEVICE_NAME, Duration::from_secs(4)).await?;
        let response = connection.request_pairing_pin().await?;
        println!(
            "Pair: {response}. The PIN was typed over USB HID; enter it in the pairing prompt within 120 s."
        );
        connection.disconnect().await?;
        return Ok(());
    }

    let text = if args.clipboard {
        let mut clipboard = Clipboard::new()?;
        clipboard.get_text()?
    } else if !args.text.is_empty() {
        args.text.join(" ")
    } else {
        return Err("Provide text arguments or use --clipboard".into());
    };

    let connection = BthidConnection::connect(DEFAULT_DEVICE_NAME, Duration::from_secs(4)).await?;
    let layout_response = connection.set_layout(layout).await?;
    println!("Layout: {layout_response}");
    let text_response = connection.send_text(&text).await?;
    println!("Text: {text_response}");
    connection.disconnect().await?;
    Ok(())
}
