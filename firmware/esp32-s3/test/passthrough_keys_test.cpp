#include "../src/passthrough_keys.h"

#include <cassert>

namespace {

PassthroughReport last{};
int sends = 0;

void capture(const PassthroughReport &report) {
  last = report;
  ++sends;
}

}  // namespace

int main() {
  PassthroughCommand command{};
  assert(parsePassthroughCommand("KDOWN:04", command));
  assert(command.down && command.usage == 0x04);
  assert(parsePassthroughCommand("KUP:e1", command));
  assert(!command.down && command.usage == 0xE1);
  assert(!parsePassthroughCommand("KDOWN:03", command));
  assert(!parsePassthroughCommand("KDOWN:E8", command));
  assert(!parsePassthroughCommand("KDOWN:4", command));
  assert(!parsePassthroughCommand("KDOWN: 4", command));
  assert(!parsePassthroughCommand("KDOWN:0x04", command));
  assert(!parsePassthroughCommand("KUP:04A", command));

  PassthroughKeys keys;
  keys.press(0xE1, 0, capture);
  keys.press(0x04, 0, capture);
  assert(last.modifiers == 0x02 && last.keys[0] == 0x04);

  keys.press(0x04, 0, capture);
  assert(last.keys[1] == 0);

  for (uint8_t usage = 0x05; usage <= 0x09; ++usage) {
    assert(keys.press(usage, 0, capture));
  }
  assert(!keys.press(0x0A, 0, capture));
  assert(last.keys[5] == 0x09);

  keys.release(0x04, 0, capture);
  assert(last.keys[0] == 0 && last.modifiers == 0x02);

  sends = 0;
  assert(!keys.releaseIfStale(PASSTHROUGH_WATCHDOG_MS - 1, capture));
  assert(keys.releaseIfStale(PASSTHROUGH_WATCHDOG_MS, capture));
  assert(sends == 1 && last.modifiers == 0 && last.keys[1] == 0);
  assert(!keys.releaseIfStale(PASSTHROUGH_WATCHDOG_MS * 2, capture));

  keys.press(0x04, 1000, capture);
  keys.releaseAll(capture);
  assert(last.modifiers == 0 && last.keys[0] == 0);

  keys.press(0x04, 0, capture);
  PassthroughReport snapshot = keys.snapshot();
  assert(snapshot.keys[0] == 0x04);

  PassthroughReport layered{0x02, {0x04, 0x05, 0, 0, 0, 0}};
  assert(addTransientKey(layered, 0x01, 0x06));
  assert(layered.modifiers == 0x03 && layered.keys[2] == 0x06);
  assert(addTransientKey(layered, 0, 0x05) && layered.keys[3] == 0);

  PassthroughReport full{0, {0x04, 0x05, 0x06, 0x07, 0x08, 0x09}};
  assert(hasFreeKeySlot(snapshot) && !hasFreeKeySlot(full));
  assert(!addTransientKey(full, 0, 0x0A));
  assert(addTransientKey(full, 0, 0x08));
  return 0;
}
