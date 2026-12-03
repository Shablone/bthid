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

## Native Rust CLI shell

The `bthid` binary wraps the reusable `BthidConnection` library:

```sh
cargo run --bin bthid -- --layout de rust bthid cli
cargo run --bin bthid -- --layout us --clipboard
```

It supports text arguments and clipboard text. The layout is selected once for
the current Dongle session, and no Enter key is sent after text.

Hardware verification on 2026-11-30:

- Linux found `bthid-s3`, set DE, and received `ACK_DE` for `rust bthid cli`.
- Linux set US and sent a known clipboard string; the Dongle returned `ACK_US`.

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

## egui desktop shell

The `bthid-gui` binary provides the first native desktop interface:

- target layout selection between US and DE
- multiline text input
- send text
- send clipboard text
- connect/status feedback
- navigation keys
- F1 through F12
- Ctrl+Alt+Delete, Alt+Tab, Alt+F4 and Win+R

Run locally:

```sh
cargo run --bin bthid-gui
```

The Linux window launches successfully. Windows cross-compilation uses the
glow renderer and is prepared but not hardware-verified.

The worker keeps a BLE connection open after the first successful action.
The layout is sent on the first action and whenever the selection changes.
Status messages include worker elapsed time for actions, not confirmation that
the target processed the USB input. Discovery ends when the Dongle is found,
with a four-second maximum search wait; an already connected Dongle can be
reused. Connection and layout setup may take additional time. Discovery and
latency have been tested on Linux but not yet on Windows.
