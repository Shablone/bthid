#include "../src/text_keys.h"

#include <cassert>
#include <vector>

void checkKey(const std::string &text, TargetLayout layout, uint8_t modifier,
              uint8_t usage) {
  size_t position = 0;
  HidKeys keys;
  assert(nextTextKey(text, position, layout, keys));
  assert(position == text.size());
  assert(keys.modifier == modifier && keys.key == usage);
}

int main() {
  checkKey("<", TargetLayout::DE, 0, 0x64);
  checkKey(">", TargetLayout::DE, 0xE1, 0x64);
  checkKey("|", TargetLayout::DE, 0xE6, 0x64);
  checkKey("<", TargetLayout::US, 0xE1, 0x36);
  checkKey("y", TargetLayout::DE, 0, 0x1D);
  checkKey("Z", TargetLayout::DE, 0xE1, 0x1C);
  checkKey("\xC3\xA4", TargetLayout::DE, 0, 0x34);
  checkKey("\xE2\x82\xAC", TargetLayout::DE, 0xE6, 0x08);
  for (TargetLayout layout : {TargetLayout::DE, TargetLayout::US}) {
    checkKey("\n", layout, 0, 0x28);
    checkKey("\r\n", layout, 0, 0x28);
    checkKey("\r", layout, 0, 0x28);
    std::vector<uint8_t> usages;
    assert(emitTextKeys("a\n\r\n\r\nb\n", layout,
                        [&usages](const HidKeys &key) { usages.push_back(key.key); }));
    assert((usages == std::vector<uint8_t>{0x04, 0x28, 0x28, 0x28, 0x05, 0x28}));
    usages.clear();
    assert(!emitTextKeys("a\n\xF0\x9F\x98\x80", layout,
                         [&usages](const HidKeys &key) { usages.push_back(key.key); }));
    assert(usages.empty());
  }

  assert(supportsText("ok \xC3\xA4\xE2\x82\xAC", TargetLayout::DE));
  assert(!supportsText("ok \xF0\x9F\x98\x80", TargetLayout::DE));
  assert(!supportsText("ok \xC3\xA4", TargetLayout::US));
  assert(!supportsText(std::string("ok \xE2\x82", 5), TargetLayout::DE));
  assert(!supportsText(std::string("ok \xC3", 4), TargetLayout::DE));
  assert(!supportsText(std::string("ok \0tail", 8), TargetLayout::US));
  assert(supportsText(std::string(510, 'a') + "\xC3\xA4", TargetLayout::DE));
  assert(supportsText(std::string(509, 'a') + "\xE2\x82\xAC", TargetLayout::DE));

  unsigned int emitted = 0;
  auto countKey = [&emitted](const HidKeys &) { ++emitted; };
  assert(!emitTextKeys("prefix \xF0\x9F\x98\x80", TargetLayout::DE, countKey));
  assert(emitted == 0);
  assert(emitTextKeys("a\xC3\xA4", TargetLayout::DE, countKey));
  assert(emitted == 2);

  size_t position = 0;
  HidKeys keys;
  const std::string text = "\xC3\x84" "a";
  assert(nextTextKey(text, position, TargetLayout::DE, keys));
  assert(keys.modifier == 0xE1);
  assert(nextTextKey(text, position, TargetLayout::DE, keys));
  assert(keys.modifier == 0 && keys.key == 0x04);
}
