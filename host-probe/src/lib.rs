use btleplug::api::{
    Central as _, CentralEvent, Manager as _, Peripheral as _, PeripheralProperties, ScanFilter,
    WriteType,
};
use btleplug::platform::{Manager, Peripheral};
use futures::{FutureExt, Stream, StreamExt};
use std::error::Error;
use std::future::Future;
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

pub const DEFAULT_DEVICE_NAME: &str = "bthid-s3";
pub const RX_CHARACTERISTIC_UUID: Uuid = Uuid::from_u128(0x6E400002_B5A3_F393_E0A9_E50E24DCCA9E);
pub const TX_CHARACTERISTIC_UUID: Uuid = Uuid::from_u128(0x6E400003_B5A3_F393_E0A9_E50E24DCCA9E);
pub const PAIR_CHARACTERISTIC_UUID: Uuid = Uuid::from_u128(0x6E400004_B5A3_F393_E0A9_E50E24DCCA9E);
pub const LOG_CHARACTERISTIC_UUID: Uuid = Uuid::from_u128(0x6E400005_B5A3_F393_E0A9_E50E24DCCA9E);
pub const SERVICE_UUID: Uuid = Uuid::from_u128(0x6E400001_B5A3_F393_E0A9_E50E24DCCA9E);

fn parse_log_chunk(value: &[u8]) -> Result<(usize, &[u8]), Box<dyn Error>> {
    let newline = value
        .iter()
        .position(|byte| *byte == b'\n')
        .ok_or("Log chunk has no offset header")?;
    let start = std::str::from_utf8(&value[..newline])?.parse::<usize>()?;
    Ok((start, &value[newline + 1..]))
}

fn validate_response(value: &[u8], expected: &[&str]) -> Result<String, Box<dyn Error>> {
    let response = std::str::from_utf8(value)?;
    if expected.contains(&response) {
        Ok(response.to_owned())
    } else {
        Err(format!("Unexpected device response: {response}").into())
    }
}

fn validate_pairing_response(value: &[u8]) -> Result<String, Box<dyn Error>> {
    let response = std::str::from_utf8(value)?;
    match response {
        "PIN_SENT" => Ok(response.to_owned()),
        "ERR_PAIRING_CLOSED" => {
            Err("Pairing is unavailable because the dongle already has a bond".into())
        }
        "ERR_PIN_CONFIG" => Err("The dongle could not configure the pairing PIN".into()),
        "ERR_PIN_OUTPUT" => Err("The dongle could not type the PIN over USB HID".into()),
        _ => Err(format!("Unexpected pairing response: {response}").into()),
    }
}

fn discard_ready_events<S: Stream + Unpin>(events: &mut S) {
    while matches!(events.next().now_or_never(), Some(Some(_))) {}
}

async fn wait_for_match<S, F, Fut, T>(
    events: &mut S,
    scan_timeout: Duration,
    mut resolve: F,
) -> Result<T, Box<dyn Error>>
where
    S: Stream + Unpin,
    F: FnMut(S::Item) -> Fut,
    Fut: Future<Output = Result<Option<T>, Box<dyn Error>>>,
{
    timeout(scan_timeout, async {
        while let Some(event) = events.next().await {
            if let Some(found) = resolve(event).await? {
                return Ok(found);
            }
        }
        Err("BLE discovery event stream ended".into())
    })
    .await
    .map_err(|_| "BLE device not found before scan timeout")?
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetLayout {
    Us,
    De,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Move { x: i8, y: i8, wheel: i8 },
    LeftClick,
    RightClick,
}

impl MouseAction {
    fn command(self) -> Result<String, Box<dyn Error>> {
        match self {
            Self::Move { x, y, wheel } if x != i8::MIN && y != i8::MIN && wheel != i8::MIN => {
                Ok(format!("M:{x},{y},{wheel}"))
            }
            Self::Move { .. } => Err("Mouse values must be between -127 and 127".into()),
            Self::LeftClick => Ok("CLICK:L".to_owned()),
            Self::RightClick => Ok("CLICK:R".to_owned()),
        }
    }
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
    pair: btleplug::api::Characteristic,
}

impl BthidConnection {
    pub async fn connect(
        device_name: &str,
        scan_timeout: Duration,
    ) -> Result<Self, Box<dyn Error>> {
        let manager = Manager::new().await?;
        let adapters = manager.adapters().await?;
        let central = adapters.into_iter().next().ok_or("No BLE adapter found")?;

        for candidate in central.peripherals().await? {
            if let Some(properties) = candidate.properties().await?
                && Self::advertised_name(&properties) == Some(device_name)
                && candidate.is_connected().await?
            {
                return Self::from_peripheral(candidate).await;
            }
        }

        let mut events = central.events().await?;
        // BlueZ also reports cached devices as discovered when the stream opens.
        discard_ready_events(&mut events);

        central.start_scan(ScanFilter::default()).await?;
        let search = wait_for_match(&mut events, scan_timeout, |event| {
            let central = central.clone();
            async move {
                let id = match event {
                    CentralEvent::DeviceDiscovered(id)
                    | CentralEvent::DeviceUpdated(id)
                    | CentralEvent::ManufacturerDataAdvertisement { id, .. }
                    | CentralEvent::ServiceDataAdvertisement { id, .. }
                    | CentralEvent::ServicesAdvertisement { id, .. } => id,
                    _ => return Ok(None),
                };
                let candidate = match central.peripheral(&id).await {
                    Ok(candidate) => candidate,
                    Err(btleplug::Error::DeviceNotFound) => return Ok(None),
                    Err(error) => return Err(error.into()),
                };
                let properties = candidate.properties().await?;
                Ok(properties
                    .as_ref()
                    .filter(|properties| Self::advertised_name(properties) == Some(device_name))
                    .map(|_| candidate))
            }
        })
        .await;
        // Keep discovery active through connect; BlueZ can abort bonded BLE
        // connections when scanning stops first.
        let connection_result = match search {
            Ok(peripheral) => {
                async {
                    if !peripheral.is_connected().await? {
                        peripheral
                            .connect()
                            .await
                            .map_err(|error| format!("BLE link connection failed: {error}"))?;
                    }
                    Ok::<_, Box<dyn Error>>(peripheral)
                }
                .await
            }
            Err(error) => Err(error),
        };
        let stop_result = central.stop_scan().await;
        let peripheral = match (connection_result, stop_result) {
            (Ok(peripheral), Ok(())) => peripheral,
            (Err(error), Ok(())) => return Err(error),
            (Ok(_), Err(error)) => return Err(error.into()),
            (Err(connection_error), Err(stop_error)) => {
                return Err(
                    format!("{connection_error}; failed to stop BLE scan: {stop_error}").into(),
                );
            }
        };
        drop(events);
        Self::from_peripheral(peripheral).await
    }

    async fn from_peripheral(peripheral: Peripheral) -> Result<Self, Box<dyn Error>> {
        peripheral
            .discover_services()
            .await
            .map_err(|error| format!("GATT service discovery failed: {error}"))?;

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
        let pair = peripheral
            .characteristics()
            .into_iter()
            .find(|characteristic| {
                characteristic.uuid == PAIR_CHARACTERISTIC_UUID
                    && characteristic.service_uuid == SERVICE_UUID
            })
            .ok_or("PAIR characteristic not found; update the firmware")?;
        peripheral
            .subscribe(&tx)
            .await
            .map_err(|error| format!("TX notification subscription failed: {error}"))?;

        Ok(Self {
            peripheral,
            rx,
            pair,
        })
    }

    // The dongle types the PIN over USB HID; it is not returned over BLE.
    pub async fn request_pairing_pin(&self) -> Result<String, Box<dyn Error>> {
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.pair, b"PAIR", WriteType::WithResponse)
            .await?;
        let response = timeout(Duration::from_secs(3), notifications.next())
            .await?
            .ok_or("No pairing response")?;
        validate_pairing_response(&response.value)
    }

    fn advertised_name(properties: &PeripheralProperties) -> Option<&str> {
        properties.local_name.as_deref()
    }

    pub async fn set_layout(&self, layout: TargetLayout) -> Result<String, Box<dyn Error>> {
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, layout.command(), WriteType::WithResponse)
            .await
            .map_err(|error| format!("Encrypted layout write failed: {error}"))?;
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
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, &mut command, WriteType::WithResponse)
            .await
            .map_err(|error| format!("Text write failed: {error}"))?;
        let response = timeout(Duration::from_secs(5), notifications.next())
            .await?
            .ok_or("No text response")?;
        validate_response(&response.value, &["ACK_US", "ACK_DE"])
    }

    pub async fn send_key(&self, name: &str) -> Result<String, Box<dyn Error>> {
        let command = format!("KEY:{name}");
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, command.as_bytes(), WriteType::WithResponse)
            .await
            .map_err(|error| format!("Key write failed: {error}"))?;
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
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, command.as_bytes(), WriteType::WithResponse)
            .await
            .map_err(|error| format!("Key-combination write failed: {error}"))?;
        let response = timeout(Duration::from_secs(3), notifications.next())
            .await?
            .ok_or("No combo response")?;
        validate_response(&response.value, &["ACK_COMBO"])
    }

    // Moves are not acknowledged, so the caller must pace them; the firmware's ACK_MOUSE is ignored.
    pub async fn send_mouse_move_unacked(&self, action: MouseAction) -> Result<(), Box<dyn Error>> {
        if !matches!(action, MouseAction::Move { .. }) {
            return Err("Only mouse moves may be sent without acknowledgement".into());
        }
        let command = action.command()?;
        self.peripheral
            .write(&self.rx, command.as_bytes(), WriteType::WithoutResponse)
            .await?;
        Ok(())
    }

    pub async fn send_mouse(&self, action: MouseAction) -> Result<String, Box<dyn Error>> {
        let command = action.command()?;
        let mut notifications = self.peripheral.notifications().await?;
        self.peripheral
            .write(&self.rx, command.as_bytes(), WriteType::WithResponse)
            .await?;
        let response = timeout(Duration::from_secs(3), notifications.next())
            .await?
            .ok_or("No mouse response")?;
        validate_response(&response.value, &["ACK_MOUSE"])
    }

    pub async fn read_log(&self) -> Result<String, Box<dyn Error>> {
        let log = self
            .peripheral
            .characteristics()
            .into_iter()
            .find(|characteristic| {
                characteristic.uuid == LOG_CHARACTERISTIC_UUID
                    && characteristic.service_uuid == SERVICE_UUID
            })
            .ok_or("LOG characteristic not found; update the firmware")?;

        let mut log_bytes = Vec::new();
        let mut offset = 0;
        loop {
            self.peripheral
                .write(&log, offset.to_string().as_bytes(), WriteType::WithResponse)
                .await?;
            let value = self.peripheral.read(&log).await?;
            let (start, chunk) = parse_log_chunk(&value)?;
            if chunk.is_empty() {
                break;
            }
            log_bytes.extend_from_slice(chunk);
            offset = start + chunk.len();
        }
        Ok(String::from_utf8_lossy(&log_bytes).into_owned())
    }

    pub async fn disconnect(&self) -> Result<(), Box<dyn Error>> {
        self.peripheral.disconnect().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MouseAction, discard_ready_events, parse_log_chunk, validate_pairing_response,
        validate_response, wait_for_match,
    };
    use futures::{StreamExt, channel::mpsc, stream};
    use std::error::Error;
    use std::time::{Duration, Instant};

    #[test]
    fn mouse_commands_encode_values_and_reject_out_of_range() {
        assert_eq!(
            MouseAction::Move {
                x: -127,
                y: 127,
                wheel: 1
            }
            .command()
            .unwrap(),
            "M:-127,127,1"
        );
        assert_eq!(MouseAction::LeftClick.command().unwrap(), "CLICK:L");
        assert_eq!(MouseAction::RightClick.command().unwrap(), "CLICK:R");
        assert!(
            MouseAction::Move {
                x: -128,
                y: 0,
                wheel: 0
            }
            .command()
            .is_err()
        );
    }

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

    #[test]
    fn log_chunk_splits_offset_header_from_text() {
        let (start, chunk) = parse_log_chunk(b"1200\nboot bonds=1\n").unwrap();
        assert_eq!(start, 1200);
        assert_eq!(chunk, b"boot bonds=1\n");
        assert!(parse_log_chunk(b"no header").is_err());
    }

    #[test]
    fn pairing_response_reports_bond_and_hid_output_failures() {
        assert_eq!(validate_pairing_response(b"PIN_SENT").unwrap(), "PIN_SENT");
        assert_eq!(
            validate_pairing_response(b"ERR_PAIRING_CLOSED")
                .unwrap_err()
                .to_string(),
            "Pairing is unavailable because the dongle already has a bond"
        );
        assert_eq!(
            validate_pairing_response(b"ERR_PIN_OUTPUT")
                .unwrap_err()
                .to_string(),
            "The dongle could not type the PIN over USB HID"
        );
        assert_eq!(
            validate_pairing_response(b"ERR_PIN_CONFIG")
                .unwrap_err()
                .to_string(),
            "The dongle could not configure the pairing PIN"
        );
    }

    #[tokio::test]
    async fn discovery_returns_as_soon_as_a_matching_event_arrives() {
        let mut events = stream::iter(["other", "target"]).chain(stream::pending());
        let started = Instant::now();
        let found = wait_for_match(&mut events, Duration::from_secs(2), |name| async move {
            Ok::<_, Box<dyn Error>>((name == "target").then_some(name))
        })
        .await
        .unwrap();
        assert_eq!(found, "target");
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn discovery_discards_cached_events_but_accepts_later_events() {
        let (sender, mut events) = mpsc::unbounded();
        sender.unbounded_send("cached").unwrap();
        discard_ready_events(&mut events);
        sender.unbounded_send("fresh").unwrap();
        let found = wait_for_match(&mut events, Duration::from_secs(1), |name| async move {
            Ok::<_, Box<dyn Error>>(Some(name))
        })
        .await
        .unwrap();
        assert_eq!(found, "fresh");
    }

    #[tokio::test]
    async fn discovery_times_out_when_no_matching_event_arrives() {
        let mut events = stream::iter(["other"]).chain(stream::pending());
        let result = wait_for_match(&mut events, Duration::from_millis(30), |_| async {
            Ok::<Option<()>, Box<dyn Error>>(None)
        })
        .await;
        assert!(result.unwrap_err().to_string().contains("scan timeout"));
    }

    #[tokio::test]
    async fn discovery_reports_stream_closure_and_lookup_errors() {
        let mut closed = stream::empty::<()>();
        let result = wait_for_match(&mut closed, Duration::from_secs(1), |_| async {
            Ok::<Option<()>, Box<dyn Error>>(None)
        })
        .await;
        assert!(result.unwrap_err().to_string().contains("stream ended"));

        let mut events = stream::iter([()]);
        let result = wait_for_match(&mut events, Duration::from_secs(1), |_| async {
            Err::<Option<()>, Box<dyn Error>>("lookup failed".into())
        })
        .await;
        assert!(result.unwrap_err().to_string().contains("lookup failed"));
    }
}
