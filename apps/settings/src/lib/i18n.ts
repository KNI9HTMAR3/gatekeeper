// The texts of this window in the language of the user. The English text is the
// key, so one that was not translated yet still shows up.
import { invoke } from '@tauri-apps/api/core';

/** Languages by their code, each in its own words. */
export const LANGUAGES: Record<string, string> = {
  en: 'English',
  de: 'Deutsch',
  es: 'Español',
  fr: 'Français',
  it: 'Italiano',
  nl: 'Nederlands',
  pl: 'Polski',
  'pt-BR': 'Português (Brasil)',
  tr: 'Türkçe',
  ru: 'Русский',
  uk: 'Українська',
  ja: '日本語',
  'zh-Hans': '简体中文',
};
type Texts = Record<string, string>;
type Value = string | number | null | undefined;

const files = import.meta.glob<Texts>('../../../../i18n/settings/*.json', { import: 'default' });
let language = 'en';
let texts: Texts = {};

/** Call this before anything that shows a text is loaded. */
export async function loadTexts(): Promise<void> {
  const wanted =
    '__TAURI_INTERNALS__' in window
      ? await invoke<string>('language')
      : (new URLSearchParams(location.search).get('lang') ?? 'en');
  const file = files[`../../../../i18n/settings/${wanted}.json`];
  if (file) [language, texts] = [wanted, await file()];
  document.documentElement.lang = language;
}

/** For dates and numbers: as set in Windows, unless that is another language. */
export const locale = (): string => {
  const own = navigator.language;
  const isSame = own.split('-')[0] === language.split('-')[0];
  return isSame ? own : language === 'en' ? 'en-GB' : language;
};

/** `a, b and c`, or with `or`. */
export const listed = (names: readonly string[], type: 'conjunction' | 'disjunction' = 'conjunction'): string =>
  new Intl.ListFormat(language === 'en' ? 'en-GB' : language, { type }).format(names);

const fill = (text: string, values: Value[]) =>
  text.replace(/\{(\d)\}/g, (place, at: string) => (Number(at) < values.length ? String(values[Number(at)] ?? '') : place));

/** `{0}`, `{1}` and so on are the values. */
export function t(text: string, ...values: Value[]): string {
  return fill(texts[text] ?? text, values);
}

/** The text cut at `{0}`, `{1}` and so on, for values that are not plain text. */
export function around(text: string): { text: string; /** The value that follows. */ at?: number }[] {
  const pieces = (texts[text] ?? text).split(/\{(\d)\}/);
  return pieces.flatMap((piece, i) => (i % 2 ? [] : [{ text: piece, at: i + 1 < pieces.length ? Number(pieces[i + 1]) : undefined }]));
}

/** Between two sentences, where the language has something there. */
export const gap = (): string => (/^(ja|zh)/.test(language) ? '' : ' ');

const FORMS = ['one', 'few', 'many'];
/** One of several forms, `{0} rule|{0} rules`, by what the language has for `count`. */
export function many(forms: string, count: number, ...values: Value[]): string {
  const known = (texts[forms] ?? forms).split('|');
  const at = FORMS.indexOf(new Intl.PluralRules(language).select(count));
  const form = known[at < 0 ? known.length - 1 : Math.min(at, known.length - 1)] ?? forms;
  return fill(form, [count, ...values]);
}
