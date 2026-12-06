# bthid project state

This file declares the current state of the project: scope, implemented
behavior, invariants, verification status and open work. It is not a changelog.
History lives in git; rationale for accepted decisions lives in
`docs/architecture.md`; wire format lives in `docs/protocol.md`.

## Scope

- Controller: ESP32-S3 Mini (AYWHP, 4 MB flash, 2 MB PSRAM) with native USB
  HID and BLE GATT. Wi-Fi is not used.
- Target PC: receives USB HID (keyboard and mouse), for example BIOS/UEFI input
  and desktop input.
- Host: Rust tools in `host-probe/` for Windows and Linux. The crate contains
  a BLE library, the `bthid` CLI and the `bthid-gui` egui application.
- Legacy Leonardo/JDY-30 Classic-SPP firmware and host probes are removed from
  the tree and exist only in git history.
- License: GPL-3.0 (`LICENSE`).

## Implemented behavior

- Text typing with a volatile layout (US or DE). The layout is set per BLE
  session with `SETUS`/`SETDE`, is not persisted and resets on reboot.
- Characters outside the layout return `ERR_CHAR` and type nothing.
- Special keys and key combinations (`KEY`, `COMBO`).
- Mouse: relative movement (paced at 20 ms), vertical wheel, left and right
  click.
- Live capture: one mode for mouse and keyboard, scoped to the GUI window.
  The cursor is confined and hidden, and raw motion is used. AltGr releases
  capture and is not forwarded.
- Passthrough: physical key down/up (`KDOWN`, `KUP`) and `RELEASE`. Passthrough
  runs only during capture. The firmware releases held keys after a 5 s
  watchdog.
- Text field: "Send on Enter" sends the text and clears the field. Shift+Enter
  inserts a line break. Line breaks in text are sent as Enter (LF, CRLF, CR).
- A RAM ring-buffer log is readable over the LOG characteristic without
  pairing.

## Hardware verification status

Verified on Linux (USB and BLE):

- Native USB keyboard and mouse enumeration on the ESP32-S3 Mini.
- BLE advertising as `bthid-s3`, GATT commands and ACKs, including `TEXT` with
  US and DE layouts.
- Text in a Linux editor: US and DE characters from the tested set; `ERR_CHAR`
  for unsupported characters with no partial output.
- Editing keys and combinations: Ctrl+A, End, Ctrl+Shift+Left, Ctrl+Z, F2.
- Mouse movement, left/right click and scrolling on a Linux target.
- Mouse capture on Linux Mint/X11 (cursor confined, movement forwarded,
  AltGr releases capture).
- Shift+Left passthrough on the target PC.
- Multiline text sends Enter; the WIN button works on a Windows target.

Not verified or known broken:

- Ctrl+C/V/X are not forwarded during capture (see open issues).
- Windows passthrough, Windows capture behavior and the watchdog timing.
- Wayland capture.
- BIOS/UEFI input.
- Characters and key sets beyond the tested ones. Other layout variants.
- Reconnect after a replug with the current connection-interval setting.
- Latency on a Windows target. Local Linux measurements: first connect plus
  layout takes about 1.1–2 s with event-driven discovery; a short text send
  takes about 0.13 s.

Caution: do not send test keys until the target focus is safe.

## Hardware notes

- The ESP32-S3 board profile is `firmware/esp32-s3/boards/aywhp-esp32-s3-mini.json`
  (4 MB flash, QIO). The GPIO map and on-board buttons are not verified.
- A separate LED labelled `BAT` exists. Its wiring and software control are
  not verified.
- Development flashing is manual: hold BOOT, press RESET, then upload. Automatic
  bootloader entry over USB-JTAG was tested and failed; the `ENTER_BOOTLOADER`
  command was removed.

## Host tools and invariants

- `host-probe/` contains the BLE library (`lib.rs`), the `bthid` CLI and the
  `bthid-gui` application. The Classic-SPP probe and `ble-probe` are removed.
- The GUI runs BLE work on a worker thread. `run_request` returns errors to the
  UI and does not panic on connection failures.
- Connection setup uses event-driven discovery, not a fixed scan delay.
- Mouse moves are paced at 20 ms because BlueZ queues writes faster than the
  connection interval delivers them. The value is a practical choice, not
  derived from the connection interval.
- Known host-side issue: `bluez-async` 0.8.2 logs a Tokio worker panic while
  removing a D-Bus match during repeated reconnects. The operations still
  complete.

## Firmware invariants

- Passthrough state is protected by a mutex and has six key slots. Modifiers
  are bits `1 << (usage - 0xE0)`.
- `TEXT`, `KEY` and `COMBO` never call `Keyboard.releaseAll()`. That call sends an
  empty report and releases keys the host still holds via passthrough. These
  commands send explicit reports that merge into the passthrough snapshot.
- `TEXT` returns `ERR_FULL` before typing if no key slot is free.
- The stuck-key watchdog (`PASSTHROUGH_WATCHDOG_MS` = 5000) releases keys that
  have had no event for that long.
- The mouse and key parsers check hex digits with `isxdigit`, because
  `strtoul` accepts leading whitespace.
- `setMaxPreferred(0x12)` is set together with `setMinPreferred(0x06)`, which
  advertises a 7.5–22.5 ms preferred connection interval. This is not yet
  tested on hardware.

## BLE link

- `main` runs the link unencrypted and unauthenticated. There is no bonding,
  PIN pairing or security requirement on the GATT characteristics. Any BLE
  device in range can send commands, including keyboard input. This is accepted
  for development.
- Pairing, bonding and encryption are developed on branch `pairing-encryption`
  and are not merged. Open issue there: after a replug to a bonded host, the
  dongle never answers `LE Start Encryption`, and the host aborts with
  `le-connection-abort-by-local`. This decision is re-opened once that path
  works.
- GATT service `6E400001`: RX `6E400002` (write), TX `6E400003` (notify),
  LOG `6E400005` (read, offset). Command semantics are in `docs/protocol.md`.

## Build and test

- Firmware: `cd firmware/esp32-s3 && pio run`
- Firmware native tests (run from `firmware/esp32-s3/`):
  - `g++ -std=c++17 -Wall -Wextra -pthread test/passthrough_keys_test.cpp -o /tmp/x && /tmp/x`
  - `text_keys_test` also needs `src/text_keys.cpp`.
  - `key_commands_test` and `mouse_commands_test` follow the same pattern.
- Host: `cd host-probe && cargo fmt && cargo clippy --all-targets && cargo test --lib`
- Windows cross-check: `cargo check --target x86_64-pc-windows-gnu --bins`

Passing native and host tests do not replace USB or BLE hardware tests.

## Open issues

1. Ctrl+C/V/X are not forwarded during capture. egui-winit turns them into
   `Event::Copy`/`Cut`/`Paste` and emits no `Event::Key`, so
   `handle_capture_input` never sees them. Options: disable that translation if
   eframe allows it, or map the three events to key down/up.
2. Held keys longer than 5 s without events are released early. Planned fix: an
   unacked `KEEP` command resets the firmware timestamp, sent about once per
   second while capturing. Needs firmware, native test, host lib and GUI.
3. Keypad keys: egui 0.37 has no separate keypad `Key` variants, so keypad
   digits map to the top-row keys. Investigate with scan codes; do not add a
   wrong mapping.
4. The capture label in the GUI only mentions the mouse. It must say that mouse
   and keyboard are captured.
5. Windows passthrough, Windows capture and the watchdog are untested.
6. The connection-interval setting is untested on hardware (reconnect with a
   bond, with and without it).
7. Unacked `M:`, `KDOWN` and `KUP` writes can be lost under load. A lost `KUP` is
   released only by the watchdog. A late `M:` ACK could be read as the ACK of a
   following click; the click path does not guard against this.
8. The legacy `Keyboard_DE.h` mapping source is not in the tree. The German/US
   mapping behavior is not yet traced to it.
9. BIOS/UEFI behavior of mouse and keyboard is untested.
10. Host: the `bluez-async` D-Bus match-removal panic during repeated reconnects.

## Refactoring

Refactoring on `main` covers: legacy removal, the
passthrough desync fix, the `run_request` split, the clippy cleanup, the
host library split into `protocol` (pure types and parsers) and `connection`
(BLE connection and discovery), and the GUI split. `lib.rs` only declares
modules and re-exports. The GUI lives in `host-probe/src/bin/bthid-gui/`:
`main.rs` (entry), `app.rs` (state, input, view), `worker.rs` (BLE thread),
`mouse.rs` (move queue) and `keys.rs` (egui key to HID usage).
`hid_usage` maps `egui::Key`. It cannot move into the lib, which has no egui
dependency. It stays in the GUI layer.
Open: none.

Refactors keep behavior unchanged and are verified with the build and test
commands above.

## Maintenance rules

- This file declares the current state. Keep it free of changelogs, dates and
  quotes. History belongs in git commits.
- Update it when a decision, a verification result or an open issue changes.
- Accepted decisions with rationale go to `docs/architecture.md`. Command
  semantics go to `docs/protocol.md`.

