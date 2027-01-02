// Checks the texts of the app in every language. The English text is the key.
// Usage: node scripts/texts.mjs [list|setup]    `list` prints the texts of each
// part as JSON. `setup` writes those of the installer to target/installer.
import { globSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const root = path.dirname(import.meta.dirname);
/** What Inno Setup brings for each. It has no Chinese. */
const LANGUAGES = {
  de: 'German', es: 'Spanish', fr: 'French', it: 'Italian', nl: 'Dutch', pl: 'Polish',
  'pt-BR': 'BrazilianPortuguese', tr: 'Turkish', ru: 'Russian', uk: 'Ukrainian', ja: 'Japanese', 'zh-Hans': '',
};
/** How many forms a counted text has, if not two. */
const FORMS = { pl: 3, ru: 3, uk: 3, ja: 1, 'zh-Hans': 1 };

const STRING = String.raw`('(?:[^'\\\n]|\\.)*'|"(?:[^"\\]|\\[^])*")`;
const unquote = (literal) =>
  literal.slice(1, -1).replace(/\\\r?\n\s*/g, '').replace(/\\n/g, '\n').replace(/\\(.)/g, '$1');
const asIs = (text) => text.trim();
const unquotePascal = (literal) => literal.slice(1, -1).replaceAll("''", "'");
const CALLS = {
  settings: [
    ['apps/settings/src/**/*.{svelte,ts}', String.raw`\b(?:t|many)\(\s*${STRING}`, unquote],
    ['apps/settings/src/**/*.svelte', String.raw`\b(?:many|t)\([^?'"]*\? ${STRING} : ${STRING}`, unquote],
    ['apps/settings/src/**/*.svelte', String.raw`<Rich text=\{${STRING}`, unquote],
    // The parts of the sentence in the editor of rules.
    ['apps/settings/src/components/RuleEditor.svelte', String.raw`\[(?:title|isBelow|isOne)? ?\??[^\n]*`, null],
  ],
  native: [['{crates/*,apps/settings/src-tauri}/src/**/*.rs', String.raw`\btr(?:_with)?\(\s*${STRING}`, unquote]],
  extension: [
    ['extension/src/*.js', String.raw`\b(?:t|many)\(${STRING}`, unquote],
    ['extension/src/*.html', String.raw`\b(?:title|aria-label)=${STRING}`, unquote],
    ['extension/src/*.html', String.raw`>([^<>]+)<`, asIs],
    ['extension/src/manifest.json', String.raw`"(?:description|default_title)": ${STRING}`, unquote],
  ],
  installer: [['installer/*.iss', String.raw`\bT\(('(?:[^']|'')*')\)`, unquotePascal]],
};
/** The same in every language. */
const NAMES = new Set(['Betterlink', 'Alt', 'language code', '&#xE8C8;']);
const SENTENCE_PART = new RegExp(String.raw`'((?:Every|Links|,|is|are|shows?|opens?) ?[^'\n]*(?: |\{0\})[^'\n]*)'`, 'g');

function textsIn(source, [, call, read]) {
  if (!read) {
    const part = source.slice(source.indexOf('const summary ='), source.indexOf('function doneBy'));
    return [...part.matchAll(SENTENCE_PART)].map(([, text]) => text);
  }
  return [...source.matchAll(new RegExp(call, 'g'))].flatMap(([, ...texts]) => texts.filter(Boolean).map(read));
}

function textsOf(part) {
  const found = new Set();
  for (const call of CALLS[part]) {
    for (const file of globSync(call[0], { cwd: root }).sort()) {
      if (/\.test\.|fixtures|[\\/]tests\.rs$/.test(file)) continue;
      const source = readFileSync(path.join(root, file), 'utf8').split('#[cfg(test)]')[0];
      for (const text of textsIn(source, call)) if (/\p{L}/u.test(text) && !NAMES.has(text)) found.add(text);
    }
  }
  return [...found];
}

const load = (part, language) => JSON.parse(readFileSync(path.join(root, 'i18n', part, `${language}.json`), 'utf8'));
const places = (text) => [...new Set(text.match(/\{\w+\}/g) ?? [])].sort().join();

function problemsOf(part, wanted, language) {
  const texts = load(part, language);
  const problems = wanted.filter((text) => !texts[text]).map((text) => `missing: ${text}`);
  for (const [text, translation] of Object.entries(texts)) {
    if (!wanted.includes(text)) problems.push(`not used: ${text}`);
    const isCounted = text.includes('|');
    const forms = translation.split('|');
    const count = isCounted ? (FORMS[language] ?? 2) : 1;
    if (forms.length !== count) problems.push(`${forms.length} forms instead of ${count}: ${text}`);
    // The form for one may leave the number out.
    if (places(forms.at(-1)) !== places(text.split('|').at(-1))) problems.push(`other values: ${text}`);
  }
  return problems.map((problem) => `${part}/${language}: ${problem}`);
}

/** Names of the languages, and for each text a message that Inno Setup knows. */
function writeSetup() {
  const texts = textsOf('installer');
  const pascal = (text) => `'${text.replaceAll("'", "''")}'`;
  const languages = Object.entries(LANGUAGES).map(([code, name]) => ({
    id: code.replace('-', ''), file: `compiler:${name ? `Languages\\${name}` : 'Default'}.isl`, texts: load('installer', code),
  }));
  const all = [{ id: 'en', file: 'compiler:Default.isl', texts: {} }, ...languages];
  const say = ({ texts: known }, text) => known[text] ?? text;
  const [welcome, about] = ['Betterlink opens each link in the right browser', 'It installs for your user only'].map((start) =>
    texts.find((text) => text.startsWith(start)),
  );
  const done = `${texts.find((text) => text.startsWith('Open it to choose'))}`;
  const lines = [
    '[Languages]',
    ...all.map(({ id, file }) => `Name: "${id}"; MessagesFile: "${file}"`),
    '[LangOptions]',
    'zhHans.LanguageName=简体中文',
    'zhHans.LanguageID=$0804',
    '[Messages]',
    ...all.flatMap((language) => [
      `${language.id}.ReadyLabel1=${say(language, welcome)}`,
      `${language.id}.ReadyLabel2b=${say(language, about)}`,
      `${language.id}.FinishedLabel=${say(language, done)}`,
    ]),
    '[CustomMessages]',
    ...all.flatMap((language) => texts.map((text, i) => `${language.id}.T${i}=${say(language, text).replaceAll('%', '%%')}`)),
  ];
  const code = [
    'function T(Text: String): String;',
    'begin',
    '  Result := Text;',
    ...texts.map((text, i) => `  if Text = ${pascal(text)} then Result := CustomMessage('T${i}');`),
    'end;',
  ];
  const folder = path.join(root, 'target', 'installer');
  mkdirSync(folder, { recursive: true });
  // Inno Setup only reads UTF-8 with this mark.
  writeFileSync(path.join(folder, 'texts.iss'), `\ufeff${lines.join('\n')}\n`);
  writeFileSync(path.join(folder, 'texts.pas'), `\ufeff${code.join('\n')}\n`);
}

function check() {
  const problems = Object.keys(CALLS).flatMap((part) => {
    const wanted = textsOf(part);
    return Object.keys(LANGUAGES).flatMap((language) => problemsOf(part, wanted, language));
  });
  console.log(problems.length ? problems.slice(0, 60).join('\n') : 'Every text is there in every language.');
  process.exitCode = problems.length ? 1 : 0;
}

if (process.argv[2] === 'list') {
  console.log(JSON.stringify(Object.fromEntries(Object.keys(CALLS).map((part) => [part, textsOf(part)])), null, 1));
} else if (process.argv[2] === 'setup') writeSetup();
else check();
