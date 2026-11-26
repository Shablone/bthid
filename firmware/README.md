# Firmware smoke test

This temporary sketch targets the connected ATmega32U4 board using PlatformIO's
Arduino Leonardo profile. It initializes the USB keyboard/mouse interfaces but
does not send any keyboard or mouse reports.

The only command implemented is the ASCII line `PING`, terminated by LF or
CRLF. It responds with `PONG`; other or overlong lines receive `ERR`. This
line-based exchange is only a hardware smoke test, not the final device
protocol.

The provisional settings are module baud `9600` and SoftwareSerial Arduino
RX/TX pins `15`/`16`. The user confirmed pin 15 connects to module TX and pin 16
to module RX. Voltage compatibility and the module's configured baud still
need verification.

## Hardware smoke-test result

On 2026-11-26, the user identified the nearby `JDY-30` serial Bluetooth module
as their HC-06 replacement. SDP exposed the Serial Port Profile on RFCOMM
channel 1. A Linux RFCOMM socket successfully sent `PING` and received `PONG`.
On a fresh connection the sketch first returned `ERR` for unsolicited
connection-time UART data, then returned `PONG` for `PING`; the incoming status
line has not yet been captured.

Build without uploading:

```sh
pio run
```

Uploading replaces the firmware currently installed on the board. Do not run
`pio run --target upload` until that replacement has been explicitly approved
and the correct board/port have been confirmed.
