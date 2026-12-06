# bthid

`bthid` is a cross-platform controller and firmware project for sending keyboard
and mouse input from a laptop to a target PC. The target receives ordinary USB
HID input, so it needs no companion software or Bluetooth support. BIOS/UEFI
use is a primary requirement.

## Target hardware

The implementation now targets an **ESP32-S3**, so one chip provides both
native USB HID and Bluetooth Low Energy control:

```text
Rust desktop controller (Windows or Linux)
        │ BLE
        ▼
ESP32-S3 ─ native USB HID ─ Target PC
```

The attached AYWHP ESP32-S3 Mini is identified directly as an ESP32-S3 (QFN56,
revision v0.2) with 4 MB flash, 2 MB embedded PSRAM, Wi-Fi, BLE and
USB-Serial/JTAG. BLE is the primary controller link; Wi-Fi may be a later
optional transport.

The previous Arduino Leonardo/JDY-30/Classic-SPP work and its smoke-test
firmware were removed from the tree. They remain in git history.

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
- [Rust host tools](host-probe/README.md) include the BLE CLI and the egui GUI.

Text input, special keys, combinations, mouse input and live capture (mouse and
keyboard) are implemented. Passthrough keys are partly hardware-verified (Ctrl+C
and Ctrl+V are not forwarded yet). KEY and TEXT keep keys held by passthrough.
Keepalive for held keys, keypad keys and reliable long-text transfer remain open.
