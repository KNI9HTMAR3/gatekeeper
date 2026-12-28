import { expect, test } from 'vitest';
import changelog from '../../../../CHANGELOG.md?raw';
import { version } from '../../package.json';
import { parseChangelog, parseNotes } from './notes';

test('joins wrapped lines and separates points from paragraphs', () => {
  const notes = parseNotes('Hello\r\nthere\r\n\r\n### New\r\n- One\r\n  more\r\n* Two\r\n\r\nBye');
  expect(notes).toEqual([
    { text: 'Hello there', isPoint: false },
    { text: 'New', isPoint: false },
    { text: 'One more', isPoint: true },
    { text: 'Two', isPoint: true },
    { text: 'Bye', isPoint: false },
  ]);
});

test('shows Markdown as plain text', () => {
  const [note] = parseNotes('- **Bold**, `code` and [a link](https://x.test) with <b>tags</b>');
  expect(note?.text).toBe('Bold, code and a link with <b>tags</b>');
});

test('finds versions and ignores what comes before them', () => {
  const found = parseChangelog('# Title\n\n- not a version\n\n## 1.2.0 (2026-01-02)\n\n- A\n\n## v1.1.0\n- B\n');
  expect(found.map((v) => [v.version, v.date, v.notes.length])).toEqual([
    ['1.2.0', '2026-01-02', 1],
    ['1.1.0', '', 1],
  ]);
});

test('the changelog starts with this version', () => {
  const versions = parseChangelog(changelog);
  expect(versions[0]?.version).toBe(version);
  expect(versions.every((v) => v.date && v.notes.length > 0)).toBe(true);
});
