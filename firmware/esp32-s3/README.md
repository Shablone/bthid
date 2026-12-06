# ESP32-S3 BLE/HID smoke test

This firmware targets the attached ESP32-S3 Mini board:

- 4 MB embedded flash
- 2 MB embedded PSRAM
- native USB-Serial/JTAG
- BLE

The smoke test initializes native USB HID and advertises a Nordic-UART-style
BLE GATT service. It sends no keyboard or mouse reports. A BLE write containing
exactly `PING` receives `PONG` as a notification.

The smoke firmware accepts a volatile layout setting and bounded text commands:

```text
SETUS
SETDE
TEXT:<ASCII text or supported German characters>
KEY:<key>, COMBO:<keys>
M:<x>,<y>,<wheel>, CLICK:L|R
KDOWN:<usage hex>, KUP:<usage hex>, RELEASE
```

`KDOWN`/`KUP` (physical key passthrough) are unacked. `RELEASE` is acked with
`ACK_RELEASE`. A watchdog in the firmware releases held keys after 5 s without
an event. See [protocol](../../docs/protocol.md) for the full command list.

Supported German characters are `ä`, `ö`, `ü`, `Ä`, `Ö`, `Ü`, `ß` and `€`.
The firmware never sends Enter after the text. Unsupported characters return
`ERR_CHAR`. The layout is reset by the ESP32-S3 reboot and is never stored in
flash.

Build without flashing:

```sh
pio run -d firmware/esp32-s3
```

Do not upload until the board profile and native USB partition settings have
been verified.
