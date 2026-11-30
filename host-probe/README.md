# Bluetooth SPP host probe

This minimal Rust utility validates the desktop-to-device Bluetooth Classic
serial link. It sends exactly `PING\n` and waits for `PONG`; it cannot send
keyboard or mouse input.

The probe ignores and reports up to eight non-`PONG` lines because the JDY-30
currently sends data to the firmware as soon as the SPP connection opens.

## Linux

Requires a running BlueZ `bluetoothd` and the Bluetooth device address. SDP
currently reports RFCOMM channel 1 for the tested module:

```sh
cargo run -- AA:BB:CC:DD:EE:FF 1
```

The direct RFCOMM socket uses BlueZ through the `bluer` crate; no `/dev/rfcomm`
device is required.

## Windows

Pair the module through Windows Bluetooth settings and identify its outgoing
Bluetooth serial COM port. Then run:

```powershell
cargo run -- COM5
```

The Windows pairing and COM-port workflow has not yet been hardware-tested.

## ESP32-S3 BLE text probe

The `ble-probe` binary uses the cross-platform `btleplug` crate. It scans for
the `bthid-s3` BLE name, discovers its Nordic-UART-style GATT service, sets a
volatile target layout, and sends an optional UTF-8 text command:

```sh
cargo run --bin ble-probe -- DE "rust ok"
cargo run --bin ble-probe -- US "test text"
```

The Linux path is hardware-verified. Windows support is prepared in the same
crate but has not yet been hardware-tested.
