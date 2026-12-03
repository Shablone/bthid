#pragma once

#include <cstdint>
#include <string>

enum class TargetLayout : uint8_t { US, DE };

struct KeyCommand {
  uint8_t modifiers = 0;
  uint8_t key = 0;
};

inline bool parseKeyName(const std::string &name, TargetLayout layout, uint8_t &key) {
  if (name == "ENTER") key = 0x28;
  else if (name == "ESC") key = 0x29;
  else if (name == "BACKSPACE") key = 0x2A;
  else if (name == "TAB") key = 0x2B;
  else if (name == "SPACE") key = 0x2C;
  else if (name == "CAPSLOCK") key = 0x39;
  else if (name == "PRINTSCREEN") key = 0x46;
  else if (name == "INSERT") key = 0x49;
  else if (name == "HOME") key = 0x4A;
  else if (name == "PAGEUP") key = 0x4B;
  else if (name == "DELETE") key = 0x4C;
  else if (name == "END") key = 0x4D;
  else if (name == "PAGEDOWN") key = 0x4E;
  else if (name == "RIGHT") key = 0x4F;
  else if (name == "LEFT") key = 0x50;
  else if (name == "DOWN") key = 0x51;
  else if (name == "UP") key = 0x52;
  else if (name.size() >= 2 && name[0] == 'F') {
    if (name == "F10") key = 0x43;
    else if (name == "F11") key = 0x44;
    else if (name == "F12") key = 0x45;
    else if (name.size() == 2 && name[1] >= '1' && name[1] <= '9')
      key = 0x3A + static_cast<uint8_t>(name[1] - '1');
    else return false;
  } else if (name.size() == 1) {
    char character = name[0];
    if (character >= 'a' && character <= 'z') character -= 'a' - 'A';
    if (character >= 'A' && character <= 'Z') {
      if (layout == TargetLayout::DE && character == 'Y') character = 'Z';
      else if (layout == TargetLayout::DE && character == 'Z') character = 'Y';
      key = 0x04 + static_cast<uint8_t>(character - 'A');
    } else if (character >= '0' && character <= '9') {
      key = character == '0' ? 0x27 : 0x1E + static_cast<uint8_t>(character - '1');
    } else return false;
  } else return false;
  return true;
}

inline uint8_t modifierMask(const std::string &name) {
  if (name == "CTRL") return 0x01;
  if (name == "SHIFT") return 0x02;
  if (name == "ALT") return 0x04;
  if (name == "WIN") return 0x08;
  if (name == "ALTGR") return 0x40;
  return 0;
}

inline const char *parseKeyCommand(const std::string &payload, TargetLayout layout,
                                   KeyCommand &command) {
  command = KeyCommand{};
  if (payload.compare(0, 4, "KEY:") == 0) {
    if (payload == "KEY:WIN") {
      command.modifiers = modifierMask("WIN");
      return nullptr;
    }
    return parseKeyName(payload.substr(4), layout, command.key) ? nullptr : "ERR_KEY";
  }
  if (payload.compare(0, 6, "COMBO:") != 0) return "ERR_COMMAND";
  size_t start = 6;
  size_t plus = payload.find('+', start);
  if (plus == std::string::npos) return "ERR_MODIFIER";
  while (plus != std::string::npos) {
    const uint8_t modifier = modifierMask(payload.substr(start, plus - start));
    if (modifier == 0 || (command.modifiers & modifier) != 0) return "ERR_MODIFIER";
    command.modifiers |= modifier;
    start = plus + 1;
    plus = payload.find('+', start);
  }
  return parseKeyName(payload.substr(start), layout, command.key) ? nullptr : "ERR_KEY";
}
