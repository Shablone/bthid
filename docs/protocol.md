# Device protocol (draft)

**Status:** Logical requirements only. This document deliberately does not
choose byte framing, a serialization format, or a Rust library.

The first transport is a Bluetooth Classic SPP serial byte stream between the
desktop controller and JDY-30 module. Protocol messages must therefore provide
own boundaries; serial read and write calls do not preserve message boundaries.

The current firmware's `PING`/`PONG` line exchange is a temporary hardware
smoke test only. It does not settle the production framing or command format.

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

Choose the simplest format that fits the ATmega32U4's memory and is easy to test
on both host operating systems. Do not implement from this draft until the
hardware spike confirms the real baud rate and connection behavior.
