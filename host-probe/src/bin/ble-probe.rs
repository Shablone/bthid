use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::Manager;
use futures::StreamExt;
use std::env;
use std::error::Error;
use std::time::Duration;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

const SERVICE_UUID: Uuid = Uuid::from_u128(0x6E400001_B5A3_F393_E0A9_E50E24DCCA9E);
const RX_UUID: Uuid = Uuid::from_u128(0x6E400002_B5A3_F393_E0A9_E50E24DCCA9E);
const TX_UUID: Uuid = Uuid::from_u128(0x6E400003_B5A3_F393_E0A9_E50E24DCCA9E);

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let layout = args
        .next()
        .unwrap_or_else(|| "US".to_owned())
        .to_uppercase();
    let text = args.collect::<Vec<_>>().join(" ");

    if !matches!(layout.as_str(), "US" | "DE") {
        return Err("Usage: ble-probe [US|DE] [text]".into());
    }

    let manager = Manager::new().await?;
    let adapters = manager.adapters().await?;
    let central = adapters.into_iter().next().ok_or("No BLE adapter found")?;

    central.start_scan(ScanFilter::default()).await?;
    sleep(Duration::from_secs(4)).await;
    central.stop_scan().await?;

    let mut peripheral = None;
    for candidate in central.peripherals().await? {
        if let Some(properties) = candidate.properties().await?
            && properties.local_name.is_some_and(|name| name == "bthid-s3")
        {
            peripheral = Some(candidate);
            break;
        }
    }
    let peripheral = peripheral.ok_or("bthid-s3 BLE device not found")?;

    peripheral.connect().await?;
    peripheral.discover_services().await?;

    let rx = peripheral
        .characteristics()
        .into_iter()
        .find(|characteristic| {
            characteristic.uuid == RX_UUID && characteristic.service_uuid == SERVICE_UUID
        })
        .ok_or("RX characteristic not found")?;
    let tx = peripheral
        .characteristics()
        .into_iter()
        .find(|characteristic| {
            characteristic.uuid == TX_UUID && characteristic.service_uuid == SERVICE_UUID
        })
        .ok_or("TX characteristic not found")?;

    peripheral.subscribe(&tx).await?;
    let mut notifications = peripheral.notifications().await?;

    peripheral
        .write(
            &rx,
            if layout == "DE" { b"SETDE" } else { b"SETUS" },
            WriteType::WithResponse,
        )
        .await?;
    let layout_reply = timeout(Duration::from_secs(3), notifications.next())
        .await?
        .ok_or("No layout response")?;
    println!(
        "Layout response: {}",
        String::from_utf8_lossy(&layout_reply.value)
    );

    if text.is_empty() {
        return Ok(());
    }

    let mut command = format!("TEXT:{text}").into_bytes();
    if command.len() > 512 {
        return Err("Text is longer than 512 bytes".into());
    }
    peripheral
        .write(&rx, &mut command, WriteType::WithResponse)
        .await?;

    let text_reply = timeout(Duration::from_secs(5), notifications.next())
        .await?
        .ok_or("No text response")?;
    println!(
        "Text response: {}",
        String::from_utf8_lossy(&text_reply.value)
    );

    Ok(())
}
