#pragma once

#include <cctype>
#include <cstdint>
#include <cstdlib>
#include <mutex>
#include <string>

constexpr uint8_t PASSTHROUGH_FIRST_MODIFIER = 0xE0;
constexpr uint8_t PASSTHROUGH_LAST_USAGE = 0xE7;
constexpr uint8_t PASSTHROUGH_FIRST_KEY = 0x04;
constexpr size_t PASSTHROUGH_MAX_KEYS = 6;
constexpr uint32_t PASSTHROUGH_WATCHDOG_MS = 5000;

struct PassthroughCommand {
  bool down;
  uint8_t usage;
};

struct PassthroughReport {
  uint8_t modifiers;
  uint8_t keys[PASSTHROUGH_MAX_KEYS];
};

// Adds a one-shot modifier and key to a copy of the held state. A key that is already held keeps its slot.
inline bool addTransientKey(PassthroughReport &report, uint8_t modifier, uint8_t key) {
  report.modifiers |= modifier;
  if (key == 0) return true;
  for (uint8_t slot : report.keys) {
    if (slot == key) return true;
  }
  for (uint8_t &slot : report.keys) {
    if (slot == 0) {
      slot = key;
      return true;
    }
  }
  return false;
}

inline bool hasFreeKeySlot(const PassthroughReport &report) {
  for (uint8_t slot : report.keys) {
    if (slot == 0) return true;
  }
  return false;
}

// Parses "KDOWN:<hex>" or "KUP:<hex>", where <hex> is exactly two digits of a HID keyboard usage.
inline bool parsePassthroughCommand(const std::string &payload, PassthroughCommand &command) {
  bool down = false;
  size_t hexStart = 0;
  if (payload.rfind("KDOWN:", 0) == 0) {
    down = true;
    hexStart = 6;
  } else if (payload.rfind("KUP:", 0) == 0) {
    hexStart = 4;
  } else {
    return false;
  }
  if (payload.size() != hexStart + 2) return false;

  const std::string hex = payload.substr(hexStart);
  if (!std::isxdigit(static_cast<unsigned char>(hex[0])) || !std::isxdigit(static_cast<unsigned char>(hex[1]))) {
    return false;
  }
  const unsigned long usage = std::strtoul(hex.c_str(), nullptr, 16);
  if (usage < PASSTHROUGH_FIRST_KEY || usage > PASSTHROUGH_LAST_USAGE) return false;

  command = PassthroughCommand{down, static_cast<uint8_t>(usage)};
  return true;
}

// Tracks the keys the host holds down. Every change is reported through a callback while the lock is held,
// so reports from the BLE task and the watchdog in loop() cannot overtake each other.
class PassthroughKeys {
 public:
  // Returns false when all six key slots are taken; the usage is then ignored.
  template <typename Send>
  bool press(uint8_t usage, uint32_t nowMs, Send send) {
    std::lock_guard<std::mutex> lock(mutex_);
    lastEventMs_ = nowMs;
    if (isModifier(usage)) {
      modifiers_ |= modifierBit(usage);
    } else {
      for (uint8_t key : keys_) {
        if (key == usage) return true;
      }
      bool added = false;
      for (uint8_t &slot : keys_) {
        if (slot == 0) {
          slot = usage;
          added = true;
          break;
        }
      }
      if (!added) return false;
    }
    send(reportLocked());
    return true;
  }

  template <typename Send>
  void release(uint8_t usage, uint32_t nowMs, Send send) {
    std::lock_guard<std::mutex> lock(mutex_);
    lastEventMs_ = nowMs;
    if (isModifier(usage)) {
      modifiers_ &= static_cast<uint8_t>(~modifierBit(usage));
    } else {
      for (uint8_t &slot : keys_) {
        if (slot == usage) slot = 0;
      }
    }
    send(reportLocked());
  }

  template <typename Send>
  void releaseAll(Send send) {
    std::lock_guard<std::mutex> lock(mutex_);
    modifiers_ = 0;
    for (uint8_t &slot : keys_) slot = 0;
    send(reportLocked());
  }

  // Releases everything if keys are still held and no event arrived within the watchdog window.
  template <typename Send>
  bool releaseIfStale(uint32_t nowMs, Send send) {
    std::lock_guard<std::mutex> lock(mutex_);
    if (!isHeldLocked() || nowMs - lastEventMs_ < PASSTHROUGH_WATCHDOG_MS) return false;
    modifiers_ = 0;
    for (uint8_t &slot : keys_) slot = 0;
    send(reportLocked());
    return true;
  }

  // Copy of the held state, used to layer one-shot keys on top without disturbing held keys.
  PassthroughReport snapshot() {
    std::lock_guard<std::mutex> lock(mutex_);
    return reportLocked();
  }

 private:
  static bool isModifier(uint8_t usage) {
    return usage >= PASSTHROUGH_FIRST_MODIFIER && usage <= PASSTHROUGH_LAST_USAGE;
  }

  static uint8_t modifierBit(uint8_t usage) {
    return static_cast<uint8_t>(1u << (usage - PASSTHROUGH_FIRST_MODIFIER));
  }

  bool isHeldLocked() const {
    if (modifiers_ != 0) return true;
    for (uint8_t key : keys_) {
      if (key != 0) return true;
    }
    return false;
  }

  PassthroughReport reportLocked() const {
    PassthroughReport report{};
    report.modifiers = modifiers_;
    for (size_t i = 0; i < PASSTHROUGH_MAX_KEYS; ++i) {
      report.keys[i] = keys_[i];
    }
    return report;
  }

  std::mutex mutex_;
  uint8_t modifiers_ = 0;
  uint8_t keys_[PASSTHROUGH_MAX_KEYS] = {};
  uint32_t lastEventMs_ = 0;
};
