# Device protocol (draft)

**Status:** Logical requirements only. This document deliberately does not
choose byte framing, a serialization format, or a Rust library.

The ESP32-S3 transport is BLE GATT. The host writes bounded commands to one RX
characteristic and receives responses/status through one TX characteristic.
GATT writes do not imply a byte stream, so each write is one complete framed
operation.

On `main` the GATT link is unencrypted and unauthenticated. The RX
characteristic accepts writes from any BLE client, so these commands are not
protected against nearby devices.

The Leonardo/JDY-30 Classic-SPP transport was a legacy proof. It is not the
ESP32-S3 wire protocol.

The first text command is `TEXT:<utf-8>`. The target layout is a volatile
session setting:

- `SETUS` selects US-English.
- `SETDE` selects German.
- `TEXT:<text>` types text using the currently selected layout.

Special-key commands use layout-independent names:

- `KEY:ENTER`, `KEY:TAB`, `KEY:ESC`, `KEY:BACKSPACE`, `KEY:DELETE`,
  `KEY:HOME`, `KEY:END`, `KEY:UP`, `KEY:DOWN`, `KEY:LEFT`, `KEY:RIGHT`,
  `KEY:WIN` (left Windows/GUI modifier)
- `KEY:F1` through `KEY:F12`

Combinations are sent as one atomic press/release operation:

- `COMBO:CTRL+ALT+DELETE`
- `COMBO:ALT+TAB`
- `COMBO:ALT+F4`
- `COMBO:WIN+R`

The modifier names are `CTRL`, `SHIFT`, `ALT`, `ALTGR`, `WIN`; key names also
include letters `A` through `Z` and digits `0` through `9`. Letters identify
the labelled key in the selected target layout (in particular, DE swaps Y and
Z); they do not imply Shift. A combination requires at least one modifier.
F13 and higher are not supported. The firmware sends one HID report containing
the full combination, then a release report. The USB library does not expose
the send result through this interface, so an ACK does not prove that the
target received or accepted the report.

The first mouse commands are:

- `M:<x>,<y>,<wheel>` sends one relative movement and vertical wheel report.
  Each value is an integer from -127 through 127. Positive X moves right,
  positive Y moves down, and positive wheel scrolls up.
- `CLICK:L` and `CLICK:R` press and release the left or right button.

Valid commands return `ACK_MOUSE`; malformed mouse commands return `ERR_MOUSE`.
The host sends `M:` moves without waiting for an ACK, paced at about 20 ms per
step. Clicks still wait for their ACK.
Mouse buttons are released after a click and on BLE disconnect. The USB mouse
API does not expose report delivery, so an ACK does not prove that the target
processed the movement or click. Held buttons, dragging, and horizontal
scrolling are not implemented.

Passthrough commands send physical keys without layout translation, so the
target's own layout decides the characters. The argument is the HID keyboard
usage (page 0x07) in two hex digits, from `04` through `E7`:

- `KDOWN:<usage>` presses a key and `KUP:<usage>` releases it. Modifiers
  use `E0` through `E7`.
- `RELEASE` releases all keys and modifiers and returns `ACK_RELEASE`.

`KDOWN` and `KUP` are not acknowledged, like `M:` moves. A malformed usage
returns `ERR_KEY`; a press with all six key slots taken returns `ERR_FULL`.
The firmware tracks held keys and modifiers and releases all of them on BLE
disconnect, on `RELEASE`, and when no passthrough event arrives for 5 s. A key
held longer than 5 s without new events is released early, and auto-repeat is
not sent.

The firmware validates a complete text command before typing it. An
unsupported or incomplete UTF-8 character produces `ERR_CHAR` without typing
any of that command. This does not make USB delivery atomic: a disconnect or
USB failure can still leave a partial output. Some characters and transport
length limits still need hardware verification.

The controller sends the chosen layout as part of the first active session
connection. It may use a UI default, but the user can change it for the next
target PC at any time. The Dongle does not persist this setting across reboots.

One BLE write is one complete command. There is no automatic Enter after text.
Text line breaks (`LF`, `CRLF`, or standalone `CR`) each send one Enter key,
including a trailing line break. Enter may submit a form or run a command on
the target.
Unsupported UTF-8 characters return an explicit `ERR_CHAR` notification.
`TEXT` checks for a free key slot before typing and returns `ERR_FULL` if none
is free, so nothing is typed partially. `KEY` and `COMBO` also return
`ERR_FULL` when no slot is free. The taps are added on top of the keys held by
passthrough, which stay held. `PING` returns `PONG`.

## Diagnostic log (LOG characteristic)

The LOG characteristic (`6E400005-…`) is readable and writable without pairing.
It returns the dongle's in-RAM event lines (`boot`, `connect peer=`,
`disconnect reason=`). The client writes a decimal byte offset, then reads a
chunk: `<start>\n` followed by up to 180 bytes of log text. `start` is the
offset actually sent, which is clamped to the oldest byte still in the 4 KiB
ring buffer. An empty chunk means the client has reached the end.

## Logical operations

The protocol needs to represent:

| Operation | Required information |
|---|---|
| Handshake | Protocol version and supported capabilities |
| Text input | Transfer identifier, selected target layout, total length, and UTF-8 text |
| Key input | HID key usage and press/release action |
| Key combination | Modifier set and key usage, with deterministic release behavior |
| Mouse input | Relative movement, wheel movement, and button state/action |
| Liveness | Request/response or heartbeat sufficient to detect a stale connection |
| Result | Matching request/transfer identifier, completion status, and explicit error |

These are semantic operations, not wire-level command names.

## Required behavior

- A receiver can distinguish complete messages, reject malformed input, and
  recover from partial reads.
- The protocol is versioned so incompatible controller/firmware changes fail
  clearly.
- Text transfer is chunkable and flow-controlled. Chunks must be associated
  with one transfer and accepted only in the expected order.
- Text is interpreted using the explicit target-layout profile. The initial
  profiles are German (`de-DE`) and US English (`en-US`).
- Unsupported text and invalid key/mouse values produce explicit errors.
- Key and mouse state is released on disconnect, timeout, cancellation, or
  protocol failure.
- The controller can distinguish “accepted” from “fully sent/typed” where
  needed, and reports failures to the user.

## Still to decide

- Binary framing versus a bounded text encoding.
- Maximum frame and text-chunk sizes, sequence numbering, and timeouts.
- Whether text is streamed character-by-character or buffered in bounded chunks.
- Exact HID usage representation and atomicity rules for key combinations.
- Whether a checksum is useful in addition to the serial/Bluetooth link checks.

Choose the simplest format that fits the ESP32-S3 and is easy to test on both
host operating systems. Do not implement from this draft until the BLE smoke
test confirms GATT behavior and MTU assumptions.
