import { t } from './i18n';
/** The buttons below the preview of the window that the taskbar shows. */
import { allSpaces, colorOf, glyphOf } from './spaces';
import type { Config, Space, Theme } from './types';

/** As many as Windows has room for. */
export const MAX_BUTTONS = 7;
export const POWER = 'power';
const SPACE = 'space:';
const POWER_GLYPH = '\uE7E8';
/** At 100 %. */
const SIDE = 16;
const INK: Record<Theme, string> = { dark: '#08130d', light: '#ffffff' };
const GREY: Record<Theme, string> = { dark: '#b4bac4', light: '#59616e' };

export interface Look {
  id: string;
  tip: string;
  glyph: string;
  color: string;
  /** Of the glyph when it is on, on top of `color`. */
  ink: string;
  isOn: boolean;
}

export interface TaskbarButton {
  id: string;
  tip: string;
  side: number;
  /** RGBA in Base64. */
  pixels: string;
}

/** The space that a button turns on, or null if it is another button. */
export const spaceOf = (id: string): string | null => (id.startsWith(SPACE) ? id.slice(SPACE.length) : null);

/** On and off first, and then the spaces, if there is more than one. */
export function buttonsFor(config: Config, current: Space, isLight: boolean): Look[] {
  const theme = isLight ? 'light' : 'dark';
  const ink = INK[theme];
  const isOn = !config.paused;
  const power: Look = {
    id: POWER,
    tip: isOn ? t('Betterlink is on. Click to pause') : t('Betterlink is paused. Click to turn on'),
    glyph: POWER_GLYPH,
    color: isOn ? colorOf('green', theme) : GREY[theme],
    ink,
    isOn,
  };
  if (!config.spaces.length) return [power];
  const all = allSpaces(config);
  const room = MAX_BUTTONS - 1;
  const from = Math.max(0, all.findIndex((s) => s.id === current.id) - room + 1);
  const spaces = all.slice(from, from + room).map((s): Look => {
    const isCurrent = s.id === current.id;
    return { id: SPACE + s.id, tip: isCurrent ? t('{0} is on', s.name) : t('Switch to {0}', s.name), glyph: glyphOf(s.icon), color: colorOf(s.color, theme), ink, isOn: isCurrent };
  });
  return [power, ...spaces];
}

/** What is on is filled. The rest is only the glyph. */
export function draw(look: Look, scale: number): TaskbarButton {
  const side = Math.round(SIDE * scale);
  const canvas = Object.assign(document.createElement('canvas'), { width: side, height: side });
  const context = canvas.getContext('2d');
  if (!context) throw new Error(t('The taskbar buttons cannot be drawn'));
  context.fillStyle = look.color;
  if (look.isOn) {
    context.beginPath();
    context.roundRect(0, 0, side, side, side / 4);
    context.fill();
    context.fillStyle = look.ink;
  }
  const size = Math.round(side * (look.isOn ? 0.7 : 0.9));
  context.font = `${size}px 'Segoe Fluent Icons', 'Segoe MDL2 Assets'`;
  context.textAlign = 'center';
  context.textBaseline = 'middle';
  context.fillText(look.glyph, side / 2, side / 2);
  const { data } = context.getImageData(0, 0, side, side);
  return { id: look.id, tip: look.tip, side, pixels: btoa(Array.from(data, (v) => String.fromCharCode(v)).join('')) };
}
