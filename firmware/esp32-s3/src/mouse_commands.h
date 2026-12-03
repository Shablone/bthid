#pragma once

#include <cstdint>
#include <string>

struct MouseCommand {
  enum class Kind { Move, LeftClick, RightClick } kind;
  int8_t x;
  int8_t y;
  int8_t wheel;
};

inline bool parseMouseValue(const std::string &value, size_t &pos, int8_t &result) {
  bool negative = false;
  if (pos < value.size() && value[pos] == '-') {
    negative = true;
    ++pos;
  }
  const size_t start = pos;
  int number = 0;
  while (pos < value.size() && value[pos] >= '0' && value[pos] <= '9') {
    number = number * 10 + value[pos++] - '0';
    if (number > 127) return false;
  }
  if (pos == start) return false;
  result = static_cast<int8_t>(negative ? -number : number);
  return true;
}

inline bool parseMouseCommand(const std::string &value, MouseCommand &command) {
  if (value == "CLICK:L" || value == "CLICK:R") {
    command = {value == "CLICK:L" ? MouseCommand::Kind::LeftClick : MouseCommand::Kind::RightClick, 0, 0, 0};
    return true;
  }
  if (value.compare(0, 2, "M:") != 0) return false;
  MouseCommand parsed{MouseCommand::Kind::Move, 0, 0, 0};
  size_t pos = 2;
  if (!parseMouseValue(value, pos, parsed.x) || pos >= value.size() || value[pos++] != ',' ||
      !parseMouseValue(value, pos, parsed.y) || pos >= value.size() || value[pos++] != ',' ||
      !parseMouseValue(value, pos, parsed.wheel) || pos != value.size()) return false;
  command = parsed;
  return true;
}
