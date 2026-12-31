/** A key for every program, written like `Ctrl+Alt+G`. Mirrors `gatekeeper_core::hotkey`. */

/** `keyCode` is old, but the only one that names keys the way Windows does, on every keyboard layout. */
export type Pressed = Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'shiftKey' | 'keyCode'>;

/** The keys held so far, to show while the user is still pressing. */
export const heldKeys = (e: Pressed): string[] =>
  [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift'].filter((k) => k !== false);

/** What was pressed, or null as long as no letter or digit was. */
export function hotkeyOf(e: Pressed): string | null {
  const key = String.fromCharCode(e.keyCode);
  return /^[A-Z0-9]$/.test(key) ? [...heldKeys(e), key].join('+') : null;
}

/** With fewer held keys it would mean copy, paste or a letter in other programs. */
export const isUsable = (key: string): boolean => key.split('+').length >= 3;
