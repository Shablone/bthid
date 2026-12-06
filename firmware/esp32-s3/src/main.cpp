#include <Arduino.h>
#include <BLE2902.h>
#include <BLECharacteristic.h>
#include <BLEDevice.h>
#include <BLEServer.h>
#include <BLEUtils.h>
#include <USB.h>
#include <USBHIDKeyboard.h>
#include <USBHIDMouse.h>
#include <algorithm>
#include <cstdarg>
#include <cstdlib>
#include "mouse_commands.h"
#include "passthrough_keys.h"
#include "text_keys.h"

namespace {

constexpr char SERVICE_UUID[] = "6E400001-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char RX_UUID[] = "6E400002-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char TX_UUID[] = "6E400003-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char LOG_UUID[] = "6E400005-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr size_t MAX_TEXT_BYTES = 512;
constexpr size_t LOG_CAPACITY = 4096;
constexpr size_t LOG_CHUNK_BYTES = 180;
constexpr size_t LOG_LINE_BYTES = 160;

USBHIDKeyboard Keyboard;
USBHIDMouse Mouse;
BLECharacteristic *txCharacteristic = nullptr;

// Ring buffer of recent log lines; offsets are absolute byte counts so clients can page through it.
char logRing[LOG_CAPACITY];
size_t logWritten = 0;

TargetLayout targetLayout = TargetLayout::US;
PassthroughKeys passthroughKeys;

void appendLogByte(char value) {
  logRing[logWritten % LOG_CAPACITY] = value;
  ++logWritten;
}

void logLine(const char *format, ...) {
  char line[LOG_LINE_BYTES];
  va_list args;
  va_start(args, format);
  vsnprintf(line, sizeof(line), format, args);
  va_end(args);

  Serial.println(line);
  for (const char *c = line; *c != '\0'; ++c) {
    appendLogByte(*c);
  }
  appendLogByte('\n');
}

// Returns "<start>\n" followed by up to LOG_CHUNK_BYTES bytes, where start is the absolute offset actually sent.
std::string readLog(size_t offset) {
  const size_t oldest = logWritten > LOG_CAPACITY ? logWritten - LOG_CAPACITY : 0;
  const size_t start = offset < oldest ? oldest : offset;
  std::string response = std::to_string(start) + "\n";
  if (start >= logWritten) {
    return response;
  }
  const size_t count = std::min(logWritten - start, LOG_CHUNK_BYTES);
  for (size_t i = 0; i < count; ++i) {
    response += logRing[(start + i) % LOG_CAPACITY];
  }
  return response;
}

bool startsWith(const std::string &value, const char *prefix) {
  return value.rfind(prefix, 0) == 0;
}

void notifyText(const char *message) {
  if (txCharacteristic != nullptr) {
    txCharacteristic->setValue(std::string(message));
    txCharacteristic->notify();
  }
}

void sendPassthroughReport(const PassthroughReport &state) {
  KeyReport report{};
  report.modifiers = state.modifiers;
  std::copy(state.keys, state.keys + PASSTHROUGH_MAX_KEYS, report.keys);
  Keyboard.sendReport(&report);
}

// Taps a key on top of the held passthrough keys, which stay down afterwards. Returns false when no slot is free.
bool tapKey(uint8_t modifier, uint8_t key, uint32_t holdMs) {
  PassthroughReport report = passthroughKeys.snapshot();
  if (!addTransientKey(report, modifier, key)) return false;
  sendPassthroughReport(report);
  delay(holdMs);
  sendPassthroughReport(passthroughKeys.snapshot());
  delay(holdMs);
  return true;
}

void sendKeyCommand(const std::string &payload) {
  KeyCommand command;
  if (const char *error = parseKeyCommand(payload, targetLayout, command)) {
    notifyText(error);
    return;
  }
  if (!tapKey(command.modifiers, command.key, 10)) {
    notifyText("ERR_FULL");
    return;
  }
  notifyText(startsWith(payload, "KEY:") ? "ACK_KEY" : "ACK_COMBO");
}

void sendMouseCommand(const std::string &payload) {
  MouseCommand command{};
  if (!parseMouseCommand(payload, command)) {
    notifyText("ERR_MOUSE");
    return;
  }
  if (command.kind == MouseCommand::Kind::Move) {
    Mouse.move(command.x, command.y, command.wheel);
  } else {
    const uint8_t button = command.kind == MouseCommand::Kind::LeftClick ? MOUSE_LEFT : MOUSE_RIGHT;
    Mouse.press(button);
    delay(10);
    Mouse.release(button);
  }
  notifyText("ACK_MOUSE");
}

bool sendText(const std::string &payload) {
  if (payload.rfind("TEXT:", 0) != 0) {
    notifyText("ERR_COMMAND");
    return false;
  }

  const std::string text = payload.substr(5);
  const size_t textLength = text.size();
  if (textLength > MAX_TEXT_BYTES) {
    notifyText("ERR_LENGTH");
    return false;
  }

  // Checked up front so text is never typed partially when every slot is held.
  if (!hasFreeKeySlot(passthroughKeys.snapshot())) {
    notifyText("ERR_FULL");
    return false;
  }

  const TargetLayout layout = targetLayout;
  bool full = false;
  const bool supported = emitTextKeys(text, layout, [&full](const HidKeys &keys) {
    if (!full) full = !tapKey(keys.modifier, keys.key, 5);
  });
  if (!supported) {
    notifyText("ERR_CHAR");
    return false;
  }
  if (full) {
    notifyText("ERR_FULL");
    return false;
  }

  notifyText(layout == TargetLayout::DE ? "ACK_DE" : "ACK_US");
  return true;
}

// Key events are not acknowledged; errors are still reported so the host can see them.
void handlePassthroughKey(const std::string &payload) {
  PassthroughCommand command{};
  if (!parsePassthroughCommand(payload, command)) {
    notifyText("ERR_KEY");
    return;
  }
  const uint32_t now = millis();
  if (!command.down) {
    passthroughKeys.release(command.usage, now, sendPassthroughReport);
  } else if (!passthroughKeys.press(command.usage, now, sendPassthroughReport)) {
    notifyText("ERR_FULL");
  }
}

class ServerCallbacks : public BLEServerCallbacks {
  void onConnect(BLEServer *, esp_ble_gatts_cb_param_t *param) override {
    const uint8_t *peer = param->connect.remote_bda;
    logLine("connect peer=%02X:%02X:%02X:%02X:%02X:%02X", peer[0], peer[1], peer[2], peer[3],
            peer[4], peer[5]);
  }

  void onDisconnect(BLEServer *, esp_ble_gatts_cb_param_t *param) override {
    logLine("disconnect reason=0x%02X", param->disconnect.reason);
  }

  void onDisconnect(BLEServer *server) override {
    Mouse.release(MOUSE_ALL);
    passthroughKeys.releaseAll(sendPassthroughReport);
    server->getAdvertising()->start();
  }
};

// The client writes the decimal byte offset it wants; the next read returns that chunk.
class LogCallbacks : public BLECharacteristicCallbacks {
  void onWrite(BLECharacteristic *characteristic) override {
    const std::string value = characteristic->getValue();
    const size_t offset = std::strtoul(value.c_str(), nullptr, 10);
    characteristic->setValue(readLog(offset));
  }
};

class RxCallbacks : public BLECharacteristicCallbacks {
  void onWrite(BLECharacteristic *characteristic) override {
    if (txCharacteristic == nullptr) {
      return;
    }

    const std::string value = characteristic->getValue();
    if (value == "SETDE") {
      targetLayout = TargetLayout::DE;
      notifyText("LAYOUT_DE");
    } else if (value == "SETUS") {
      targetLayout = TargetLayout::US;
      notifyText("LAYOUT_US");
    } else if (startsWith(value, "TEXT:")) {
      sendText(value);
    } else if (startsWith(value, "KEY:") || startsWith(value, "COMBO:")) {
      sendKeyCommand(value);
    } else if (startsWith(value, "M:") || startsWith(value, "CLICK:")) {
      sendMouseCommand(value);
    } else if (startsWith(value, "KDOWN:") || startsWith(value, "KUP:")) {
      handlePassthroughKey(value);
    } else if (value == "RELEASE") {
      passthroughKeys.releaseAll(sendPassthroughReport);
      notifyText("ACK_RELEASE");
    } else if (value == "PING") {
      txCharacteristic->setValue(std::string("PONG"));
      txCharacteristic->notify();
    }
  }
};

}  // namespace

void setup() {
  Serial.begin(115200);

  Keyboard.begin();
  Mouse.begin();
  USB.begin();

  BLEDevice::init("bthid-s3");
  BLEServer *server = BLEDevice::createServer();
  server->setCallbacks(new ServerCallbacks());

  BLEService *service = server->createService(SERVICE_UUID);

  BLECharacteristic *rxCharacteristic = service->createCharacteristic(
      RX_UUID,
      BLECharacteristic::PROPERTY_WRITE | BLECharacteristic::PROPERTY_WRITE_NR);
  rxCharacteristic->setCallbacks(new RxCallbacks());

  BLECharacteristic *logCharacteristic = service->createCharacteristic(
      LOG_UUID, BLECharacteristic::PROPERTY_READ | BLECharacteristic::PROPERTY_WRITE);
  logCharacteristic->setCallbacks(new LogCallbacks());

  txCharacteristic = service->createCharacteristic(
      TX_UUID, BLECharacteristic::PROPERTY_NOTIFY);
  txCharacteristic->addDescriptor(new BLE2902());

  service->start();

  BLEAdvertising *advertising = BLEDevice::getAdvertising();
  advertising->addServiceUUID(SERVICE_UUID);
  advertising->setScanResponse(true);
  advertising->setMinPreferred(0x06);
  advertising->setMaxPreferred(0x12);
  advertising->start();

  logLine("boot");
  Serial.println("bthid ESP32-S3 ready");
}

void loop() {
  if (passthroughKeys.releaseIfStale(millis(), sendPassthroughReport)) {
    logLine("passthrough watchdog released keys");
  }
  delay(100);
}
