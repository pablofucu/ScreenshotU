import test from 'node:test';
import assert from 'node:assert/strict';
import {
  createStickFilter,
  isRustManagedPad,
  repeatDelay,
  repeatInterval,
  STICK_SNAPBACK_MS,
} from '../src/lib/padfilter.ts';
import { makeMoved } from '../src/lib/pointer.ts';

test('isRustManagedPad detects XInput, ViGEm/Xbox WGI without "xinput", and Sony DualSense/DualShock', () => {
  assert.equal(isRustManagedPad('Xbox 360 Controller (XInput STANDARD GAMEPAD)', 'standard'), true);
  assert.equal(isRustManagedPad('Controller (Xbox 360 For Windows) (STANDARD GAMEPAD Vendor: 045e Product: 028e)', 'standard'), true);
  assert.equal(isRustManagedPad('Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)', 'standard'), true);
  assert.equal(isRustManagedPad('DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)', 'standard'), true);
  assert.equal(isRustManagedPad('Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 09cc)', 'standard'), true);
  assert.equal(isRustManagedPad('Generic Raw Pad', ''), true);
  assert.equal(isRustManagedPad('8BitDo Pro 2 (STANDARD GAMEPAD Vendor: 2dc8 Product: 6003)', 'standard'), false);
});

test('createStickFilter hysteresis prevents threshold chatter around 0.55', () => {
  const f = createStickFilter();
  // Below engage threshold (0.62) -> does not trigger
  assert.deepEqual(f.update(0, 0.56, true, 100), { up: false, down: false, left: false, right: false });
  // Crosses engage -> triggers down
  assert.deepEqual(f.update(0, 0.68, true, 116), { up: false, down: true, left: false, right: false });
  // Dips to 0.45 (still above 0.35 release) -> stays held, no chatter
  assert.deepEqual(f.update(0, 0.45, true, 132), { up: false, down: true, left: false, right: false });
  // Drops below 0.35 -> releases
  assert.deepEqual(f.update(0, 0.25, true, 148), { up: false, down: false, left: false, right: false });
});

test('createStickFilter blocks opposite-direction snapback after flick release', () => {
  const f = createStickFilter();
  // Flick right
  assert.equal(f.update(0.95, 0, true, 1000).right, true);
  // Release to center
  assert.equal(f.update(0.05, 0, true, 1016).right, false);
  // Spring rebounds hard to the left 32ms later -> blocked!
  assert.equal(f.update(-0.72, 0, true, 1048).left, false);
  // Still within cooldown -> blocked
  assert.equal(f.update(-0.70, 0, true, 1016 + STICK_SNAPBACK_MS - 5).left, false);
  // Deliberate push left after cooldown -> accepted
  assert.equal(f.update(-0.75, 0, true, 1016 + STICK_SNAPBACK_MS + 5).left, true);
});

test('createStickFilter allows immediate perpendicular move after release', () => {
  const f = createStickFilter();
  assert.equal(f.update(0.9, 0, true, 500).right, true);
  assert.equal(f.update(0, 0, true, 516).right, false);
  // Moving down immediately after releasing right is NOT snapback -> allowed
  assert.equal(f.update(0, 0.8, true, 532).down, true);
});

test('createStickFilter ignores ambiguous diagonals', () => {
  const f = createStickFilter();
  assert.deepEqual(f.update(0.75, 0.72, true, 100), { up: false, down: false, left: false, right: false });
});

test('repeat pacing is calmer in menus than in long grids', () => {
  assert.ok(repeatDelay(true) > repeatDelay(false));
  assert.ok(repeatInterval(1500, true) >= 95);
  assert.ok(repeatInterval(1500, false) < repeatInterval(1500, true));
});

test('makeMoved ignores first synthetic event and sub-4px jitter', () => {
  const moved = makeMoved();
  const ev = (clientX: number, clientY: number) => ({ clientX, clientY }) as MouseEvent;
  assert.equal(moved(ev(300, 200)), false);
  assert.equal(moved(ev(302, 201)), false);
  assert.equal(moved(ev(306, 200)), true);
  assert.equal(moved(ev(306, 200)), false);
});
