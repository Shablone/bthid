# Project state

**Last updated:** 2026-12-06
**Phase:** ESP32-S3 migration, live capture and passthrough
**Implementation:** BLE text, mouse, KEY/COMBO and live capture (mouse and keyboard) are implemented on `main`. Passthrough is partly verified on hardware. Refactoring (legacy removal, desync fix) is in progress on `main`.
**Branch:** `main` is unencrypted and documented. Pairing and encryption work is on `pairing-encryption`.

## Confirmed with the user

- Target the newly purchased AYWHP ESP32-S3 Mini board.
- Use BLE as the primary controller link.
- Wi-Fi remains optional and is not required for the MVP.
- The old Leonardo/JDY-30 Classic-SPP setup is removed from the tree and kept in
  git history only.
- Build a native Rust controller for Windows and Linux.
- The legacy Windows application is confirmed by the user to work. The user
  has since built the Rust GUI on Windows; text, mouse and Windows-key input
  work with the ESP32-S3 over BLE.
- The project is licensed under GPL-3.0 (`LICENSE`).
- Required features: clipboard/text, manually selected German/US target layout,
  special keys, key combinations, and mouse input.
- The layout is volatile for the current Dongle session: sent with the first
  active BLE connection, changeable by the user, and never persisted across
  reboot.
- BIOS/UEFI input is a primary use case; the target receives USB HID.
- Deliver all required features in stages; leave the legacy projects untouched.
- Keep commits in the `bthid` repository and do not push to a remote.
- Project files may be maintained in English.
- Start mouse support with an opt-in live GUI area for relative movement,
  left/right clicks and scrolling; defer dragging and middle-click. Desktop
  and BIOS/UEFI are intended targets.

## Current ESP32-S3 hardware

The board previously appeared at `/dev/ttyACM0` as Espressif USB-JTAG/serial
debug unit (`303a:1001`).

Direct Espressif chip inspection reports:

- Chip: ESP32-S3 (QFN56), revision v0.2
- MAC: `a0:f2:62:f3:9e:9c`
- Flash: 4 MB embedded XMC flash
- PSRAM: 2 MB embedded AP_3v3 PSRAM
- Features: Wi-Fi, BLE, USB-Serial/JTAG
- Crystal: 40 MHz
- USB interface: native USB-Serial/JTAG

The ESP32-S3 PlatformIO board profile is now customized in
`firmware/esp32-s3/boards/aywhp-esp32-s3-mini.json` for 4 MB flash and the
project is configured for 2 MB external-memory naming as `qio_qspi`. The exact
GPIO pinout and on-board button pins still need board-specific verification.

The initial ESP32-S3 smoke-test firmware initialized native USB HID and BLE
GATT and answered `PING` with `PONG`; it sent no HID input.

Hardware verification on 2026-11-29:

- `lsusb` identifies the board as `Espressif Systems AYWHP ESP32-S3 Mini
  (4MB Flash, 2MB PSRAM)`, VID/PID `303a:1001`.
- Linux exposes `/dev/input/by-id/...-event-kbd` and
  `...-event-mouse`, confirming native USB keyboard and mouse enumeration.
- BLE advertising exposes `bthid-s3`.
- A Linux Bleak GATT client connected and wrote `PING` to the RX characteristic;
  the TX notification returned `PONG`.
- The smoke-test firmware sent no HID key or mouse report.
- A separate LED is labeled `BAT`. Its circuitry and whether software can
  control it have not been verified.

Automatic repeat flashing was investigated on 2026-11-30. The Arduino
`usb_persist_restart(RESTART_BOOTLOADER)` mechanism reopened `/dev/ttyACM0`,
but esptool still produced USB-JTAG write-timeout errors. The separate
`ENTER_BOOTLOADER` GATT command was removed. Development flashing remains
manual: hold BOOT, press RESET, then upload.

Hardware verification on 2026-11-30:

- The volatile-layout text HID firmware was flashed successfully.
- USB HID remained enumerated as keyboard and mouse.
- BLE advertising remained available as `bthid-s3`.
- `SETUS` returned `LAYOUT_US`; `TEXT:bthid test` returned `ACK_US`.
- `SETDE` returned `LAYOUT_DE`; `TEXT:äöüß ÄÖÜ €` returned `ACK_DE`.
- `TEXT:😀` returned `ERR_CHAR`, and the firmware did not emit an HID sequence
  for unsupported text.
- A Rust `btleplug` client found `bthid-s3`, set DE layout, sent `rust ok`,
  and received `LAYOUT_DE` then `ACK_DE`.
- The native Rust `bthid` CLI found `bthid-s3`, set DE, and sent text
  `rust bthid cli` with `ACK_DE`.
- The same CLI read a known Linux clipboard test string and sent it under US
  layout with `ACK_US`.

ACKs alone did not establish that all characters were visually correct.
The corrected KEY/COMBO firmware was uploaded and hash-verified after manually
entering the bootloader. After a manual RESET, USB keyboard and mouse devices
enumerated, and the BLE probe received `LAYOUT_US` without sending HID input.
On 2026-12-03, the user confirmed these USB/BLE tests in a Linux text editor:

- Text `alpha beta` followed by Ctrl+A selected the entire text.
- End followed by Ctrl+Shift+Left selected `beta`.
- With matching DE and US target layouts, the Y and Z keys typed `yz` and
  Ctrl+Z undid the last text input.
- F2 started renaming the selected file in the Linux file manager.

These are focused checks, not a validation of all keys, combinations,
characters, platforms, or BIOS/UEFI. Other F-keys and system combinations
remain untested. Do not send test keys until the target focus is safe.

The text-validation firmware was flashed and hash-verified on 2026-12-03.
After a manual RESET, USB HID enumerated and BLE returned `LAYOUT_DE`. In a
Linux text editor, the user confirmed:

- DE text `< > | äöü €` appeared as expected.
- DE text `probe 😀` returned `ERR_CHAR` without typing a prefix.
- US text `Yz < > | @` appeared as expected.

Other text characters, layout variants, and target systems remain unverified.

## Legacy Leonardo/JDY-30 hardware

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

An attempted read of Linux `BT_SECURITY` reported `Low` and a zero-bit key size,
but the same socket then failed to send with `NotConnected`. The value is not a
reliable measurement of negotiated link security. Subsequent repeated SPP
sessions also became intermittent; recheck after a clean device reconnect.

## Host tools

The `host-probe` crate contains the reusable BLE connection library, the `bthid`
CLI and the egui GUI. The Classic-SPP probe and the `ble-probe` binary were
removed; the `bthid` CLI replaces the probe.


The KEY/COMBO parser was checked locally with `g++ -std=c++11 -Wall -Wextra
-Werror test/key_commands_test.cpp -o /tmp/bthid-key-commands-test` followed
by running the binary from `firmware/esp32-s3/`. The firmware builds with
`pio run`. The host passed `cargo test` and `cargo check --target
x86_64-pc-windows-gnu --bins`. These checks do not replace USB/BLE tests.
The text mapping test was run from `firmware/esp32-s3/` with
`g++ -std=c++11 -Wall -Wextra -Werror -fsanitize=address,undefined
-fno-omit-frame-pointer src/text_keys.cpp test/text_keys_test.cpp -o
/tmp/bthid-text-keys-test` and then running the binary; `pio run` and
`cargo test` also passed after the text changes.

On 2026-12-03, Linux BLE latency was measured using the same library as the
GUI. Across three explicit disconnect/reconnect cycles, connection plus layout
took 5.005–5.916 s with the fixed four-second scan, then 1.111–1.985 s with
event-driven discovery. Three short text sends per connection took 0.134–0.136 s
before and 0.135 s after. These are local samples, not target USB-processing
latency or Windows results. In the actual GUI the user observed 1.1 s for a
new connection and 0.1 s for text. After closing and reopening the GUI, a
still-connected Dongle was reused in 0.2 s. With the Dongle unplugged, a
cached disconnected device timed out without leaving discovery running; it
was found again after reconnecting.

During both the baseline and updated repeated-connect measurements, the
`bluez-async` 0.8.2 dependency logged a Tokio worker panic while removing a
D-Bus match, although the test process and measured actions completed. This
needs separate investigation; it is not evidence that repeated reconnects are
fully reliable.

The first mouse implementation adds relative movement, vertical wheel and
left/right click commands plus an opt-in GUI area. The firmware builds and its
mouse parser passes native Address-/UndefinedBehaviorSanitizer tests; the host
passes `cargo test` and Windows cross-compilation. The firmware was flashed
and hash-verified on 2026-12-03. With a separate target computer, the user
reported that movement, left/right clicks and scrolling seemed to work and
latency was good. The same BlueZ D-Bus match-removal panic appeared twice.
BIOS/UEFI and Windows mouse behavior remain unverified.

The GUI now has a standalone Windows-key button, and text line breaks send
Enter (LF, CRLF and CR). Native firmware tests, the firmware build, host tests
and Windows cross-compilation passed. The firmware was flashed and
hash-verified. The user confirmed the WIN button and multiline text work as
expected on the target. A trailing line break also sends Enter; individual
line-ending variants have not been separately hardware-verified.

Mouse pacing: on Linux, BLE writes returned in about 0.2 ms, so
moves queued in BlueZ faster than the connection interval delivered them. On
Windows, writes took about 2.5 ms and acted as natural backpressure. Pacing
moves at 20 ms fixed this on Linux; the user reports both directions feel
smooth and instant. The value is a practical choice, not derived from the
connection interval, and BIOS/UEFI behavior remains untested.

## Live capture decisions (2026-12-04)

The mouse area only works while the local pointer stays inside it. The user
wants an optional capture mode like Hyper-V: right Ctrl releases capture,
mouse capture comes first, then keyboard (window-scoped, no global hook for
now), and BLE pairing/bonding must be decided before live keyboard input.
Primary development platform is Linux Mint (likely X11), with occasional
Windows tests.

Checked in the dependencies: eframe 0.37 (glow) forwards raw mouse motion as
`Event::MouseMoved`, egui offers `ViewportCommand::CursorGrab` and has
`IntlBackslash`. winit documents `Locked` as unsupported on X11, so `Confined`
plus raw motion must be tested; Wayland and Windows behavior is unverified.
Recentering the cursor is only a fallback.

Mouse capture is implemented in the GUI (`Capture mouse` button, `Confined`
grab with hidden cursor, raw deltas, sensitivity slider). Hardware test on
Linux Mint/X11 passed: the cursor stays inside the window, movement is
forwarded, right Ctrl releases capture (now AltGr, for tablets without right
Ctrl), and the sensitivity feels right.
Windows and Wayland remain untested.

## BLE security decision (2026-12-06)

`main` runs the BLE link unencrypted and unauthenticated. The firmware has no
bonding, no PIN pairing and no security parameters, and the GATT
characteristics require no encryption. Any BLE device in range can send
commands, including keyboard input. This is accepted for now as a development
step.

PIN pairing, bonding and encryption work lives on branch `pairing-encryption`
and is not merged. The open problem there: after a replug, reconnecting to a
bonded host fails with `le-connection-abort-by-local`; the dongle never answers
`LE Start Encryption`. Re-open this decision when that path works.

## Keyboard mode decision (2026-12-06)

The user chose typing mode first. The GUI text field has a "Send on Enter"
option: Enter sends the text, Shift+Enter inserts a line break. Passthrough
(physical key down/up) follows as a second mode.

## Passthrough decision (2026-12-06)

Passthrough runs only in live capture, and capture is one mode for mouse and
keyboard. AltGr releases capture and is not forwarded. The stuck-key watchdog
runs in the firmware with 5 s. Firmware (`KDOWN`/`KUP`/`RELEASE`), host lib and
GUI are implemented, commit `8dcb5e7` and earlier on `main`.

Hardware test on the target PC (2026-12-06), reported by the user:

- Passthrough works in general. Shift + Left works.
- Ctrl+C and Ctrl+V do not work (see the known issue below).

Known issues and open work (2026-12-06):

- **Ctrl+C/Ctrl+V/Ctrl+X are not forwarded.** egui-winit converts these
  shortcuts into `Event::Copy`/`Cut`/`Paste` and emits no `Event::Key`, so
  `handle_capture_input` never sees them. Options: disable the clipboard
  translation if eframe exposes it, or map the three events to Ctrl+C/X/V
  key down/up.
- **Keepalive for held keys is wanted.** A key held longer than 5 s without new
  events is released early by the firmware watchdog. Plan: an unacked `KEEP`
  command resets the firmware timestamp. The GUI sends it about once per second
  while capturing.
- **Keypad keys are wanted.** egui 0.37 has no separate keypad `Key` variants,
  so keypad digits map to the same keys as the top row. Investigate with
  physical keys or scan codes; do not add a wrong mapping.
- **Capture label is outdated.** It still says only the mouse is captured. It
  must mention the keyboard too.
- Windows passthrough and the watchdog timing are untested.

## Refactoring (2026-12-06)

The user asked for a code quality assessment first, then refactoring at full
scope, with legacy code removed. Commits on `main`, none pushed:

- `70b62eb` removes the Leonardo smoke-test firmware.
- Removes the SPP probe and the `ble-probe` binary (`bluer` and `serialport`
  dropped from `host-probe`).
- `4b25f4e` drops an unnecessary `mut` in `send_text`.
- `64d9794` sets `setMaxPreferred(0x12)`. Before, `setMinPreferred(0x12)` was
  called twice, so no maximum was set. The minimum stays at 0x06.
- `4e34b53` merges the KEY and COMBO dispatch.
- `f9fd9de` stops KEY and TEXT from calling `Keyboard.releaseAll()`. That call
  released keys the host still held via passthrough. Taps now merge into the
  passthrough snapshot, and TEXT returns `ERR_FULL` before typing if no key
  slot is free.

Still open: the GUI split, moving `hid_usage` into the lib, reworking
`run_request`, and splitting `lib.rs`. The clippy warning about items after
the test module in `bthid-gui.rs` is fixed by the GUI split.

Legacy folders outside this repo (`BluetoothKeyboard` and
`PlatformIO/BluetoothKeyboard`) are not touched. The user has said not to
delete them.

## setMaxPreferred and the encryption problem (open question)

The user asked whether `64d9794` could relate to the encryption/reconnect
problem. It changes only the advertised preferred connection interval
(7.5–22.5 ms range instead of a single minimum of 22.5 ms). It does not touch
bonding, keys or security, so it is unlikely to be the cause. It does change
the timing the host negotiates, so it has to be tested on hardware:
reconnect after a replug with the bond present, with and without the change.
Not yet tested.

## Next actions

0. Hardware-test the reconnect path with and without `setMaxPreferred`
   (`64d9794`), to see whether the connection-interval change matters.
1. Fix Ctrl+C/V forwarding in the GUI and verify the emitted HID sequence.
2. Update the capture label to say mouse and keyboard are captured.
3. Add the `KEEP` keepalive: firmware, native test, host lib, and GUI.
4. Investigate keypad keys (egui limitation) and document the result.
5. Code quality assessment, then agreed refactors (report first, no changes
   without approval).
6. Hardware-test "Send on Enter" on Windows; record Windows capture behavior.
7. Investigate the BlueZ D-Bus match-removal panic during repeated reconnects.
8. Locate/identify the legacy `Keyboard_DE.h` dependency and establish its
   German/US mapping behavior.
9. Decide the BLE pairing/bonding policy and GATT MTU/protocol framing.

## Open risks and decisions

- BLE link on `main` is unencrypted and unauthenticated (see the BLE security
  decision above). Pairing/bonding is deferred to branch `pairing-encryption`.
- BLE MTU, GATT framing, and application packaging remain open.
- Unacknowledged `M:` moves can let a late move ACK be read as the ACK of a
  following click. This has not been observed, but the click path does not
  guard against it.
- Unacknowledged `KDOWN`/`KUP` writes can be lost under load. A lost `KUP`
  is released only by the watchdog.
- KEY and TEXT no longer call `Keyboard.releaseAll()` (fixed in `f9fd9de`), so
  they keep host-held passthrough keys. Hardware-test this during capture.
- The checked workspace does not contain `Keyboard_DE.h`.

## Context maintenance rules

- Update this file when a decision changes or a validation gate passes/fails.
- Keep accepted decisions in `docs/architecture.md`.
- Update `docs/protocol.md` when command semantics or framing become decided.
- Record test commands and results with each implementation change.
- Re-open accepted decisions only when new hardware or test evidence requires
  it; otherwise use these files as the source of truth across sessions.
