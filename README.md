# bthid

`bthid` is a cross-platform controller and firmware project for sending keyboard
and mouse input from a laptop to a target PC. The target receives ordinary USB
HID input, so it needs no companion software or Bluetooth support. BIOS/UEFI
use is a primary requirement.

## Initial hardware

The first implementation reuses the existing **Arduino Leonardo/ATmega32U4 +
JDY-30** hardware. The module is an HC-06-compatible Bluetooth Classic SPP
replacement. USB identifies the board as an Arduino Leonardo (VID/PID
`2341:8036`); its physical model marking is unreadable.

```text
Rust desktop controller
        │ Bluetooth Classic SPP (serial)
        ▼
     JDY-30 ─ UART ─ Arduino Leonardo ─ USB HID ─ Target PC
```

The Bluetooth link is Classic SPP, not BLE. The Leonardo is the USB HID device.
An ESP32-S3/BLE design is not the current target.

## Required features

- Native Rust controller for Windows and Linux.
- Send clipboard/text using an explicitly selected German or US target layout.
- Special keys and key combinations.
- Mouse movement and buttons.
- Reliable delivery for longer text, with clear errors and safe release of held
  keys/buttons after a disconnect.

All listed features are in scope. They will be implemented in small, testable
steps rather than all at once.

## Project notes

- [Architecture](docs/architecture.md) records accepted decisions, boundaries,
  and validation gates.
- [Protocol draft](docs/protocol.md) describes the logical device contract; wire
  framing is not decided yet.
- [Current state](STATE.md) is the concise handoff/checkpoint for ongoing work.
- [Rust host probe](host-probe/README.md) validates SPP with `PING`/`PONG` only;
  it does not send HID input.

No feature-bearing firmware or full desktop controller has been implemented yet.
