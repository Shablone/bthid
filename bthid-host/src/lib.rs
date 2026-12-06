mod connection;
mod protocol;

pub use connection::{
    BthidConnection, DEFAULT_DEVICE_NAME, LOG_CHARACTERISTIC_UUID, RX_CHARACTERISTIC_UUID,
    SERVICE_UUID, TX_CHARACTERISTIC_UUID,
};
pub use protocol::{MouseAction, TargetLayout};
