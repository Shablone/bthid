#include "../src/mouse_commands.h"

#include <cassert>

int main() {
  MouseCommand command{};
  assert(parseMouseCommand("M:-127,127,-1", command));
  assert(command.kind == MouseCommand::Kind::Move && command.x == -127 && command.y == 127 && command.wheel == -1);
  assert(parseMouseCommand("M:0,0,0", command));
  assert(parseMouseCommand("CLICK:L", command) && command.kind == MouseCommand::Kind::LeftClick);
  assert(parseMouseCommand("CLICK:R", command) && command.kind == MouseCommand::Kind::RightClick);
  for (const char *invalid : {"M:128,0,0", "M:-128,0,0", "M:,0,0", "M:--1,0,0",
                              "M:1,2,3x", "M:1,2,3,4", "M:999999999999,0,0", "CLICK:M"}) {
    assert(!parseMouseCommand(invalid, command));
  }
}
