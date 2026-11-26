# Project state

**Last updated:** 2026-11-26
**Phase:** Rust host transport spike
**Implementation:** PING-only Rust host probe added and verified on Linux

## Confirmed with the user

- Reuse the existing ATmega32U4 Arduino board and serial Bluetooth module; no
  ESP32-S3 purchase is required.
- The module appears as `JDY-30`; the user confirmed it is their HC-06-compatible
  replacement.
- Use Bluetooth Classic SPP, not BLE; Wi-Fi is not part of the initial design.
- Build a native Rust controller for Windows and Linux.
- Required features: clipboard/text, manually selected German/US target layout,
  special keys, key combinations, and mouse input.
- BIOS/UEFI input is a primary use case; the target receives USB HID.
- Deliver all required features in stages; leave the legacy projects untouched.
- Keep commits in the `bthid` repository and do not push to a remote.
- Project files may be maintained in English.

## Hardware and firmware

The connected board reports USB VID/PID `2341:8036` and the product name
`Arduino Leonardo`; the physical board marking is unreadable. PlatformIO's
Leonardo profile is used provisionally. The board appears at `/dev/ttyACM0`.

The legacy sketch uses UART `9600` and SoftwareSerial Arduino RX=15/TX=16. The
user confirmed Arduino pin 15 connects to module TX and pin 16 to module RX.
The exact board variant, voltage compatibility, and module UART configuration
remain unverified.

The smoke-test firmware in `firmware/` was uploaded after user approval.
`avrdude` wrote and verified the image; the board re-enumerated successfully.
The firmware initializes USB HID but emits no key or mouse reports. PlatformIO
build usage: run `pio run` from `firmware/`; the build uses 385 bytes RAM and
7,502 bytes flash.

## Bluetooth test result

On 2026-11-26, SDP discovery reported Serial Port Profile on RFCOMM channel 1.
A direct Linux RFCOMM socket connected and sent `PING\n`; the firmware returned
`PONG\r\n`. This worked without an explicit pairing step or `/dev/rfcomm`
device. The `rfcomm` command could not create a TTY with normal user permissions.

On two fresh Python socket connections and one Rust probe run, the first
received bytes were `ERR\r\n`, followed by `PONG\r\n` after the `PING`. This
likely reflects connection-time module/UART data, but the exact input has not
been captured. A reconnect attempted immediately once failed with `Device or
resource busy`; retrying after three seconds succeeded.

No pairing was explicitly performed, but this does not establish whether the
link is encrypted or authenticated. Only `PING` was sent; no text or HID input
was tested. Avoid sensitive input until link security and application-level
authorization are understood.

## Host probe

The PING-only Rust utility is in `host-probe/`. It uses `bluer` direct RFCOMM
sockets on Linux and `serialport` for a paired COM port on Windows. The Linux
probe passed against the connected board and reported the initial `ERR` line
before succeeding on `PONG`. It has no keyboard or mouse commands. Unit tests
passed, and the Windows target cross-compiles successfully.

Run unit tests with `cargo test` from `host-probe/`. Windows hardware behavior
has not yet been verified.

## Next actions

1. Verify Windows pairing/COM behavior using the Rust host probe.
2. Capture/identify the module's connection-time UART status line and account
   for it in framing.
3. Determine the module's authentication/encryption behavior before enabling
   real input.
4. Locate/identify the legacy `Keyboard_DE.h` dependency and establish its
   German/US mapping behavior.
5. Use the host probe to decide the production Rust transport abstraction.

## Open risks and decisions

- Windows pairing/COM behavior and Bluetooth permissions are not tested.
- Link authentication/encryption is not verified.
- Module connection-time bytes are not captured.
- Immediate reconnect may need a short retry delay.
- Linux RFCOMM channel discovery/selection, protocol framing, GUI toolkit, and
  application packaging remain open.
- The checked workspace does not contain `Keyboard_DE.h`.

## Context maintenance rules

- Update this file when a decision changes or a validation gate passes/fails.
- Keep accepted decisions in `docs/architecture.md`.
- Update `docs/protocol.md` when command semantics or framing become decided.
- Record test commands and results with each implementation change.
- Re-open accepted decisions only when new hardware or test evidence requires
  it; otherwise use these files as the source of truth across sessions.
