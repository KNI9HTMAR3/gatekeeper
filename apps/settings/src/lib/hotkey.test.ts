import { expect, test } from 'vitest';
import { heldKeys, hotkeyOf, isUsable, type Pressed } from './hotkey';

const press = (keyCode: number, held: Partial<Pressed> = {}): Pressed => ({
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  keyCode,
  ...held,
});

test('writes a key the way the core reads it', () => {
  expect(hotkeyOf(press(71, { ctrlKey: true, altKey: true }))).toBe('Ctrl+Alt+G');
  expect(hotkeyOf(press(55, { shiftKey: true, ctrlKey: true }))).toBe('Ctrl+Shift+7');
});

test('waits for a letter or digit', () => {
  const CTRL = 17;
  const F7 = 118;
  for (const code of [CTRL, F7, 0]) expect(hotkeyOf(press(code, { ctrlKey: true }))).toBeNull();
  expect(heldKeys(press(CTRL, { ctrlKey: true, shiftKey: true }))).toEqual(['Ctrl', 'Shift']);
});

test('needs two held keys', () => {
  expect(['G', 'Ctrl+C', 'Ctrl+Alt+C', 'Ctrl+Alt+Shift+C'].map(isUsable)).toEqual([false, false, true, true]);
});
