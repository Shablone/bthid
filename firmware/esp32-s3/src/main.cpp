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
#include "mouse_commands.h"
#include "text_keys.h"

namespace {

constexpr char SERVICE_UUID[] = "6E400001-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char RX_UUID[] = "6E400002-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char TX_UUID[] = "6E400003-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char PAIR_UUID[] = "6E400004-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr size_t MAX_TEXT_BYTES = 512;

constexpr uint32_t PAIRING_WINDOW_MS = 120000;
constexpr uint32_t PIN_MODULUS = 1000000;

USBHIDKeyboard Keyboard;
USBHIDMouse Mouse;
BLECharacteristic *txCharacteristic = nullptr;

TargetLayout targetLayout = TargetLayout::US;

volatile bool pairingActive = false;
volatile uint32_t pairingPin = 0;
uint32_t pairingUntilMs = 0;

uint32_t newPin() {
  return esp_random() % PIN_MODULUS;
}

bool hasBonds() {
  return esp_ble_get_bond_device_num() > 0;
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

bool startPairing() {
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
  bool onSecurityRequest() override { return true; }
  bool onConfirmPIN(uint32_t) override { return false; }

  void onAuthenticationComplete(esp_ble_auth_cmpl_t result) override {
    Serial.printf("auth success=%d fail_reason=0x%x bonds=%d\n", result.success,
                  result.fail_reason, esp_ble_get_bond_device_num());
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
    Serial.printf("PAIR request, bonds=%d\n", esp_ble_get_bond_device_num());
    if (hasBonds()) {
      notifyText("ERR_PAIRING_CLOSED");
      return;
    }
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
  void onConnect(BLEServer *) override {}

  void onDisconnect(BLEServer *server) override {
    Mouse.release(MOUSE_ALL);
    server->getAdvertising()->start();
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
  Serial.printf("boot, bonds=%d\n", esp_ble_get_bond_device_num());

  BLESecurity security;
  security.setAuthenticationMode(ESP_LE_AUTH_REQ_SC_MITM_BOND);
  security.setCapability(ESP_IO_CAP_OUT);
  security.setInitEncryptionKey(ESP_BLE_ENC_KEY_MASK | ESP_BLE_ID_KEY_MASK);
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

  Serial.println("bthid ESP32-S3 smoke test ready");
}

void loop() {
  if (pairingActive && static_cast<int32_t>(millis() - pairingUntilMs) >= 0) {
    stopPairing();
  }
  delay(10);
}
