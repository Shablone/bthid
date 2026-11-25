# Firmware smoke test

This temporary sketch targets the connected ATmega32U4 board using PlatformIO's
Arduino Leonardo profile. It initializes the USB keyboard/mouse interfaces but
does not send any keyboard or mouse reports.

The only HC-06 command implemented is the ASCII line `PING`, terminated by LF or
CRLF. It responds with `PONG`; other or overlong lines receive `ERR`. This
line-based exchange is only a hardware smoke test, not the final device
protocol.

The current provisional settings are HC-06 baud `9600` and SoftwareSerial
Arduino RX/TX pins `15`/`16`. Verify the physical wiring and voltage before
testing.

Build without uploading:

```sh
pio run
```

Uploading replaces the firmware currently installed on the board. Do not run
`pio run --target upload` until that replacement has been explicitly approved
and the correct board/port have been confirmed.
