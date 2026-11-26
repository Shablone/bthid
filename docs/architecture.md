# Architecture

**Status:** Initial architecture baseline; hardware and cross-platform behavior
still need validation.

## Goals

- Let a Windows or Linux laptop send text and input to a target PC over a direct
  wireless link.
- Present as a standard USB keyboard/mouse to the target, including BIOS/UEFI.
- Make the intended target keyboard layout selectable as German or US.
- Reuse the already available hardware where it can meet the requirements.
- Keep the controller, transport, command protocol, and HID output separable so
  the implementation can evolve without rewriting every layer.

## Accepted decisions

1. **Hardware:** start with the existing Arduino Leonardo/ATmega32U4 and
   JDY-30 serial module (user-confirmed HC-06-compatible replacement). Do not
   require buying an ESP32-S3 for the initial project.
2. **Wireless transport:** use Bluetooth Classic SPP through a serial
   connection. This is not BLE, but still works without using a Wi-Fi network.
3. **Host application:** build a native Rust application for Windows and Linux.
4. **Target interface:** the Leonardo presents USB HID; the target PC needs no
   companion software.
5. **Scope:** text/clipboard, German and US target layouts, special keys,
   combinations, and mouse input are all required, delivered incrementally.
6. **Legacy projects:** use them as reference and leave their files untouched.
7. **Repository:** `bthid` is its own Git repository. Keep commits local; do not
   push to a remote unless explicitly requested.

## Component boundaries

```text
┌─────────────────────────────────────┐
│ Rust desktop controller             │
│ UI, clipboard, chosen target layout │
└──────────────────┬──────────────────┘
                   │ command protocol
┌──────────────────▼──────────────────┐
│ OS Bluetooth Classic SPP connection │
│ Windows: serial/COM path             │
│ Linux: BlueZ/RFCOMM path (to verify) │
└──────────────────┬──────────────────┘
                   │ RFCOMM byte stream
┌──────────────────▼──────────────────┐
│ JDY-30 ─ UART ─ ATmega32U4 firmware │
│ framing, validation, layout, HID     │
└──────────────────┬──────────────────┘
                   │ USB HID
                   ▼
             Target PC / BIOS
```

The Rust controller owns user interaction, clipboard access, connection status,
and explicit selection of the *target's* layout. The device firmware owns
protocol validation and the USB HID state. The logical protocol must not depend
on a particular desktop UI toolkit.

### Bluetooth connection

The old Windows application uses a serial port, which is consistent with SPP.
Windows and Linux connection setup are separate validation gates. Do not assume
a generic BLE library can talk to this Classic SPP module.

Keep the OS-specific connection implementation behind a small transport
interface. The Linux transport has been validated with a direct RFCOMM socket;
the user confirms the legacy Windows application works over its serial port.
Testing the new Rust Windows COM-port implementation is deferred; it is not a
blocker for the current development phase.

The Linux hardware spike on 2026-11-26 identified the user's nearby serial
module as `JDY-30` (user-confirmed HC-06 replacement). SDP reports the Serial
Port Profile on RFCOMM channel 1. A direct Linux RFCOMM socket connected and
completed the firmware's `PING`/`PONG` exchange without creating a `/dev/rfcomm`
device or explicitly pairing first. The `rfcomm` command itself could not create
a TTY with normal user permissions, so prefer a direct socket transport over a
root-managed RFCOMM device on Linux.

The first bytes received after a fresh connection were `ERR`, followed by
`PONG` after `PING`. This indicates unsolicited module/UART data is reaching
the current line-oriented smoke-test firmware; its exact content is not yet
logged. The host protocol must tolerate or explicitly identify connection-time
status data. An immediate reconnect once failed with `Device or resource busy`;
reconnecting after a three-second pause succeeded.

The successful test did not explicitly pair the module. This does not establish
whether the connection was encrypted or otherwise authenticated. Do not send
sensitive text or enable input beyond diagnostics until the module's link
security and an application-level authorization strategy are understood.

For the first host-side diagnostic, use a direct RFCOMM socket on Linux
(`bluer`) and a serial COM port on Windows (`serialport`). The existing Windows
application is known to work; testing the new Rust COM-port path is deferred.
The transport choice remains provisional until that path is needed.

### Text and keyboard layouts

The controller sends text together with an explicit target layout identifier
(initial profiles: `de-DE` and `en-US`). The proposed single source of truth for
character-to-HID mapping is the firmware, so future controller frontends do not
need separate layout tables. This proposal must be checked against the
ATmega32U4's memory and the supported character set before implementation.

The old sketch includes `Keyboard_DE.h`, but that file is not present in the
checked legacy projects. The linked upstream Arduino
[`Keyboard_de_DE.h`](https://github.com/arduino-libraries/Keyboard/blob/master/src/Keyboard_de_DE.h)
is a likely relative: it defines special German key constants such as umlaut
and sharp-s keys. Character mapping lives separately in
[`KeyboardLayout_de_DE.cpp`](https://github.com/arduino-libraries/Keyboard/blob/master/src/KeyboardLayout_de_DE.cpp);
`Keyboard.begin()` defaults to the US table unless the German table is passed
explicitly. The old sketch calls `Keyboard.begin()` with no argument, so that
API would select US by default. Confirm the exact old header before attributing
its behavior to the upstream file.

The target layout cannot be detected from the BIOS. Selecting the wrong profile
can produce incorrect symbols even though the USB HID reports are valid. Define
and test the supported characters for each profile; unsupported characters must
be reported rather than silently substituted or typed incorrectly.

### Reliability and failure behavior

- SPP is a byte stream, not a message transport. The protocol needs explicit
  framing and must handle partial reads/writes.
- Longer text must be transferred in bounded chunks with acknowledgements or
  equivalent flow control; do not assume one serial write is delivered as one
  complete message.
- Malformed, incomplete, oversized, or unsupported requests must have an
  explicit error path.
- If the connection is lost or a request times out, release all held keyboard
  and mouse buttons. The controller must also expose connection/send failures
  instead of showing a success-shaped result.
- Pairing/connection alone must not trigger typing. Sending input requires an
  explicit user action in the controller.

### Security and legacy behavior

The old project contains a custom encryption mechanism. Do not carry that
mechanism forward as security: it is not a substitute for a reviewed protocol.
The Linux RFCOMM smoke test connected without an explicit pairing step; this
does not prove whether the module encrypts or authenticates the link. Verify the
module's configuration and document the actual protection and limitations
before enabling real input. This is a personal development tool, not a product;
avoid adding custom cryptography solely to imply product-grade security on the
small ATmega32U4. Prefer module/OS-provided pairing and authorization if
available. If the SPP link must remain open, make that limitation explicit and
let the user decide whether that is acceptable for the intended environment.
Never expose secrets or fixed pairing credentials in source code.

## Delivery order

1. Keep the current Linux SPP proof and existing Windows app behavior as the
   transport baseline; defer testing the new Rust Windows path.
2. Prove a minimal firmware path: receive a bounded command and emit/release USB
   keyboard reports.
3. Add text transfer, chunking, and manually selected DE/US mapping.
4. Add special keys and combinations.
5. Add mouse movement and buttons.
6. Package and document the Rust application for Windows and Linux; verify the
   whole workflow on a BIOS/UEFI screen.

These are implementation stages, not cuts to the required feature set.

## Open decisions and validation gates

- Exact ATmega32U4 board variant, clock/voltage, Bluetooth module variant,
  wiring, and configured baud rate.
- Module/OS pairing and authorization behavior; new Rust Windows serial path is
  intentionally not hardware-tested yet.
- Source and behavior of the legacy `Keyboard_DE.h` dependency.
- Supported character set, layout tables, text chunk size, and serial throughput.
- Protocol framing, encoding, version negotiation, and response format.
- Desktop GUI toolkit and application packaging.
