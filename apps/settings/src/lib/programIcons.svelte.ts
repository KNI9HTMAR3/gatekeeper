import { api } from './api';
import type { Browser, Config, LinkApp } from './types';

type Program = Pick<LinkApp, 'command' | 'link' | 'args'>;

/** Only web apps differ by arguments: many profiles of a browser share one icon. */
const iconArgs = ({ args = [] }: Program) => (args.some((a) => a.startsWith('--app-id=')) ? args : []);
const keyOf = (p: Program) => [p.command ?? '', p.link ?? '', ...iconArgs(p)].join('\n');
let icons = $state.raw<Record<string, string | null>>({});
const asked = new Set<string>();

/** The program's own icon as a data URL, `null` if it has none, `undefined` until that is known. */
export const iconOf = (p: Browser | LinkApp): string | null | undefined => icons[keyOf(p)];

/** Fetch the icons these programs need that have not been asked for yet. */
export async function loadIcons({ browsers, apps }: Pick<Config, 'browsers' | 'apps'>): Promise<void> {
  const programs: Program[] = [
    ...Object.values(browsers).map((b) => ({ command: b.command })),
    ...Object.values(apps),
  ];
  // Many profiles share one program.
  const wanted = [...new Map(programs.map((p) => [keyOf(p), p])).values()].filter((p) => !asked.has(keyOf(p)));
  if (wanted.length === 0) return;
  for (const p of wanted) asked.add(keyOf(p));
  await Promise.all(
    wanted.map(async (p) => {
      // An icon is decoration: without one a plain symbol is shown.
      const icon = await api.programIcon(p.command ?? '', p.link ?? '', iconArgs(p)).catch(() => null);
      // One by one, as a program on an unreachable drive can take long.
      icons = { ...icons, [keyOf(p)]: icon };
    }),
  );
}
