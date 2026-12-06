# bthid host tools

The `bthid-host/` crate contains the reusable `BthidConnection` library, the
`bthid` CLI and the egui GUI `bthid-gui`. They talk to the ESP32-S3 over BLE.

Run unit tests with `cargo test --lib` from `bthid-host/`.

## Native Rust CLI shell

The `bthid` binary wraps the reusable `BthidConnection` library:

```sh
cargo run --bin bthid -- --layout de rust bthid cli
cargo run --bin bthid -- --layout us --clipboard
```

It supports text arguments and clipboard text. The layout is selected once for
the current Dongle session. Line breaks (LF, CRLF or CR) send Enter; a trailing
line break sends Enter too, but no additional Enter is appended.

Hardware verification on 2026-11-30:

- Linux found `bthid-s3`, set DE, and received `ACK_DE` for `rust bthid cli`.
- Linux set US and sent a known clipboard string; the Dongle returned `ACK_US`.

## egui desktop shell

The `bthid-gui` binary provides the first native desktop interface:

- target layout selection between US and DE
- multiline text input
- send text
- send clipboard text
- connect/status feedback
- navigation keys
- Windows key
- F1 through F12
- Ctrl+Alt+Delete, Alt+Tab, Alt+F4 and Win+R
- opt-in mouse area for relative movement, left/right clicks and vertical scroll

Run locally:

```sh
cargo run --bin bthid-gui
```

The Linux window launches successfully. Windows cross-compilation uses the
glow renderer and is prepared but not hardware-verified.

The worker keeps a BLE connection open after the first successful action.
The layout is sent on the first action and whenever the selection changes.
Status messages include worker elapsed time for actions, not confirmation that
the target processed the USB input. Discovery ends when the Dongle is found,
with a four-second maximum search wait; an already connected Dongle can be
reused. Connection and layout setup may take additional time. Discovery and
latency have been tested on Linux but not yet on Windows.

Connect, then enable mouse control and move the local pointer inside the mouse
area. Movement is relative; leave and re-enter the area to reposition the local
pointer without moving the target. Clicks are sent on release inside the area.
There is no drag or middle-click support. Disabling mouse control clears queued
events, but a command already being sent may still reach the target. The queue
combines adjacent movement and stops mouse control with an error if it falls
too far behind. Movement is written without waiting for an ACK and paced at
about 20 ms per step, matching the BLE link so packets do not queue up; clicks still wait for their ACK. BLE/USB latency, movement
sensitivity, scrolling and BIOS/UEFI compatibility have not yet been verified on
hardware. The mouse feature needs the updated firmware.

"Capture" confines and hides the local pointer and forwards raw mouse movement,
clicks and scrolling, and keyboard keys (physical key down/up, passthrough)
anywhere in the window. Mouse sensitivity is set with a slider. Release with
AltGr, by losing window focus, or on any connection error. AltGr is not
forwarded. Ctrl+C, Ctrl+V and Ctrl+X are not forwarded yet, and keypad keys are
not mapped separately. Capture is untested on Windows and Wayland.

Use a separate controller and target computer: if the Dongle is connected to
the controller's own USB port, forwarded mouse movement can feed back into the
GUI and cause unintended movement or clicks.
