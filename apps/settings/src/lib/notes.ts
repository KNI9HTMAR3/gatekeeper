/** Reads the small part of Markdown that release notes use, as plain text. */

export interface Notes {
  /** Points and paragraphs, in order. */
  text: string;
  isPoint: boolean;
}

export interface Version {
  version: string;
  /** Such as `2026-12-28`. */
  date: string;
  notes: Notes[];
}

const VERSION = /^## v?(\d+\.\d+\.\d+)(?: \((\d{4}-\d{2}-\d{2})\))?\s*$/;
const POINT = /^\s*[-*+] +/;

/** Shown as text, so links become their label and emphasis marks go. */
const plain = (text: string) =>
  text
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/(\*\*|__|`)(.+?)\1/g, '$2')
    .trim();

export function parseNotes(markdown: string): Notes[] {
  const notes = markdown.split(/\r?\n/).reduce<Notes[]>((found, line) => {
    const last = found.at(-1);
    if (POINT.test(line)) return [...found, { text: line.replace(POINT, ''), isPoint: true }];
    if (line.startsWith('#')) return [...found, { text: line.replace(/^#+\s*/, ''), isPoint: false }, { text: '', isPoint: false }];
    if (!line.trim()) return last?.text ? [...found, { text: '', isPoint: false }] : found;
    // Lines are only wrapped in the file, not on the screen.
    if (last?.text) return [...found.slice(0, -1), { ...last, text: `${last.text} ${line.trim()}` }];
    return [...found, { text: line, isPoint: false }];
  }, []);
  return notes.map((n) => ({ ...n, text: plain(n.text) })).filter((n) => n.text);
}

export function parseChangelog(markdown: string): Version[] {
  return markdown
    .split(/^(?=## )/m)
    .flatMap((part) => {
      const [title = '', ...rest] = part.split(/\r?\n/);
      const found = VERSION.exec(title);
      return found?.[1] ? [{ version: found[1], date: found[2] ?? '', notes: parseNotes(rest.join('\n')) }] : [];
    });
}
