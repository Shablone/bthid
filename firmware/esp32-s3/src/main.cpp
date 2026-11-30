#include <Arduino.h>
#include <cstdlib>
#include <BLE2902.h>
#include <BLECharacteristic.h>
#include <BLEDevice.h>
#include <BLEServer.h>
#include <BLEUtils.h>
#include <USB.h>
#include <USBHIDKeyboard.h>
#include <USBHIDMouse.h>

namespace {

constexpr char SERVICE_UUID[] = "6E400001-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char RX_UUID[] = "6E400002-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr char TX_UUID[] = "6E400003-B5A3-F393-E0A9-E50E24DCCA9E";
constexpr size_t MAX_TEXT_BYTES = 512;

USBHIDKeyboard Keyboard;
USBHIDMouse Mouse;
BLECharacteristic *txCharacteristic = nullptr;

enum class TargetLayout : uint8_t {
  US,
  DE,
};
TargetLayout targetLayout = TargetLayout::US;

struct HidKeys {
  uint8_t modifier = 0;
  uint8_t key = 0;
};

void notifyText(const char *message) {
  if (txCharacteristic != nullptr) {
    txCharacteristic->setValue(std::string(message));
    txCharacteristic->notify();
  }
}

bool parseSpecialKey(const std::string &name, uint8_t &key) {
    if (name == "ENTER") key = 0x28;
    else if (name == "ESC") key = 0x29;
    else if (name == "BACKSPACE") key = 0x2A;
    else if (name == "TAB") key = 0x2B;
    else if (name == "SPACE") key = 0x2C;
    else if (name == "DELETE") key = 0x4C;
    else if (name == "HOME") key = 0x4A;
    else if (name == "END") key = 0x4D;
    else if (name == "PAGEUP") key = 0x4B;
    else if (name == "PAGEDOWN") key = 0x4E;
    else if (name == "RIGHT") key = 0x4F;
    else if (name == "LEFT") key = 0x50;
    else if (name == "DOWN") key = 0x51;
    else if (name == "UP") key = 0x52;
    else if (name == "INSERT") key = 0x49;
    else if (name == "CAPSLOCK") key = 0x39;
    else if (name == "PRINTSCREEN") key = 0x46;
    else if (name.size() >= 2 && name[0] == 'F') {
      const std::string numberText = name.substr(1);
      char *end = nullptr;
      const long number = strtol(numberText.c_str(), &end, 10);
      if (end != numberText.c_str() && *end == '\0' && number >= 1 && number <= 24) {
        key = 0x3A + static_cast<uint8_t>(number - 1);
      } else {
        return false;
      }
    } else {
      return false;
    }
    return true;
  }

  bool parseKeyName(const std::string &name, uint8_t &key) {
    if (parseSpecialKey(name, key)) {
      return true;
    }
    if (name.size() == 1) {
      char character = name[0];
      if (character >= 'a' && character <= 'z') {
        key = 0x04 + static_cast<uint8_t>(character - 'a');
        return true;
      }
      if (character >= 'A' && character <= 'Z') {
        key = 0x04 + static_cast<uint8_t>(character - 'A');
        return true;
      }
      if (character >= '0' && character <= '9') {
        key = character == '0' ? 0x27 : 0x1E + static_cast<uint8_t>(character - '1');
        return true;
      }
    }
    return false;
  }

  uint8_t parseModifier(const std::string &name) {
    if (name == "CTRL") return 0xE0;
    if (name == "SHIFT") return 0xE1;
    if (name == "ALT") return 0xE2;
    if (name == "WIN") return 0xE3;
    if (name == "ALTGR") return 0xE6;
    return 0;
  }

  void pressRawCombo(const uint8_t modifiers, const uint8_t key) {
    if (modifiers & 0x01) Keyboard.pressRaw(0xE0);
    if (modifiers & 0x02) Keyboard.pressRaw(0xE1);
    if (modifiers & 0x04) Keyboard.pressRaw(0xE2);
    if (modifiers & 0x08) Keyboard.pressRaw(0xE3);
    if (modifiers & 0x40) Keyboard.pressRaw(0xE6);
    Keyboard.pressRaw(key);
    delay(10);
    Keyboard.releaseAll();
    delay(10);
  }

  bool sendKey(const std::string &payload) {
    if (payload.rfind("KEY:", 0) != 0) {
      notifyText("ERR_COMMAND");
      return false;
    }
    std::string name = payload.substr(4);
    uint8_t key = 0;
    if (!parseKeyName(name, key)) {
      notifyText("ERR_KEY");
      return false;
    }
    pressRawCombo(0, key);
    notifyText("ACK_KEY");
    return true;
  }

  bool sendCombo(const std::string &payload) {
    if (payload.rfind("COMBO:", 0) != 0) {
      notifyText("ERR_COMMAND");
      return false;
    }

    uint8_t modifierMask = 0;
    size_t start = 6;
    size_t plus = payload.find('+', start);
    std::string keyName;
    while (plus != std::string::npos) {
      const std::string modifierName = payload.substr(start, plus - start);
      const uint8_t modifier = parseModifier(modifierName);
      if (modifier == 0) {
        notifyText("ERR_MODIFIER");
        return false;
      }
      modifierMask |= modifier == 0xE0 ? 0x01 :
                      modifier == 0xE1 ? 0x02 :
                      modifier == 0xE2 ? 0x04 :
                      modifier == 0xE3 ? 0x08 : 0x40;
      start = plus + 1;
      plus = payload.find('+', start);
    }
    keyName = payload.substr(start);

    uint8_t key = 0;
    if (!parseKeyName(keyName, key)) {
      notifyText("ERR_KEY");
      return false;
    }

    pressRawCombo(modifierMask, key);
    notifyText("ACK_COMBO");
    return true;
  }

bool deAsciiKeys(char character, HidKeys &keys) {
  if (character >= 'a' && character <= 'z') {
    keys.key = 0x04 + static_cast<uint8_t>(character - 'a');
    return true;
  }
  if (character >= 'A' && character <= 'Z') {
    keys.modifier = 0xE1;
    keys.key = 0x04 + static_cast<uint8_t>(character - 'A');
    return true;
  }
  if (character >= '1' && character <= '9') {
    keys.key = 0x1E + static_cast<uint8_t>(character - '1');
    return true;
  }
  switch (character) {
    case ' ': keys.key = 0x2C; return true;
    case '0': keys.key = 0x27; return true;
    case '!': keys.modifier = 0xE1; keys.key = 0x1E; return true;
    case '"': keys.modifier = 0xE1; keys.key = 0x1F; return true;
    case '#': keys.key = 0x31; return true;
    case '$': keys.modifier = 0xE1; keys.key = 0x21; return true;
    case '%': keys.modifier = 0xE1; keys.key = 0x22; return true;
    case '&': keys.modifier = 0xE1; keys.key = 0x23; return true;
    case '\'': keys.modifier = 0xE1; keys.key = 0x31; return true;
    case '(': keys.modifier = 0xE1; keys.key = 0x25; return true;
    case ')': keys.modifier = 0xE1; keys.key = 0x26; return true;
    case '*': keys.modifier = 0xE1; keys.key = 0x30; return true;
    case '+': keys.key = 0x30; return true;
    case ',': keys.key = 0x36; return true;
    case '-': keys.key = 0x38; return true;
    case '.': keys.key = 0x37; return true;
    case '/': keys.modifier = 0xE1; keys.key = 0x24; return true;
    case ':': keys.modifier = 0xE1; keys.key = 0x37; return true;
    case ';': keys.modifier = 0xE1; keys.key = 0x36; return true;
    case '<': keys.key = 0x32; return true;
    case '=': keys.modifier = 0xE1; keys.key = 0x27; return true;
    case '>': keys.modifier = 0xE1; keys.key = 0x32; return true;
    case '?': keys.modifier = 0xE1; keys.key = 0x2D; return true;
    case '@': keys.modifier = 0xE6; keys.key = 0x14; return true;
    case '[': keys.modifier = 0xE6; keys.key = 0x25; return true;
    case '\\': keys.modifier = 0xE6; keys.key = 0x2D; return true;
    case ']': keys.modifier = 0xE6; keys.key = 0x26; return true;
    case '_': keys.modifier = 0xE1; keys.key = 0x38; return true;
    case '{': keys.modifier = 0xE6; keys.key = 0x24; return true;
    case '|': keys.modifier = 0xE6; keys.key = 0x32; return true;
    case '}': keys.modifier = 0xE6; keys.key = 0x27; return true;
    case '~': keys.modifier = 0xE6; keys.key = 0x30; return true;
  }
  return false;
}

bool usAsciiKeys(char character, HidKeys &keys) {
  if (character >= 'a' && character <= 'z') {
    keys.key = 0x04 + static_cast<uint8_t>(character - 'a');
    return true;
  }
  if (character >= 'A' && character <= 'Z') {
    keys.modifier = 0xE1;
    keys.key = 0x04 + static_cast<uint8_t>(character - 'A');
    return true;
  }
  if (character >= '1' && character <= '9') {
    keys.key = 0x1E + static_cast<uint8_t>(character - '1');
    return true;
  }
  switch (character) {
    case ' ': keys.key = 0x2C; return true;
    case '0': keys.key = 0x27; return true;
    case '!': keys.modifier = 0xE1; keys.key = 0x1E; return true;
    case '@': keys.modifier = 0xE1; keys.key = 0x1F; return true;
    case '#': keys.modifier = 0xE1; keys.key = 0x20; return true;
    case '$': keys.modifier = 0xE1; keys.key = 0x21; return true;
    case '%': keys.modifier = 0xE1; keys.key = 0x22; return true;
    case '^': keys.modifier = 0xE1; keys.key = 0x23; return true;
    case '&': keys.modifier = 0xE1; keys.key = 0x24; return true;
    case '*': keys.modifier = 0xE1; keys.key = 0x25; return true;
    case '(': keys.modifier = 0xE1; keys.key = 0x26; return true;
    case ')': keys.modifier = 0xE1; keys.key = 0x27; return true;
    case '-': keys.key = 0x2D; return true;
    case '_': keys.modifier = 0xE1; keys.key = 0x2D; return true;
    case '=': keys.key = 0x2E; return true;
    case '+': keys.modifier = 0xE1; keys.key = 0x2E; return true;
    case '[': keys.key = 0x2F; return true;
    case '{': keys.modifier = 0xE1; keys.key = 0x2F; return true;
    case ']': keys.key = 0x30; return true;
    case '}': keys.modifier = 0xE1; keys.key = 0x30; return true;
    case '\\': keys.key = 0x31; return true;
    case '|': keys.modifier = 0xE1; keys.key = 0x31; return true;
    case ';': keys.key = 0x33; return true;
    case ':': keys.modifier = 0xE1; keys.key = 0x33; return true;
    case '\'': keys.key = 0x34; return true;
    case '"': keys.modifier = 0xE1; keys.key = 0x34; return true;
    case '`': keys.key = 0x35; return true;
    case '~': keys.modifier = 0xE1; keys.key = 0x35; return true;
    case ',': keys.key = 0x36; return true;
    case '<': keys.modifier = 0xE1; keys.key = 0x36; return true;
    case '.': keys.key = 0x37; return true;
    case '>': keys.modifier = 0xE1; keys.key = 0x37; return true;
    case '/': keys.key = 0x38; return true;
    case '?': keys.modifier = 0xE1; keys.key = 0x38; return true;
  }
  return false;
}

bool deUnicodeKeys(const char *text, size_t &position, HidKeys &keys) {
  const uint8_t *bytes = reinterpret_cast<const uint8_t *>(text);
  if (bytes[position] == 0xC3 && position + 1 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0x84) {
    keys.modifier = 0xE1; keys.key = 0x34; position += 2; return true;
  }
  if (bytes[position] == 0xC3 && position + 1 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0x96) {
    keys.modifier = 0xE1; keys.key = 0x33; position += 2; return true;
  }
  if (bytes[position] == 0xC3 && position + 1 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0x9C) {
    keys.modifier = 0xE1; keys.key = 0x2F; position += 2; return true;
  }
  if (bytes[position] == 0xC3 && position + 1 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0xA4) {
    keys.key = 0x34; position += 2; return true;
  }
  if (bytes[position] == 0xC3 && position + 1 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0xB6) {
    keys.key = 0x33; position += 2; return true;
  }
  if (bytes[position] == 0xC3 && position + 1 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0xBC) {
    keys.key = 0x2F; position += 2; return true;
  }
  if (bytes[position] == 0xC3 && position + 1 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0x9F) {
    keys.key = 0x2D; position += 2; return true;
  }
  if (bytes[position] == 0xE2 && position + 2 < MAX_TEXT_BYTES &&
      bytes[position + 1] == 0x82 && bytes[position + 2] == 0xAC) {
    keys.modifier = 0xE6; keys.key = 0x08; position += 3; return true;
  }
  return false;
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

bool sendText(const std::string &payload) {
  if (payload.rfind("TEXT:", 0) != 0) {
    notifyText("ERR_COMMAND");
    return false;
  }

  size_t textPosition = 5;
  const size_t textLength = payload.size() - textPosition;
  if (textLength > MAX_TEXT_BYTES) {
    notifyText("ERR_LENGTH");
    return false;
  }

  Keyboard.releaseAll();
  while (textPosition < payload.size()) {
    HidKeys keys;
    bool supported = false;
    if (targetLayout == TargetLayout::DE &&
        static_cast<uint8_t>(payload[textPosition]) >= 0x80) {
      supported = deUnicodeKeys(payload.data(), textPosition, keys);
    } else if (targetLayout == TargetLayout::DE) {
      supported = deAsciiKeys(payload[textPosition], keys);
      if (supported) {
        textPosition++;
      }
    } else if (targetLayout == TargetLayout::US &&
               static_cast<uint8_t>(payload[textPosition]) < 0x80) {
      supported = usAsciiKeys(payload[textPosition], keys);
      if (supported) {
        textPosition++;
      }
    }
    if (!supported) {
      Keyboard.releaseAll();
      notifyText("ERR_CHAR");
      return false;
    }
    pressAndRelease(keys);
  }

  notifyText(targetLayout == TargetLayout::DE ? "ACK_DE" : "ACK_US");
  return true;
}

class ServerCallbacks : public BLEServerCallbacks {
  void onConnect(BLEServer *) override {}

  void onDisconnect(BLEServer *server) override {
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
      sendKey(value);
    } else if (value.rfind("COMBO:", 0) == 0) {
      sendCombo(value);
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
  delay(100);
}
