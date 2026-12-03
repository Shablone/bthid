#pragma once

#include "key_commands.h"

struct HidKeys {
  uint8_t modifier = 0;
  uint8_t key = 0;
};

bool nextTextKey(const std::string &text, size_t &position, TargetLayout layout,
                 HidKeys &keys);
bool supportsText(const std::string &text, TargetLayout layout);

template <typename Emit>
bool emitTextKeys(const std::string &text, TargetLayout layout, Emit emit) {
  if (!supportsText(text, layout)) return false;
  size_t position = 0;
  while (position < text.size()) {
    HidKeys keys;
    if (!nextTextKey(text, position, layout, keys)) return false;
    emit(keys);
  }
  return true;
}
