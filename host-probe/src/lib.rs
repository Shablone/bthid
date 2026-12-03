use btleplug::api::{
    Central as _, Manager as _, Peripheral as _, PeripheralProperties, ScanFilter, WriteType,
};
use btleplug::platform::{Manager, Peripheral};
use futures::StreamExt;
use std::error::Error;
use std::time::Duration;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

pub const DEFAULT_DEVICE_NAME: &str = "bthid-s3";
pub const RX_CHARACTERISTIC_UUID: Uuid = Uuid::from_u128(0x6E400002_B5A3_F393_E0A9_E50E24DCCA9E);
pub const TX_CHARACTERISTIC_UUID: Uuid = Uuid::from_u128(0x6E400003_B5A3_F393_E0A9_E50E24DCCA9E);
pub const SERVICE_UUID: Uuid = Uuid::from_u128(0x6E400001_B5A3_F393_E0A9_E50E24DCCA9E);

fn validate_response(value: &[u8], expected: &[&str]) -> Result<String, Box<dyn Error>> {
    let response = std::str::from_utf8(value)?;
    if expected.contains(&response) {
        Ok(response.to_owned())
    } else {
        Err(format!("Unexpected device response: {response}").into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetLayout {
    Us,
    De,
}

impl TargetLayout {
    pub fn command(self) -> &'static [u8] {
        match self {
            Self::Us => b"SETUS",
            Self::De => b"SETDE",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Us => "US",
            Self::De => "DE",
        }
    }
}

pub struct BthidConnection {
    peripheral: Peripheral,
    rx: btleplug::api::Characteristic,
    tx: btleplug::api::Characteristic,
}

impl BthidConnection {
    pub async fn connect(
        device_name: &str,
        scan_timeout: Duration,
    ) -> Result<Self, Box<dyn Error>> {
        let manager = Manager::new().await?;
        let adapters = manager.adapters().await?;
        let central = adapters.into_iter().next().ok_or("No BLE adapter found")?;

        central.start_scan(ScanFilter::default()).await?;
        sleep(scan_timeout).await;
        central.stop_scan().await?;

        let mut matched = None;
        for candidate in central.peripherals().await? {
            if let Some(properties) = candidate.properties().await?
                && Self::advertised_name(&properties) == Some(device_name)
            {
                matched = Some(candidate);
                break;
            }
        }
        let peripheral = matched.ok_or("bthid-s3 BLE device not found")?;

        peripheral.connect().await?;
        peripheral.discover_services().await?;

        let rx = peripheral
            .characteristics()
            .into_iter()
            .find(|characteristic| {
                characteristic.uuid == RX_CHARACTERISTIC_UUID
                    && characteristic.service_uuid == SERVICE_UUID
            })
            .ok_or("RX characteristic not found")?;
        let tx = peripheral
            .characteristics()
            .into_iter()
            .find(|characteristic| {
                characteristic.uuid == TX_CHARACTERISTIC_UUID
                    && characteristic.service_uuid == SERVICE_UUID
            })
            .ok_or("TX characteristic not found")?;

        Ok(Self { peripheral, rx, tx })
    }

    fn advertised_name(properties: &PeripheralProperties) -> Option<&str> {
        properties.local_name.as_deref()
    }

    pub async fn set_layout(&self, layout: TargetLayout) -> Result<String, Box<dyn Error>> {
        self.peripheral.subscribe(&self.tx).await?;
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, layout.command(), WriteType::WithResponse)
            .await?;
        let response = timeout(Duration::from_secs(3), notifications.next())
            .await?
            .ok_or("No layout response")?;
        validate_response(
            &response.value,
            &[match layout {
                TargetLayout::Us => "LAYOUT_US",
                TargetLayout::De => "LAYOUT_DE",
            }],
        )
    }

    pub async fn send_text(&self, text: &str) -> Result<String, Box<dyn Error>> {
        let mut command = format!("TEXT:{text}").into_bytes();
        if command.len() > 512 {
            return Err("Text is longer than 512 bytes".into());
        }
        self.peripheral.subscribe(&self.tx).await?;
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, &mut command, WriteType::WithResponse)
            .await?;
        let response = timeout(Duration::from_secs(5), notifications.next())
            .await?
            .ok_or("No text response")?;
        validate_response(&response.value, &["ACK_US", "ACK_DE"])
    }

    pub async fn send_key(&self, name: &str) -> Result<String, Box<dyn Error>> {
        let command = format!("KEY:{name}");
        self.peripheral.subscribe(&self.tx).await?;
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, command.as_bytes(), WriteType::WithResponse)
            .await?;
        let response = timeout(Duration::from_secs(3), notifications.next())
            .await?
            .ok_or("No key response")?;
        validate_response(&response.value, &["ACK_KEY"])
    }

    pub async fn send_combo(
        &self,
        modifiers: &[&str],
        key: &str,
    ) -> Result<String, Box<dyn Error>> {
        let mut command = String::from("COMBO:");
        for modifier in modifiers {
            command.push_str(modifier);
            command.push('+');
        }
        command.push_str(key);
        self.peripheral.subscribe(&self.tx).await?;
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, command.as_bytes(), WriteType::WithResponse)
            .await?;
        let response = timeout(Duration::from_secs(3), notifications.next())
            .await?
            .ok_or("No combo response")?;
        validate_response(&response.value, &["ACK_COMBO"])
    }

    pub async fn disconnect(&self) -> Result<(), Box<dyn Error>> {
        self.peripheral.disconnect().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::validate_response;

    #[test]
    fn response_must_match_expected_acknowledgement() {
        assert_eq!(
            validate_response(b"ACK_KEY", &["ACK_KEY"]).unwrap(),
            "ACK_KEY"
        );
        assert!(validate_response(b"ERR_KEY", &["ACK_KEY"]).is_err());
        assert!(validate_response(b"ACK_COMBO", &["ACK_KEY"]).is_err());
        assert!(validate_response(&[0xff], &["ACK_KEY"]).is_err());
    }
}
