#include "../src/key_commands.h"

#include <cassert>
#include <cstring>

int main() {
  KeyCommand command;
  assert(parseKeyCommand("KEY:WIN", TargetLayout::US, command) == nullptr);
  assert(command.key == 0 && command.modifiers == 0x08);
  assert(parseKeyCommand("KEY:WIN", TargetLayout::DE, command) == nullptr);
  assert(command.key == 0 && command.modifiers == 0x08);
  assert(parseKeyCommand("KEY:F1", TargetLayout::US, command) == nullptr);
  assert(command.key == 0x3A && command.modifiers == 0);
  assert(parseKeyCommand("KEY:F12", TargetLayout::US, command) == nullptr);
  assert(command.key == 0x45);
  assert(std::strcmp(parseKeyCommand("KEY:F13", TargetLayout::US, command), "ERR_KEY") == 0);
  assert(std::strcmp(parseKeyCommand("KEY:F01", TargetLayout::US, command), "ERR_KEY") == 0);
  assert(parseKeyCommand("COMBO:CTRL+ALT+DELETE", TargetLayout::DE, command) == nullptr);
  assert(command.modifiers == 0x05 && command.key == 0x4C);
  assert(parseKeyCommand("COMBO:SHIFT+ALTGR+y", TargetLayout::DE, command) == nullptr);
  assert(command.modifiers == 0x42 && command.key == 0x1D);
  assert(parseKeyCommand("KEY:Z", TargetLayout::DE, command) == nullptr);
  assert(command.key == 0x1C);
  assert(parseKeyCommand("KEY:Y", TargetLayout::US, command) == nullptr);
  assert(command.key == 0x1C);
  assert(std::strcmp(parseKeyCommand("COMBO:CTRL+CTRL+A", TargetLayout::US, command), "ERR_MODIFIER") == 0);
  assert(std::strcmp(parseKeyCommand("COMBO:CTRL++A", TargetLayout::US, command), "ERR_MODIFIER") == 0);
  assert(std::strcmp(parseKeyCommand("COMBO:CTRL+", TargetLayout::US, command), "ERR_KEY") == 0);
  assert(std::strcmp(parseKeyCommand("COMBO:A", TargetLayout::US, command), "ERR_MODIFIER") == 0);
  assert(std::strcmp(parseKeyCommand("KEY:", TargetLayout::US, command), "ERR_KEY") == 0);
}
