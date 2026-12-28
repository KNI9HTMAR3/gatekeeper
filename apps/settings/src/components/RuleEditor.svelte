<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api } from '../lib/api';
  import type { IconName } from '../lib/icons';
  import { destinationOf, destinationProblem, labelOf, programName, withDestination } from '../lib/logic';
  import { formOf, missingIn, type Mode, readSite, ruleOf, suggestApps, suggestSites, toPattern } from '../lib/ruleForm';
  import { store } from '../lib/store.svelte';
  import type { HistoryRow, Rule } from '../lib/types';
  import DestinationSelect from './DestinationSelect.svelte';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import PatternFields from './PatternFields.svelte';
  import Segmented from './Segmented.svelte';
  import Suggestions from './Suggestions.svelte';
  let {
    rule,
    isNew,
    onclose,
    oncommit,
  }: { rule: Rule; isNew: boolean; onclose: () => void; oncommit: (rule: Rule) => void } = $props();

  const MODES: { value: Mode; label: string; hint: string; icon: IconName }[] = [
    { value: 'site', label: 'Website', hint: 'Links to one site', icon: 'browsers' },
    { value: 'app', label: 'App', hint: 'Links you click in it', icon: 'apps' },
    { value: 'pattern', label: 'Advanced', hint: 'Patterns', icon: 'rules' },
  ];
  /** Links to look through for suggestions. */
  const RECENT = 300;

  // Private copies, so that Cancel leaves the rule as it was.
  let edited = $state<Rule>(untrack(() => ({ ...rule })));
  let form = $state(untrack(() => formOf(rule)));
  let hasApp = $state(untrack(() => form.app !== ''));
  let problem = $state('');
  let recent = $state.raw<HistoryRow[]>([]);
  let open = $state.raw<string[]>([]);

  const c = $derived(store.draft);
  const site = $derived(readSite(form.site));
  const sites = $derived(suggestSites(recent, c.rules));
  const apps = $derived(suggestApps(recent, open, c.browsers));
  const target = $derived(edited.open_app ? c.apps[edited.open_app]?.name : edited.browser in c.browsers ? labelOf(c, edited.browser) : undefined);
  const isReady = $derived(missingIn(form) === '' && (edited.ask || target !== undefined));

  // What was wrong may be right after any change.
  $effect(() => {
    void [Object.values(form), Object.values(edited)];
    problem = '';
  });

  onMount(async () => {
    // Only for suggestions, so the editor works just as well without them.
    const [rows, running] = await Promise.allSettled([api.historyPage('', RECENT, 0), api.openApps()]);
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

  async function submit() {
    problem = missingIn(form);
    if (problem) return;
    const next = ruleOf($state.snapshot(form), $state.snapshot(edited));
    await store.attempt(async () => {
      const [found] = await api.checkRules([{ ...next, enabled: true }]);
      const hasTarget = next.type === 'protocol' || next.ask || next.open_app || next.browser in c.browsers;
      problem = found?.message ?? (hasTarget ? '' : 'Choose where it opens');
      if (!problem && next.open_app) problem = destinationProblem(c, next);
      if (!problem) oncommit(next);
    });
  }
</script>

{#snippet appField(label: string)}
  <div class="grid gap-1" data-field>
    <label class="grid gap-1"><span class="font-medium">{label}</span>
      <input class="field h-10" spellcheck="false" placeholder="Slack.exe" bind:value={form.app} /></label>
    <Suggestions label="Pick one" values={form.app.trim() ? [] : apps} nameOf={programName} onpick={(app) => (form = { ...form, app })} />
  </div>
{/snippet}

<Modal title={isNew ? 'Add a rule' : 'Edit rule'} {onclose} onsubmit={submit}>
  <div class="grid gap-4">
    <fieldset>
      <legend class="mb-1.5 font-medium">Which links?</legend>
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
        <label class="grid gap-1"><span class="font-medium">Website</span>
          <input class="field h-10" spellcheck="false" placeholder="github.com, or paste a link" bind:value={form.site} /></label>
        <Suggestions label="Recent" values={form.site.trim() ? [] : sites} onpick={(host) => (form = { ...form, site: host, isPart: false })} />
        {#if site.host && site.path}
          <div class="flex pt-1.5">
            <Segmented
              label="How much of the site"
              value={form.isPart ? 'part' : 'all'}
              options={[
                { value: 'all', label: 'The whole site' },
                { value: 'part', label: 'Only this part' },
              ]}
              onchange={(value) => (form = { ...form, isPart: value === 'part' })}
            />
          </div>
        {/if}
      </div>
      {#if hasApp}
        {@render appField('Only when clicked in')}
      {:else}
        <button type="button" class="text-accent justify-self-start hover:underline" onclick={() => (hasApp = true)}>Only from a certain app…</button>
      {/if}
    {:else if form.mode === 'app'}
      {@render appField('App')}
    {:else}
      <PatternFields bind:rule={edited} />
    {/if}

    {#if form.mode !== 'pattern' || edited.type !== 'protocol'}
      <div class="grid gap-1"><span class="font-medium">Where should they open?</span>
        <DestinationSelect value={destinationOf(edited)} onchange={(value) => (edited = withDestination(edited, value))} />
        {#if edited.ask && !c.popup_enabled}
          <span class="text-muted text-xs">The popup is turned off, so the default browser opens instead</span>
        {:else if edited.open_app}
          <span class="text-muted text-xs">Only for links this app can open. Others go on to the next rule.</span>
        {/if}</div>
    {/if}

    {#if form.mode !== 'pattern' && isReady && !problem}
      <p class="border-accent bg-bg rounded-r-md border-l-2 px-3 py-2" aria-live="polite">
        {#if form.mode === 'app'}
          Every link you click in <strong class="font-semibold">{programName(form.app.trim())}</strong>
        {:else}
          Links to <strong class="font-semibold wrap-anywhere">{form.isPart && site.path ? site.authority + site.path : site.host}</strong>
          {#if form.isPart && site.path}and everything below it{:else}and its subdomains{/if}{#if form.app.trim()}, if you click them in
            <strong class="font-semibold">{programName(form.app.trim())}</strong>,{/if}
        {/if}
        {#if edited.ask}
          {form.mode === 'app' ? 'shows' : 'show'} the popup, so you choose each time.
        {:else}
          {form.mode === 'app' ? 'opens' : 'open'} in <strong class="font-semibold">{target}</strong>.
        {/if}
      </p>
    {/if}
    {#if problem}<p class="text-danger text-xs whitespace-pre-wrap select-text" role="alert">{problem}</p>{/if}
  </div>
  {#snippet actions()}<button class="btn btn-primary">{isNew ? 'Add rule' : 'Apply'}</button>{/snippet}
</Modal>
