<script lang="ts">
  import { gap, t } from '../lib/i18n';
  import Rich from './Rich.svelte';
  import { onMount, untrack } from 'svelte';
  import { api } from '../lib/api';
  import type { IconName } from '../lib/icons';
  import { destinationOf, destinationProblem, duplicateOf, formatClock, labelOf, programName, withDestination } from '../lib/logic';
  import { cleanSchedule, describeSchedule, scheduleProblem, WORK_HOURS } from '../lib/schedule';
  import { allSpaces, either, numberOf, spaceNames } from '../lib/spaces';
  import { formOf, missingIn, type Mode, readSite, ruleOf, suggestApps, suggestSites, suggestTitles, toPattern } from '../lib/ruleForm';
  import { store } from '../lib/store.svelte';
  import type { HistoryRow, Rule } from '../lib/types';
  import DestinationSelect from './DestinationSelect.svelte';
  import Chip from './Chip.svelte';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import PatternFields from './PatternFields.svelte';
  import ScheduleFields from './ScheduleFields.svelte';
  import Segmented from './Segmented.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  import Suggestions from './Suggestions.svelte';
  import Toggle from './Toggle.svelte';
  let {
    rule,
    isNew,
    onclose,
    oncommit,
    onshow,
  }: { rule: Rule; isNew: boolean; onclose: () => void; oncommit: (rule: Rule) => void; onshow: (id: string) => void } = $props();

  const MODES: { value: Mode; label: string; hint: string; icon: IconName }[] = [
    { value: 'site', label: t('Website'), hint: t('Links to one site'), icon: 'browsers' },
    { value: 'app', label: t('App'), hint: t('Links you click in it'), icon: 'apps' },
    { value: 'pattern', label: t('Advanced'), hint: t('Patterns'), icon: 'rules' },
  ];
  /** Links to look through for suggestions. */
  const RECENT = 300;

  // Private copies, so that Cancel leaves the rule as it was.
  let edited = $state<Rule>(untrack(() => ({ ...rule })));
  let form = $state(untrack(() => formOf(rule)));
  let hasApp = $state(untrack(() => form.app !== ''));
  let hasTimes = $state(untrack(() => rule.schedule !== undefined));
  let schedule = $state.raw(untrack(() => rule.schedule ?? WORK_HOURS));
  let problem = $state('');
  /** One that already does the same. */
  let twin = $state.raw<Rule>();
  let recent = $state.raw<HistoryRow[]>([]);
  let open = $state.raw<string[]>([]);
  let titles = $state.raw<string[]>([]);
  let hasTitle = $state(untrack(() => form.title !== ''));

  const c = $derived(store.draft);
  const site = $derived(readSite(form.site));
  const sites = $derived(suggestSites(recent, c.rules));
  const apps = $derived(suggestApps(recent, open, c.browsers));
  const target = $derived(edited.open_app ? c.apps[edited.open_app]?.name : edited.browser in c.browsers ? labelOf(c, edited.browser) : undefined);
  const isBrowser = $derived(!edited.ask && !edited.block && !edited.open_app && edited.browser in c.browsers && !(form.mode === 'pattern' && edited.type === 'protocol'));
  const canBePrivate = $derived(isBrowser && (store.privateBrowsers?.includes(edited.browser) ?? true));
  const isPrivate = $derived(isBrowser && !!edited.private);
  const chosen = $derived(edited.spaces ?? []);
  const isReady = $derived(missingIn(form) === '' && (edited.ask || edited.block || target !== undefined));

  // Names to pick from, once the app is known.
  $effect(() => {
    const app = form.app.trim();
    titles = [];
    if (!hasTitle || !app) return;
    let isStale = false;
    void api.openTitles(app).then(
      (found) => isStale || (titles = suggestTitles(found, app)),
      () => undefined,
    );
    return () => (isStale = true);
  });

  // What was wrong may be right after any change.
  $effect(() => {
    void [Object.values(form), Object.values(edited), hasTimes, schedule];
    problem = '';
    twin = undefined;
  });

  onMount(async () => {
    // Only for suggestions, so the editor works just as well without them.
    const [rows, running] = await Promise.allSettled([api.historyPage({ search: '', space: null }, RECENT, 0), api.openApps()]);
    if (rows.status === 'fulfilled') recent = rows.value;
    if (running.status === 'fulfilled') open = running.value;
  });

  /** What was filled in so far stays, and stays in sight. */
  function choose(mode: Mode) {
    if (mode === 'pattern') edited = toPattern($state.snapshot(form), $state.snapshot(edited));
    const known = form.mode === 'pattern' ? formOf($state.snapshot(edited)) : form;
    form = known.mode === 'pattern' ? { ...form, app: mode === 'site' ? known.app : form.app, mode } : { ...known, mode };
    hasApp = form.app.trim() !== '';
  }

  function toggleSpace(id: string) {
    edited = { ...edited, spaces: chosen.includes(id) ? chosen.filter((s) => s !== id) : [...chosen, id] };
  }

  async function submit() {
    problem = missingIn(form) || (hasTimes ? scheduleProblem(schedule) : '');
    if (problem) return;
    const next = ruleOf($state.snapshot(form), { ...$state.snapshot(edited), private: isPrivate, schedule: hasTimes ? cleanSchedule(schedule) : undefined });
    await store.attempt(async () => {
      const [found] = await api.checkRules([{ ...next, enabled: true }]);
      const hasTarget = next.type === 'protocol' || next.ask || next.block || next.open_app || next.browser in c.browsers;
      problem = found?.message ?? (hasTarget ? '' : t('Choose where it opens'));
      if (!problem && (next.open_app || next.private)) problem = destinationProblem(c, next, store.privateBrowsers);
      if (problem) return;
      // Two that were there before can still be edited.
      const wasTwice = !isNew && duplicateOf(c.rules, rule) !== undefined;
      twin = wasTwice ? undefined : duplicateOf(c.rules, next);
      if (!twin) oncommit(next);
    });
  }

  /** What is wrong may be below the part that shows. */
  const reveal = (message: HTMLElement) => message.scrollIntoView({ block: 'nearest' });

  /** What the rule will do, as parts of one sentence. */
  const summary = $derived.by((): [text: string, values: (string | undefined)[]][] => {
    const [app, title] = [programName(form.app.trim()), form.title.trim()];
    const isOne = form.mode === 'app';
    const isBelow = form.isPart && !!site.path;
    const links: [string, (string | undefined)[]][] = isOne
      ? [title ? ['Every link you click in {0} in a window named {1}', [app, title]] : ['Every link you click in {0}', [app]]]
      : [isBelow ? ['Links to {0} and everything below it', [site.authority + site.path]] : ['Links to {0} and its subdomains', [site.host]]];
    if (!isOne && form.app.trim()) {
      links.push(title ? [', if you click them in {0} in a window named {1},', [app, title]] : [', if you click them in {0},', [app]]);
    }
    if (edited.block) return [...links, [isOne ? 'is blocked. You can still choose to open one.' : 'are blocked. You can still choose to open one.', []]];
    if (edited.ask) return [...links, [isOne ? 'shows the popup, so you choose each time.' : 'show the popup, so you choose each time.', []]];
    if (isPrivate) return [...links, [isOne ? 'opens in {0} in a private window.' : 'open in {0} in a private window.', [target]]];
    return [...links, [isOne ? 'opens in {0}.' : 'open in {0}.', [target]]];
  });

  function doneBy(other: Rule, number: number | string): string {
    if (other.type === 'protocol') return t('Rule {0} opens them with {1}.', number, other.protocol ?? '');
    if (other.block) return t('Rule {0} blocks them.', number);
    if (other.ask) return t('Rule {0} asks every time.', number);
    return t('Rule {0} opens them in {1}.', number, other.open_app ? (c.apps[other.open_app]?.name ?? other.open_app) : labelOf(c, other.browser));
  }
</script>

{#snippet appField(label: string)}
  <div class="grid gap-1" data-field>
    <label class="grid gap-1"><span class="font-medium">{label}</span>
      <input class="field h-10" spellcheck="false" placeholder="Slack.exe" bind:value={form.app} /></label>
    <Suggestions label={t('Pick one')} values={form.app.trim() ? [] : apps} nameOf={programName} onpick={(app) => (form = { ...form, app })} />
  </div>
  {#if hasTitle && form.app.trim()}
    <div class="grid gap-1" data-field>
      <label class="grid gap-1"><span class="font-medium">{t('Only if the window title contains')}</span>
        <input class="field h-10" spellcheck="false" placeholder={t('Name of a workspace')} bind:value={form.title} /></label>
      <Suggestions label={t('Open now')} values={form.title.trim() ? [] : titles} onpick={(title) => (form = { ...form, title })} />
      <span class="text-muted text-xs">{t('Tells windows of one app apart, such as two Slack workspaces')}</span>
    </div>
  {:else if form.app.trim()}
    <button type="button" class="text-accent justify-self-start hover:underline" onclick={() => (hasTitle = true)}>{t('Only from a certain window…')}</button>
  {/if}
{/snippet}

<Modal title={isNew ? t('Add a rule') : t('Edit rule')} {onclose} onsubmit={submit}>
  <div class="grid gap-4">
    <fieldset>
      <legend class="mb-1.5 font-medium">{t('Which links?')}</legend>
      <div class="grid grid-cols-3 gap-2">
        {#each MODES as mode (mode.value)}
          {const isChosen = $derived(form.mode === mode.value)}
          <label
            class={[
              'has-focus-visible:outline-accent grid grid-cols-[auto_1fr] items-center gap-x-2 rounded-lg border px-3 py-2 transition-colors duration-150 has-focus-visible:outline-2',
              isChosen ? 'border-accent bg-accent-soft' : 'border-line-strong hover:bg-hover',
            ]}
          >
            <input type="radio" class="sr-only" name="mode" checked={isChosen} onchange={() => choose(mode.value)} />
            <span class={['grid', isChosen ? 'text-accent' : 'text-muted']}><Icon name={mode.icon} size={16} /></span>
            <span class="font-medium">{mode.label}</span>
            <span class="text-muted col-span-2 truncate text-xs">{mode.hint}</span>
          </label>
        {/each}
      </div>
    </fieldset>

    {#if form.mode === 'site'}
      <div class="grid gap-1" data-field>
        <label class="grid gap-1"><span class="font-medium">{t('Website')}</span>
          <input class="field h-10" spellcheck="false" placeholder={t('github.com, or paste a link')} bind:value={form.site} /></label>
        <Suggestions label={t('Recent')} values={form.site.trim() ? [] : sites} onpick={(host) => (form = { ...form, site: host, isPart: false })} />
        {#if site.host && site.path}
          <div class="flex pt-1.5">
            <Segmented
              label={t('How much of the site')}
              value={form.isPart ? 'part' : 'all'}
              options={[
                { value: 'all', label: t('The whole site') },
                { value: 'part', label: t('Only this part') },
              ]}
              onchange={(value) => (form = { ...form, isPart: value === 'part' })}
            />
          </div>
        {/if}
      </div>
      {#if hasApp}
        {@render appField(t('Only when clicked in'))}
      {:else}
        <button type="button" class="text-accent justify-self-start hover:underline" onclick={() => (hasApp = true)}>{t('Only from a certain app…')}</button>
      {/if}
    {:else if form.mode === 'app'}
      {@render appField(t('App'))}
    {:else}
      <PatternFields bind:rule={edited} />
    {/if}

    {#if form.mode !== 'pattern' || edited.type !== 'protocol'}
      <div class="grid gap-1"><span class="font-medium">{t('Where should they open?')}</span>
        <DestinationSelect value={destinationOf(edited)} onchange={(value) => (edited = withDestination(edited, value))} />
        {#if edited.ask && !store.own.popup_enabled}
          <span class="text-muted text-xs">{t('The popup is turned off, so the default browser opens instead')}</span>
        {:else if edited.block}
          <span class="text-muted text-xs">{t('This cannot stop addresses you type in a browser')}</span>
        {:else if edited.open_app}
          <span class="text-muted text-xs">{t('Only for links this app can open. Others go on to the next rule.')}</span>
        {/if}
        {#if isBrowser}
          <label class={['mt-1.5 flex items-center gap-2.5 justify-self-start', !canBePrivate && !isPrivate && 'opacity-60']}>
            <input
              type="checkbox"
              class="accent-accent size-4"
              disabled={!canBePrivate && !isPrivate}
              checked={isPrivate}
              onchange={(e) => (edited = { ...edited, private: e.currentTarget.checked })}
            />
            <span class="text-muted grid"><Icon name="private" size={16} /></span>
            <span>{t('Always in a private window')}</span>
          </label>
          {#if !canBePrivate}
            <span class="text-muted text-xs">{t('Betterlink cannot open private windows in {0}', target)}</span>
          {:else if isPrivate}
            <span class="text-muted text-xs">{t('These links are left out of the history')}</span>
          {/if}
        {/if}</div>
    {/if}

    {#if c.spaces.length > 0 || chosen.length > 0}
      <div role="group" aria-label={t('In which spaces?')} class="grid gap-1.5">
        <span class="font-medium">{t('In which spaces?')}</span>
        <div class="flex flex-wrap gap-1.5">
          <Chip isOn={chosen.length === 0} onclick={() => (edited = { ...edited, spaces: [] })}>{t('All spaces')}</Chip>
          {#each allSpaces(c) as space (space.id)}
            <Chip isOn={chosen.includes(space.id)} onclick={() => toggleSpace(space.id)}><SpaceIcon icon={space.icon} size={14} /><span class="truncate">{space.name}</span></Chip>
          {/each}
        </div>
      </div>
    {/if}

    <div class="grid gap-3">
      <div class="flex items-center justify-between gap-6">
        <div>
          <p class="font-medium">{t('Only at certain times')}</p>
          <p class="text-muted text-xs">{t('At other times this rule is skipped')}</p>
        </div>
        <Toggle checked={hasTimes} label={t('Only at certain times')} onchange={(on) => (hasTimes = on)} />
      </div>
      {#if hasTimes}<ScheduleFields bind:schedule />{/if}
    </div>

    {#if form.mode !== 'pattern' && isReady && !problem && !twin}
      <p class="border-accent bg-bg rounded-r-md border-l-2 px-3 py-2" aria-live="polite">
        {#each summary as [text, values], i (i)}{i > 0 && !text.startsWith(',') ? gap() : ''}<Rich {text} {values} />{/each}
        {#if chosen.length > 0}{t('Only while {0} is on.', either(spaceNames(c, chosen)))}{/if}
        {#if hasTimes && !scheduleProblem(schedule)}{describeSchedule(schedule, formatClock)}.{/if}
      </p>
    {/if}
    {#if problem}<p class="text-danger text-xs whitespace-pre-wrap select-text" role="alert" {@attach reveal}>{problem}</p>{/if}
    {#if twin}
      {const number = $derived(numberOf(c, twin.id, [store.space.id, ...(twin.spaces ?? [])]))}
      <div class="border-danger bg-bg flex items-center gap-4 rounded-r-md border-l-2 px-3 py-2" role="alert" {@attach reveal}>
        <p class="min-w-0 flex-1"><strong class="font-semibold">{t('You already have a rule for these links.')}</strong> {doneBy(twin, number ?? '')}{twin.enabled ? '' : `${gap()}${t('It is turned off.')}`}</p>
        <button type="button" class="btn shrink-0" onclick={() => twin && onshow(twin.id)}>{t('Show it')}</button>
      </div>
    {/if}
  </div>
  {#snippet actions()}<button class="btn btn-primary">{isNew ? t('Add rule') : t('Apply')}</button>{/snippet}
</Modal>
