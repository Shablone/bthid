# Project state

**Last updated:** 2026-11-25
**Phase:** HC-06 smoke test ready for laptop verification
**Implementation:** Safe HC-06 PING/PONG smoke test flashed; Bluetooth exchange untested

## Confirmed with the user

- Reuse the existing ATmega32U4 Arduino board + HC-06 instead of buying an
  ESP32-S3.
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

The connected board reports USB VID/PID `2341:8036` and the product name
`Arduino Leonardo`; the physical board marking is unreadable. Use PlatformIO's
Leonardo profile provisionally. `/dev/ttyACM0` is available to the current user.
The old sketch uses HC-06 baud `9600` and software-serial pins RX=15/TX=16;
the user believes the existing wiring matches, but will verify it later.

The smoke-test firmware was uploaded to `/dev/ttyACM0` after user approval.
`avrdude` wrote and verified the image, and the board re-enumerated as an
Arduino Leonardo. The previous firmware on the board was replaced; legacy
project source files were not changed.

The PlatformIO Leonardo build succeeds with the official Arduino Keyboard and
Mouse libraries. Build usage: run `pio run` from `firmware/`. The build reports
385 bytes of RAM and 7,502 bytes of flash used. The sketch initializes USB HID
but emits no key or mouse reports. It has not yet received `PING` from the HC-06.

## Next actions

1. On the laptop, pair/connect to the HC-06 and verify the `PING`/`PONG`
    round-trip using the existing RX=15/TX=16 wiring.
2. Verify pairing and a serial data round-trip on Windows and Linux.
3. Locate/identify the legacy `Keyboard_DE.h` dependency and establish what
   German/US mappings it actually implements.
4. After the hardware spike, settle protocol framing and choose the Rust
   Bluetooth/serial libraries.

## Risks / unresolved

- `PING`/`PONG` and the HC-06 UART wiring have not yet been tested on hardware.
- Linux RFCOMM connection and permissions are not yet tested.
- The checked workspace does not contain `Keyboard_DE.h`; its source and
  behavior are unknown.
- Current link throughput, HC-06 configuration, board voltage, exact
  ATmega32U4 board variant, and RX/TX wiring are unverified.
- Protocol encoding, GUI toolkit, and application packaging are open.

## Context maintenance rules

- Update this file when a decision changes or a validation gate passes/fails.
- Keep accepted decisions in `docs/architecture.md`; avoid duplicating a second
  evolving architecture summary elsewhere.
- Update `docs/protocol.md` when command semantics or framing become decided.
- Record test commands and results with each implementation change.
- Re-open an accepted decision only when new hardware or test evidence requires
  it; otherwise use these files as the source of truth across sessions.
