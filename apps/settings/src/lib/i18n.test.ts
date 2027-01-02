import { afterEach, describe, expect, test, vi } from 'vitest';
import { LANGUAGES } from './i18n';

/** The module as it is after the window was opened in this language. */
async function opened(language: string): Promise<typeof import('./i18n')> {
  vi.resetModules();
  const page = { documentElement: { lang: '' } };
  vi.stubGlobal('window', {});
  vi.stubGlobal('document', page);
  vi.stubGlobal('location', { search: `?lang=${language}` });
  const i18n = await import('./i18n');
  await i18n.loadTexts();
  expect(page.documentElement.lang).toBe(language in LANGUAGES ? language : 'en');
  return i18n;
}

afterEach(() => vi.unstubAllGlobals());

describe('texts', () => {
  test('are in the language of the window', async () => {
    const { t } = await opened('de');
    expect(t('Save')).toBe('Speichern');
    expect(t('Edit {0}', 'Steam')).toBe('Steam bearbeiten');
  });

  test('stay English when there is no translation', async () => {
    const { t } = await opened('de');
    expect(t('Nobody translated {0}', 'this')).toBe('Nobody translated this');
    expect((await opened('xx')).t('Save')).toBe('Save');
  });

  test('keep places that got no value, and put values in as they are', async () => {
    const { t } = await opened('en');
    expect(t('{0} and {1}', '{1}')).toBe('{1} and {1}');
  });

  test('are cut where a value goes', async () => {
    const { around } = await opened('en');
    expect(around('Links to {0} and {1}.')).toEqual([{ text: 'Links to ', at: 0 }, { text: ' and ', at: 1 }, { text: '.', at: undefined }]);
  });
});

describe('counted texts', () => {
  const counted = async (language: string, counts: number[]) => {
    const { many } = await opened(language);
    return counts.map((count) => many('{0} rule|{0} rules', count));
  };

  test('have one or two forms in most languages', async () => {
    expect(await counted('en', [0, 1, 2])).toEqual(['0 rules', '1 rule', '2 rules']);
    expect(await counted('fr', [0, 1, 2])).toEqual(['0 règle', '1 règle', '2 règles']);
    expect(await counted('ja', [1, 2])).toEqual(['ルール1件', 'ルール2件']);
  });

  test('have three forms in Polish, Russian and Ukrainian', async () => {
    expect(await counted('pl', [1, 2, 5, 22])).toEqual(['1 reguła', '2 reguły', '5 reguł', '22 reguły']);
    expect(await counted('ru', [1, 3, 11, 21])).toEqual(['1 правило', '3 правила', '11 правил', '21 правило']);
  });
});

test('sentences follow each other without a space in Japanese and Chinese', async () => {
  expect((await opened('ja')).gap()).toBe('');
  expect((await opened('zh-Hans')).gap()).toBe('');
  expect((await opened('pl')).gap()).toBe(' ');
});
