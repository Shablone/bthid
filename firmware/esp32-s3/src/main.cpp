#include <Arduino.h>
#include <BLE2902.h>
#include <BLECharacteristic.h>
#include <BLEDevice.h>
#include <BLESecurity.h>
#include <BLEServer.h>
#include <BLEUtils.h>
#include <USB.h>
#include <USBHIDKeyboard.h>
#include <USBHIDMouse.h>
#include <esp_random.h>
#include <algorithm>
#include <cstdarg>
#include <cstdlib>
#include <cstring>
#include <vector>
#include "mouse_commands.h"
#include "text_keys.h"

namespace {

constexpr char SERVICE_UUID[] = "6E400001-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char RX_UUID[] = "6E400002-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char TX_UUID[] = "6E400003-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char PAIR_UUID[] = "6E400004-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char LOG_UUID[] = "6E400005-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr size_t MAX_TEXT_BYTES = 512;
constexpr size_t LOG_CAPACITY = 4096;
constexpr size_t LOG_CHUNK_BYTES = 180;
constexpr size_t LOG_LINE_BYTES = 160;

constexpr uint32_t PAIRING_WINDOW_MS = 120000;
constexpr uint32_t PIN_MODULUS = 1000000;

USBHIDKeyboard Keyboard;
USBHIDMouse Mouse;
BLECharacteristic *txCharacteristic = nullptr;
BLECharacteristic *logCharacteristic = nullptr;

// Ring buffer of recent log lines; offsets are absolute byte counts so clients can page through it.
char logRing[LOG_CAPACITY];
size_t logWritten = 0;

TargetLayout targetLayout = TargetLayout::US;

volatile bool pairingActive = false;
volatile uint32_t pairingPin = 0;
uint32_t pairingUntilMs = 0;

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
  response.reserve(response.size() + count);
  for (size_t i = 0; i < count; ++i) {
    response += logRing[(start + i) % LOG_CAPACITY];
  }
  return response;
}

uint32_t newPin() {
  return esp_random() % PIN_MODULUS;
}

bool setStaticPasskey(uint32_t pin) {
  const esp_err_t error = esp_ble_gap_set_security_param(
      ESP_BLE_SM_SET_STATIC_PASSKEY, &pin, sizeof(pin));
  if (error != ESP_OK) {
    Serial.printf("set static passkey failed: 0x%x\n", error);
    return false;
  }
  return true;
}

void stopPairing() {
  pairingActive = false;
  pairingPin = 0;
  setStaticPasskey(newPin());
}

// A new pairing replaces the host's keys, so stale bonds on the dongle would only break reconnects.
void clearBonds() {
  int count = esp_ble_get_bond_device_num();
  if (count <= 0) {
    return;
  }
  std::vector<esp_ble_bond_dev_t> devices(count);
  if (esp_ble_get_bond_device_list(&count, devices.data()) != ESP_OK) {
    return;
  }
  for (int i = 0; i < count; i++) {
    esp_ble_remove_bond_device(devices[i].bd_addr);
  }
  logLine("bonds cleared count=%d", count);
}

bool startPairing() {
  clearBonds();
  pairingPin = newPin();
  if (!setStaticPasskey(pairingPin)) {
    pairingPin = 0;
    return false;
  }
  pairingUntilMs = millis() + PAIRING_WINDOW_MS;
  pairingActive = true;
  return true;
}

void notifyText(const char *message) {
  if (txCharacteristic != nullptr) {
    txCharacteristic->setValue(std::string(message));
    txCharacteristic->notify();
  }
}

void sendKeyCommand(const std::string &payload) {
  KeyCommand command;
  if (const char *error = parseKeyCommand(payload, targetLayout, command)) {
    notifyText(error);
    return;
  }
  KeyReport report{};
  report.modifiers = command.modifiers;
  report.keys[0] = command.key;
  Keyboard.sendReport(&report);
  delay(10);
  Keyboard.releaseAll();
  delay(10);
  notifyText(payload.compare(0, 4, "KEY:") == 0 ? "ACK_KEY" : "ACK_COMBO");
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

void pressAndRelease(const HidKeys &keys) {
  if (keys.modifier != 0) {
    Keyboard.pressRaw(keys.modifier);
  }
  Keyboard.pressRaw(keys.key);
  delay(5);
  Keyboard.releaseRaw(keys.key);
  if (keys.modifier != 0) {
    Keyboard.releaseRaw(keys.modifier);
  }
  delay(5);
}

bool sendPairingPin(uint32_t pin) {
  char digits[7];
  snprintf(digits, sizeof(digits), "%06lu", static_cast<unsigned long>(pin));
  Keyboard.releaseAll();
  if (!emitTextKeys(digits, TargetLayout::US, pressAndRelease)) {
    Keyboard.releaseAll();
    return false;
  }
  return true;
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

  const TargetLayout layout = targetLayout;
  Keyboard.releaseAll();
  if (!emitTextKeys(text, layout, pressAndRelease)) {
    Keyboard.releaseAll();
    notifyText("ERR_CHAR");
    return false;
  }

  notifyText(layout == TargetLayout::DE ? "ACK_DE" : "ACK_US");
  return true;
}

class SecurityCallbacks : public BLESecurityCallbacks {
  uint32_t onPassKeyRequest() override { return pairingPin; }
  void onPassKeyNotify(uint32_t) override {}
  bool onSecurityRequest() override {
    logLine("security request bonds=%u", static_cast<unsigned>(esp_ble_get_bond_device_num()));
    return true;
  }
  bool onConfirmPIN(uint32_t) override { return false; }

  void onAuthenticationComplete(esp_ble_auth_cmpl_t result) override {
    logLine("auth success=%d reason=0x%02X", result.success, result.fail_reason);
    if (result.success) {
      stopPairing();
    }
  }
};

class PairCallbacks : public BLECharacteristicCallbacks {
  void onWrite(BLECharacteristic *characteristic) override {
    if (characteristic->getValue() != "PAIR") {
      notifyText("ERR_COMMAND");
      return;
    }
    logLine("pair requested bonds=%u", static_cast<unsigned>(esp_ble_get_bond_device_num()));
    if (!startPairing()) {
      notifyText("ERR_PIN_CONFIG");
      return;
    }
    if (!sendPairingPin(pairingPin)) {
      stopPairing();
      notifyText("ERR_PIN_OUTPUT");
      return;
    }
    notifyText("PIN_SENT");
  }
};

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
    server->getAdvertising()->start();
  }
};

class LogCallbacks : public BLECharacteristicCallbacks {
  // The client writes the decimal byte offset it wants; the next read returns that chunk.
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
    } else if (value.rfind("TEXT:", 0) == 0) {
      sendText(value);
    } else if (value.rfind("KEY:", 0) == 0) {
      sendKeyCommand(value);
    } else if (value.rfind("COMBO:", 0) == 0) {
      sendKeyCommand(value);
    } else if (value.rfind("M:", 0) == 0 || value.rfind("CLICK:", 0) == 0) {
      sendMouseCommand(value);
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

  BLESecurity security;
  security.setAuthenticationMode(ESP_LE_AUTH_REQ_SC_MITM_BOND);
  security.setCapability(ESP_IO_CAP_OUT);
  security.setInitEncryptionKey(ESP_BLE_ENC_KEY_MASK | ESP_BLE_ID_KEY_MASK);
  security.setRespEncryptionKey(ESP_BLE_ENC_KEY_MASK | ESP_BLE_ID_KEY_MASK);
  security.setKeySize();
  setStaticPasskey(newPin());
  BLEDevice::setSecurityCallbacks(new SecurityCallbacks());

  BLEServer *server = BLEDevice::createServer();
  server->setCallbacks(new ServerCallbacks());

  BLEService *service = server->createService(SERVICE_UUID);

  BLECharacteristic *rxCharacteristic = service->createCharacteristic(
      RX_UUID,
      BLECharacteristic::PROPERTY_WRITE | BLECharacteristic::PROPERTY_WRITE_NR);
  rxCharacteristic->setAccessPermissions(ESP_GATT_PERM_WRITE_ENC_MITM);
  rxCharacteristic->setCallbacks(new RxCallbacks());

  BLECharacteristic *pairCharacteristic = service->createCharacteristic(
      PAIR_UUID, BLECharacteristic::PROPERTY_WRITE);
  pairCharacteristic->setCallbacks(new PairCallbacks());

  logCharacteristic = service->createCharacteristic(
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
  advertising->setMinPreferred(0x12);
  advertising->start();

  logLine("boot bonds=%u", static_cast<unsigned>(esp_ble_get_bond_device_num()));
  Serial.println("bthid ESP32-S3 smoke test ready");
}

void loop() {
  if (pairingActive && static_cast<int32_t>(millis() - pairingUntilMs) >= 0) {
    stopPairing();
  }
  delay(10);
}
