#include <Arduino.h>
#include <Keyboard.h>
#include <Mouse.h>
#include <SoftwareSerial.h>
#include <string.h>

namespace {

constexpr uint8_t HC06_RX_PIN = 15;
constexpr uint8_t HC06_TX_PIN = 16;
constexpr unsigned long HC06_BAUD = 9600;
constexpr size_t COMMAND_CAPACITY = 16;

SoftwareSerial hc06(HC06_RX_PIN, HC06_TX_PIN);
char command[COMMAND_CAPACITY];
size_t commandLength = 0;
bool commandOverflow = false;

void resetCommand() {
  commandLength = 0;
  commandOverflow = false;
}

void processCommand() {
  if (commandOverflow) {
    hc06.println(F("ERR"));
  } else {
    command[commandLength] = '\0';
    if (strcmp(command, "PING") == 0) {
      hc06.println(F("PONG"));
    } else {
      hc06.println(F("ERR"));
    }
  }
  resetCommand();
}

void receiveByte(const char value) {
  if (value == '\r') {
    return;
  }
  if (value == '\n') {
    processCommand();
    return;
  }
  if (commandOverflow) {
    return;
  }
  if (commandLength + 1 >= COMMAND_CAPACITY) {
    commandOverflow = true;
    return;
  }
  command[commandLength++] = value;
}

}  // namespace

void setup() {
  Serial.begin(115200);
  hc06.begin(HC06_BAUD);

  Keyboard.begin();
  Mouse.begin();

  Serial.println(F("bthid firmware smoke test ready"));
}

void loop() {
  while (hc06.available() > 0) {
    receiveByte(static_cast<char>(hc06.read()));
  }
}
