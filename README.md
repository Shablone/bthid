# bthid

`bthid` is a cross-platform controller and firmware project for sending keyboard
and mouse input from a laptop to a target PC. The target receives ordinary USB
HID input, so it needs no companion software or Bluetooth support. BIOS/UEFI
use is a primary requirement.

## Initial hardware

The first implementation will reuse the existing **ATmega32U4 Arduino board +
HC-06** hardware. USB currently identifies the board as an Arduino Leonardo
(VID/PID `2341:8036`); the physical board has no readable model marking, so the
Leonardo build profile is provisional.

```text
Rust desktop controller
        │ Bluetooth Classic SPP (serial)
        ▼
     HC-06 ─ UART ─ Arduino Leonardo ─ USB HID ─ Target PC
```

The HC-06 link is Bluetooth Classic SPP, not BLE. The Pro Micro is the USB HID
device. An ESP32-S3/BLE design is not the current target.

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

No new firmware or desktop application has been implemented yet.
