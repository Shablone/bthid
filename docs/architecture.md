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

1. **Hardware:** target the ESP32-S3; it provides native USB HID and BLE in one
   chip. The ESP32-S3 must have native USB-OTG/USB-Serial support.
2. **Wireless transport:** use BLE GATT as the primary controller link.
   Wi-Fi/AP control is optional and may be added later.
3. **Host application:** build a native Rust application for Windows and Linux.
4. **Target interface:** the ESP32-S3 presents USB HID; the target PC needs no
   companion software.
5. **Scope:** text/clipboard, German and US target layouts, special keys,
   combinations, and mouse input are all required, delivered incrementally.
6. **Legacy projects:** use them as reference and leave their files untouched.
7. **Repository:** `bthid` is its own Git repository. Keep commits local; do not
   push to a remote unless explicitly requested.
8. **Initial mouse control:** an opt-in GUI area forwards relative movement,
   left/right clicks and vertical scrolling. Dragging and middle-click are
   deferred. Desktop and BIOS/UEFI are intended targets, pending testing.
9. **Live capture:** one capture mode grabs the pointer (raw relative motion,
   hidden cursor) and forwards mouse and keyboard input, similar to
   Hyper-V/VMware. AltGr releases capture and is not forwarded. Capture is
   released on focus loss and its held keys are released on the target. Keyboard
   input is window-scoped (no global hook for Win or Alt+Tab). Pairing/bonding is
   deferred, so live input runs over the unencrypted BLE link on `main` (see
   Security and legacy behavior).
10. **Keyboard modes:** *typing mode* sends the text field content via the
    layout-translated `TEXT:`, with special keys via `KEY:`/`COMBO:`. In the GUI
    it is the "Send on Enter" option: Enter sends, Shift+Enter inserts a line
    break that the target receives as Enter. *Passthrough mode* is used only
    during live capture. It sends physical key down/up (`KDOWN`/`KUP`) without
    layout translation, so the target layout decides the characters. Stuck keys
    are released by a 5 s firmware watchdog, on disconnect and by `RELEASE`.

## Component boundaries

```text
┌─────────────────────────────────────┐
│ Rust desktop controller             │
│ UI, clipboard, chosen target layout │
└──────────────────┬──────────────────┘
                   │ command protocol
┌──────────────────▼──────────────────┐
│ BLE GATT control connection         │
│ Windows/Linux BLE central            │
└──────────────────┬──────────────────┘
                   │ GATT write/notify
┌──────────────────▼──────────────────┐
│ ESP32-S3 firmware                    │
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

BLE replaces Classic SPP for the ESP32-S3 target. The firmware should expose a
single Nordic-UART-style RX/TX GATT service as the first command transport, or
an equivalent small custom service with explicit UUIDs.

Bluetooth pairing is enabled or disabled independently of HID enumeration.
The first smoke test should advertise without pairing and send only `PING`/
`PONG`; actual HID input remains disabled until the USB and BLE state machines
have been verified.

Classic-SPP and JDY-30 experience remains relevant only to the old setup. The
JDY-30 code and Linux RFCOMM probe must not be loaded into the ESP32-S3
firmware path.

Hardware verification on 2026-11-29 confirmed both main surfaces:

- Linux enumerated the board as a USB keyboard and mouse.
- BLE advertised as `bthid-s3`.
- A GATT write of `PING` returned a `PONG` notification.

### Text and keyboard layouts

The controller sends text together with an explicit target layout identifier
(initial profiles: `de-DE` and `en-US`). The controller includes one layout
selection in the first active BLE session, and the user can change it until the
next reboot or another explicit layout change. The selection is not persisted.
The proposed single source of truth for character-to-HID mapping is the
firmware, so future controller frontends do not need separate layout tables.
This proposal must be checked against the
ESP32-S3 flash/RAM and the supported character set before implementation.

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

- BLE write operations are not an arbitrary stream. The protocol needs explicit
  framing or a bounded operation payload.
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

Current BLE state on `main`: the link is unencrypted and unauthenticated, with
no bonding or PIN pairing. Any BLE device in range can send input. PIN pairing
and bonding work is kept on branch `pairing-encryption`.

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

1. Build a BLE-only PING/PONG and BLE advertising smoke test.
2. Prove native USB HID text output and safe key release.
3. Add text transfer, chunking, and manually selected DE/US mapping.
4. Add special keys and combinations.
5. Add mouse movement and buttons.
6. Package and document the Rust application for Windows and Linux; verify the
   whole workflow on a BIOS/UEFI screen.

These are implementation stages, not cuts to the required feature set.

## Open decisions and validation gates

- Exact AYWHP board GPIO/pin and reset/boot behavior.
- BLE pairing, bonding, and authorization requirements (deferred; see
  branch `pairing-encryption`).
- Source and behavior of the legacy `Keyboard_DE.h` dependency.
- Supported character set, layout tables, text chunk size, and serial throughput.
- Protocol framing, encoding, version negotiation, and response format.
- Desktop GUI toolkit and application packaging.
