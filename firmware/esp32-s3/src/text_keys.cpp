#include "text_keys.h"

namespace {

bool deAsciiKeys(char character, HidKeys &keys) {
  if (character >= 'a' && character <= 'z') {
    return parseKeyName(std::string(1, character), TargetLayout::DE, keys.key);
  }
  if (character >= 'A' && character <= 'Z') {
    keys.modifier = 0xE1;
    return parseKeyName(std::string(1, character), TargetLayout::DE, keys.key);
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
    case '<': keys.key = 0x64; return true;
    case '=': keys.modifier = 0xE1; keys.key = 0x27; return true;
    case '>': keys.modifier = 0xE1; keys.key = 0x64; return true;
    case '?': keys.modifier = 0xE1; keys.key = 0x2D; return true;
    case '@': keys.modifier = 0xE6; keys.key = 0x14; return true;
    case '[': keys.modifier = 0xE6; keys.key = 0x25; return true;
    case '\\': keys.modifier = 0xE6; keys.key = 0x2D; return true;
    case ']': keys.modifier = 0xE6; keys.key = 0x26; return true;
    case '_': keys.modifier = 0xE1; keys.key = 0x38; return true;
    case '{': keys.modifier = 0xE6; keys.key = 0x24; return true;
    case '|': keys.modifier = 0xE6; keys.key = 0x64; return true;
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

bool deUnicodeKeys(const std::string &text, size_t &position, HidKeys &keys) {
  const size_t remaining = text.size() - position;
  const auto first = static_cast<uint8_t>(text[position]);
  if (first == 0xC3 && remaining >= 2) {
    switch (static_cast<uint8_t>(text[position + 1])) {
      case 0x84: keys.modifier = 0xE1; keys.key = 0x34; break;
      case 0x96: keys.modifier = 0xE1; keys.key = 0x33; break;
      case 0x9C: keys.modifier = 0xE1; keys.key = 0x2F; break;
      case 0xA4: keys.key = 0x34; break;
      case 0xB6: keys.key = 0x33; break;
      case 0xBC: keys.key = 0x2F; break;
      case 0x9F: keys.key = 0x2D; break;
      default: return false;
    }
    position += 2;
    return true;
  }
  if (first == 0xE2 && remaining >= 3 &&
      static_cast<uint8_t>(text[position + 1]) == 0x82 &&
      static_cast<uint8_t>(text[position + 2]) == 0xAC) {
    keys.modifier = 0xE6;
    keys.key = 0x08;
    position += 3;
    return true;
  }
  return false;
}

}  // namespace

bool nextTextKey(const std::string &text, size_t &position, TargetLayout layout,
                 HidKeys &keys) {
  if (position >= text.size()) return false;
  keys = HidKeys{};
  if (text[position] == '\r' || text[position] == '\n') {
    if (text[position++] == '\r' && position < text.size() && text[position] == '\n') {
      ++position;
    }
    keys.key = 0x28;
    return true;
  }
  if (static_cast<uint8_t>(text[position]) >= 0x80) {
    return layout == TargetLayout::DE && deUnicodeKeys(text, position, keys);
  }
  const bool supported = layout == TargetLayout::DE
                             ? deAsciiKeys(text[position], keys)
                             : usAsciiKeys(text[position], keys);
  if (supported) ++position;
  return supported;
}

bool supportsText(const std::string &text, TargetLayout layout) {
  size_t position = 0;
  HidKeys keys;
  while (position < text.size()) {
    if (!nextTextKey(text, position, layout, keys)) return false;
  }
  return true;
}
