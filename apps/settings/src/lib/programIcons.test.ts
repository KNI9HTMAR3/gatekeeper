import { beforeEach, expect, test, vi } from 'vitest';
import { config } from './fixtures';

const programIcon = vi.fn();
vi.mock('./api', () => ({ api: { programIcon } }));

const chrome = { command: 'C:\\Chrome\\chrome.exe', args: [] };

beforeEach(() => {
  vi.resetModules();
  programIcon.mockReset();
});

test('asks once per program, however many profiles use it', async () => {
  const { iconOf, loadIcons } = await import('./programIcons.svelte');
  programIcon.mockResolvedValue('data:x');
  const c = config({ browsers: { a: chrome, b: { ...chrome, args: ['--profile-directory=Work'] } } });
  const loading = loadIcons(c);
  expect(iconOf(chrome)).toBeUndefined();
  await loading;
  await loadIcons(c);
  expect(programIcon).toHaveBeenCalledTimes(1);
  expect(iconOf(chrome)).toBe('data:x');
});

test('web apps have icons of their own', async () => {
  const { iconOf, loadIcons } = await import('./programIcons.svelte');
  programIcon.mockImplementation((_c: string, _l: string, args: string[]) => Promise.resolve(`data:${args.length}`));
  const web = { name: 'Video', sites: [], always: false, ...chrome, args: ['--app-id=x', '--profile-directory=Work'] };
  await loadIcons(config({ browsers: { a: chrome }, apps: { web } }));
  expect(iconOf(chrome)).toBe('data:0');
  expect(iconOf(web)).toBe('data:2');
});

test('a program without an icon is known to have none', async () => {
  const { iconOf, loadIcons } = await import('./programIcons.svelte');
  programIcon.mockRejectedValue(new Error('gone'));
  await loadIcons(config({ browsers: { a: chrome } }));
  expect(iconOf(chrome)).toBeNull();
});

test('a slow program does not hold up the others', async () => {
  const { iconOf, loadIcons } = await import('./programIcons.svelte');
  const slow = { command: '\\\\gone\\share\\x.exe', args: [] };
  programIcon.mockImplementation((command: string) =>
    command === slow.command ? new Promise(() => {}) : Promise.resolve('data:x'),
  );
  void loadIcons(config({ browsers: { slow, a: chrome } }));
  await vi.waitFor(() => expect(iconOf(chrome)).toBe('data:x'));
  expect(iconOf(slow)).toBeUndefined();
});
