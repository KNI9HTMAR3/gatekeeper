import { expect, test } from 'vitest';
import { GAP, HEADING, layOut, ROW, rowCount, slicesBetween, topOfRow, totalHeight } from './timeline';

const groups = layOut([
  { day: '2026-12-27', count: 3 },
  { day: '2026-12-26', count: 100 },
  { day: '2026-12-20', count: 1 },
]);

test('days follow each other with space between them', () => {
  expect(groups.map((g) => g.first)).toEqual([0, 3, 103]);
  expect(groups[1]?.top).toBe(HEADING + 3 * ROW + GAP);
  expect(rowCount(groups)).toBe(104);
  expect(totalHeight(groups)).toBe(3 * (HEADING + GAP) + 104 * ROW);
});

test('only rows in view are picked', () => {
  const all = slicesBetween(groups, 0, totalHeight(groups));
  expect(all.map((s) => [s.from, s.to])).toEqual([[0, 3], [3, 103], [103, 104]]);
  const top = topOfRow(groups, 50);
  expect(slicesBetween(groups, top, top + 2 * ROW).map((s) => [s.from, s.to])).toEqual([[50, 52]]);
  // Only the heading of the second day is visible.
  const heading = groups[1]?.top ?? 0;
  expect(slicesBetween(groups, heading + 1, heading + 10).map((s) => s.to - s.from)).toEqual([0]);
  // Only the space below the first day is visible.
  expect(slicesBetween(groups, heading - GAP + 1, heading - 1).map((s) => s.to - s.from)).toEqual([0]);
  expect(slicesBetween([], 0, 100)).toEqual([]);
});

test('every row lies in the slice at its own height', () => {
  for (const index of [0, 2, 3, 102, 103]) {
    const top = topOfRow(groups, index);
    const [slice] = slicesBetween(groups, top, top + 1);
    expect([slice?.from, slice?.to]).toEqual([index, index + 1]);
  }
});
