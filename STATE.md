# Project state

**Last updated:** 2026-11-25
**Phase:** Architecture and hardware validation
**Implementation:** None yet

## Confirmed with the user

- Reuse the existing Arduino Pro Micro + HC-06 instead of buying an ESP32-S3.
- The wireless link is Bluetooth Classic SPP, not BLE. That is acceptable.
- Keep Wi-Fi out of the initial design.
- Build a native Rust controller for Windows and Linux.
- Required features: clipboard/text, manually selected German/US target layout,
  special keys, key combinations, and mouse input.
- BIOS/UEFI input is a primary use case; the target receives USB HID.
- Deliver the features in stages; none are being dropped.
- Leave the legacy projects untouched.
- Keep commits in the `bthid` Git repository; do not push to a remote.
- Project documentation can be maintained in English.

## Current architectural baseline

See [architecture.md](docs/architecture.md) for accepted decisions and
[protocol.md](docs/protocol.md) for the draft device contract.

The selected firmware hardware is an 8-bit Pro Micro, not an ESP32. `bthid` is
the new standalone project and Git repository.

## Next actions

1. Record the exact Pro Micro and HC-06 board/module markings, voltage/clock,
   wiring, and baud rate before relying on assumptions.
2. Verify pairing and a serial data round-trip on both Windows and Linux.
3. Locate/identify the legacy `Keyboard_DE.h` dependency and establish what
   German/US mappings it actually implements.
4. Build a minimal USB-HID/serial proof before settling protocol framing or
   choosing the Rust Bluetooth/serial libraries.

## Risks / unresolved

- Linux RFCOMM connection and permissions are not yet tested.
- The checked workspace does not contain `Keyboard_DE.h`; its source and
  behavior are unknown.
- Current link throughput, HC-06 configuration, board voltage, and exact
  Pro Micro variant are unverified.
- Protocol encoding, GUI toolkit, and application packaging are open.

## Context maintenance rules

- Update this file when a decision changes or a validation gate passes/fails.
- Keep accepted decisions in `docs/architecture.md`; avoid duplicating a second
  evolving architecture summary elsewhere.
- Update `docs/protocol.md` when command semantics or framing become decided.
- Record test commands and results with each implementation change.
- Re-open an accepted decision only when new hardware or test evidence requires
  it; otherwise use these files as the source of truth across sessions.
