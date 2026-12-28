/** Positions in a long list that is grouped by day, without having its rows. */
import type { HistoryDay } from './types';

export const ROW = 40;
export const HEADING = 48;
/** Empty space below the last link of each day. */
export const GAP = 32;

export interface Group extends HistoryDay {
  /** Position of its first row in the whole list. */
  first: number;
  top: number;
  height: number;
}

export function layOut(days: readonly HistoryDay[]): Group[] {
  let first = 0;
  let top = 0;
  return days.map((d) => {
    const group = { ...d, first, top, height: HEADING + d.count * ROW + GAP };
    first += d.count;
    top += group.height;
    return group;
  });
}

export const rowCount = (groups: readonly Group[]): number =>
  groups.reduce((sum, g) => sum + g.count, 0);

export const totalHeight = (groups: readonly Group[]): number =>
  groups.reduce((sum, g) => sum + g.height, 0);

export interface Slice {
  group: Group;
  /** Rows to show, as positions in the whole list. `to` is not included. */
  from: number;
  to: number;
}

/** The days, and the rows of each, that lie between two heights. */
export function slicesBetween(groups: readonly Group[], top: number, bottom: number): Slice[] {
  return groups
    .filter((g) => g.top < bottom && g.top + g.height > top)
    .map((group) => {
      const start = group.top + HEADING;
      const from = Math.max(0, Math.floor((top - start) / ROW));
      const to = Math.min(group.count, Math.max(from, Math.ceil((bottom - start) / ROW)));
      return { group, from: group.first + Math.min(from, group.count), to: group.first + to };
    });
}

/** Distance of a row from the top of the list. */
export function topOfRow(groups: readonly Group[], index: number): number {
  const group = groups.find((g) => index < g.first + g.count);
  return group ? group.top + HEADING + (index - group.first) * ROW : 0;
}
