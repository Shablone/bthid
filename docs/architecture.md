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

1. **Hardware:** start with the existing ATmega32U4 Arduino board and HC-06.
   USB currently identifies it as an Arduino Leonardo; use that PlatformIO
   profile provisionally. Do not require buying an ESP32-S3 for the initial
   project.
2. **Wireless transport:** use Bluetooth Classic SPP through a serial
   connection. This is not BLE, but still works without using a Wi-Fi network.
3. **Host application:** build a native Rust application for Windows and Linux.
4. **Target interface:** the Pro Micro presents USB HID; the target PC needs no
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
│ HC-06 ─ UART ─ ATmega32U4 firmware  │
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
Windows and Linux connection setup are separate validation gates: in particular,
verify whether Linux can pair/connect and expose the HC-06 as an RFCOMM serial
device without requiring a confusing manual workflow. Do not assume a generic
BLE library can talk to the HC-06.

Keep the OS-specific connection implementation behind a small transport
interface. Choose the Rust Bluetooth/serial libraries only after a short
Windows-and-Linux connection spike.

### Text and keyboard layouts

The controller sends text together with an explicit target layout identifier
(initial profiles: `de-DE` and `en-US`). The proposed single source of truth for
character-to-HID mapping is the firmware, so future controller frontends do not
need separate layout tables. This proposal must be checked against the
ATmega32U4's memory and the supported character set before implementation.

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
First verify the HC-06 model and pairing configuration, then document the actual
protection and limitations of the chosen link. Never expose secrets or fixed
pairing credentials in source code.

## Delivery order

1. Confirm the ATmega32U4/HC-06 wiring and prove serial connection on Windows
   and Linux.
2. Prove a minimal firmware path: receive a bounded command and emit/release USB
   keyboard reports.
3. Add text transfer, chunking, and manually selected DE/US mapping.
4. Add special keys and combinations.
5. Add mouse movement and buttons.
6. Package and document the Rust application for Windows and Linux; verify the
   whole workflow on a BIOS/UEFI screen.

These are implementation stages, not cuts to the required feature set.

## Open decisions and validation gates

- Exact ATmega32U4 board variant, clock/voltage, HC-06 variant, wiring, and
  configured baud rate.
- Linux pairing/RFCOMM workflow and the Rust API/library to use on both OSes.
- Source and behavior of the legacy `Keyboard_DE.h` dependency.
- Supported character set, layout tables, text chunk size, and serial throughput.
- Protocol framing, encoding, version negotiation, and response format.
- Desktop GUI toolkit and application packaging.
