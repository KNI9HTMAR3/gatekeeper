<script lang="ts">
  import { listed, t } from '../lib/i18n';
  import { tick, untrack } from 'svelte';
  import { api } from '../lib/api';
  import { blockerOf, conditionOf, describeRule, destinationProblem, duplicateOf, formatClock, hostOf, isSameRule, KINDS, labelOf } from '../lib/logic';
  import { describeSchedule } from '../lib/schedule';
  import { either, reordered, rulesIn, spaceNames, spacesOfNew } from '../lib/spaces';
  import { readSite } from '../lib/ruleForm';
  import { type NewRule, store } from '../lib/store.svelte';
  import type { Rule, TestResult } from '../lib/types';
  import ProgramIcon from '../components/ProgramIcon.svelte';
  import Icon from '../components/Icon.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Reorder from '../components/Reorder.svelte';
  import RuleEditor from '../components/RuleEditor.svelte';
  import RuleIdeas from '../components/RuleIdeas.svelte';
  import SpaceIcon from '../components/SpaceIcon.svelte';
  import SuggestedRules from '../components/SuggestedRules.svelte';
  import Toggle from '../components/Toggle.svelte';

  const TEST_DELAY_MS = 120;
  /** How long a rule is pointed out. */
  const MARK_MS = 2500;
  const c = $derived(store.draft);
  const { own, shared } = $derived(rulesIn(c, store.space.id));
  /** As they apply in this space, which is also how they are numbered. */
  const order = $derived([...own, ...shared]);
  const hasSpaces = $derived(c.spaces.length > 0);
  let editing = $state.raw<Rule | null>(null);
  /** The rule that the history led to. */
  let marked = $state('');
  let url = $state('');
  let app = $state('');
  let title = $state('');
  /** `null` means the link would be refused, `undefined` that nothing was tested. */
  let result = $state.raw<TestResult | null | undefined>(undefined);

  const testUrl = $derived.by(() => {
    const text = url.trim();
    return !text || /^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`;
  });
  /** Only then a title makes a difference. */
  const hasTitles = $derived(c.rules.some((r) => r.title));
  const matched = $derived(result?.rule == null ? undefined : c.rules[result.rule]?.id);
  const matchedNumber = $derived(order.findIndex((r) => r.id === matched) + 1);

  $effect(() => {
    const [config, link, source, name] = [c, testUrl, app, hasTitles ? title : ''];
    // It decides which rules apply.
    void store.space.id;
    if (!link) {
      result = undefined;
      return;
    }
    let isStale = false;
    const timer = setTimeout(async () => {
      await store.attempt(async () => {
        const next = await api.testLink(config, link, source, name);
        if (!isStale) result = next;
      });
    }, TEST_DELAY_MS);
    return () => {
      isStale = true;
      clearTimeout(timer);
    };
  });

  // Opened from the palette or from a history entry.
  $effect(() => {
    const wanted = store.newRule;
    if (!wanted) return;
    untrack(() => {
      store.newRule = null;
      add(wanted);
    });
  });

  $effect(() => {
    const wanted = store.shownRule;
    if (!wanted) return;
    untrack(() => {
      store.shownRule = null;
      editing = c.rules.find((r) => r.id === wanted) ?? null;
    });
  });

  $effect(() => {
    const wanted = store.foundRule;
    if (!wanted) return;
    untrack(() => {
      store.foundRule = null;
      void pointOut(wanted);
    });
  });

  async function pointOut(id: string) {
    // One that is only for other spaces is not in the list.
    if (!order.some((r) => r.id === id)) {
      editing = c.rules.find((r) => r.id === id) ?? null;
      return;
    }
    marked = id;
    await tick();
    const row = document.querySelector(`[data-rule="${CSS.escape(id)}"]`);
    row?.scrollIntoView({ block: 'center' });
    row?.querySelector('button')?.focus({ preventScroll: true });
    setTimeout(() => marked === id && (marked = ''), MARK_MS);
  }

  /** Where it leads stays open: the default browser would make it pointless. */
  function add({ match, app, ask, block }: NewRule = {}) {
    const condition = app === undefined ? { type: 'domain' as const, match: match ?? '' } : { type: 'app' as const, match: app };
    editing = { id: crypto.randomUUID().slice(0, 8), enabled: true, ...condition, browser: '', ...(ask ? { ask } : {}), ...(block ? { block } : {}), ...spacesOfNew(c, store.space.id) };
  }

  function commit(rule: Rule) {
    editing = null;
    const known = c.rules.find((r) => r.id === rule.id);
    // Otherwise there would be something to save after changing nothing.
    if (known && isSameRule(known, rule)) return;
    if (known) store.patch({ rules: c.rules.map((r) => (r === known ? rule : r)) });
    else void store.addRule(rule);
  }

  function addSuggested(rule: Rule) {
    const twin = duplicateOf(c.rules, rule);
    if (!twin) return void store.addRule(rule, true);
    store.notify(t('You already have a rule for {0}', conditionOf(rule)), true);
    void pointOut(twin.id);
  }

  function showTwin(id: string) {
    editing = null;
    void pointOut(id);
  }

  function problemOf(rule: Rule): string {
    const index = c.rules.indexOf(rule);
    const blocker = rule.enabled ? blockerOf(c, rule) : undefined;
    if (blocker) return t('Blocked first by the rule for {0} under “All spaces”', conditionOf(blocker));
    return destinationProblem(c, rule, store.privateBrowsers, store.own.popup_enabled) || (store.problems.find((p) => p.index === index)?.message ?? '');
  }
</script>

{#snippet list(rules: Rule[], label: string)}
  <Reorder items={rules} {label} keyOf={(r) => r.id} nameOf={conditionOf} onmove={(moved) => store.patch({ rules: reordered(c.rules, moved) })} {row} />
{/snippet}

{#snippet row(rule: Rule)}
  {const index = $derived(order.indexOf(rule))}
  {const { app: source, link } = $derived(describeRule(rule))}
  {const problem = $derived(problemOf(rule))}
  <!-- Its own group says the rest. -->
  {const isElsewhere = $derived((rule.spaces?.length ?? 0) > 1 || (rule.spaces?.length === 1 && !own.includes(rule)))}
  {const kind = $derived(KINDS.find((k) => k.value === rule.type))}
  <div
    data-rule={rule.id}
    class={[
      'border-line hover:bg-hover flex min-h-12 items-center gap-3 border-b py-1.5 pr-1 pl-2 transition-colors duration-300',
      [matched, marked].includes(rule.id) && 'bg-accent-soft',
    ]}
  >
    <span class="text-muted w-5 text-right text-xs tabular-nums">{index + 1}</span>
    <button type="button" class={['min-w-0 flex-1 text-left', !rule.enabled && 'opacity-45']} onclick={() => (editing = rule)}>
      <span class="flex items-center gap-2.5">
        <span class="flex max-w-[55%] min-w-0 shrink-0 items-center gap-1.5 truncate">
          {#if source}<span class="bg-raised truncate rounded px-1.5 py-0.5 font-medium">{source}</span>{/if}
          {#if rule.title}<span class="text-muted truncate">“{rule.title}”</span>{/if}
          {#if link}<span class="truncate">{link}</span>{/if}
          {#if !source && !link}<span class="text-muted">{kind?.label ?? t('Made by a newer version')}</span>{/if}
        </span>
        <span class={['wire', (matched === rule.id) && 'live']} aria-hidden="true"></span>
        <span class="flex w-44 min-w-24 items-center gap-2">
          {#if rule.type === 'protocol'}
            <span class="text-muted grid"><Icon name="open" size={16} /></span>
            <span class="truncate">{rule.protocol}</span>
          {:else if rule.block}
            <span class="text-danger grid"><Icon name="block" size={16} /></span>
            <span class="truncate font-medium">{t('Blocked')}</span>
          {:else if rule.ask}
            <span class="text-accent grid"><Icon name="popup" size={16} /></span>
            <span class="truncate font-medium">{t('Ask every time')}</span>
          {:else if rule.open_app}
            <ProgramIcon app={c.apps[rule.open_app]} size={16} />
            <span class="truncate font-medium">{c.apps[rule.open_app]?.name ?? rule.open_app}</span>
          {:else}
            <ProgramIcon browser={c.browsers[rule.browser]} size={16} />
            <span class="truncate font-medium">{labelOf(c, rule.browser)}</span>
          {/if}
        </span>
      </span>
      {#if isElsewhere || rule.schedule || rule.private}
        <span class="text-muted mt-0.5 flex flex-wrap items-center gap-x-3 text-xs">
          {#if isElsewhere}<span class="flex min-w-0 items-center gap-1"><Icon name="spaces" size={12} /><span class="truncate">{t('Only in {0}', either(spaceNames(c, rule.spaces)))}</span></span>{/if}
          {#if rule.schedule}<span class="flex min-w-0 items-center gap-1"><Icon name="clock" size={12} /><span class="truncate">{describeSchedule(rule.schedule, formatClock)}</span></span>{/if}
          {#if rule.private}<span class="flex shrink-0 items-center gap-1"><Icon name="private" size={13} />{t('Private window')}</span>{/if}
        </span>
      {/if}
      {#if problem}<span class="text-danger mt-0.5 block text-xs">{problem}</span>{/if}
    </button>
    <Toggle
      checked={rule.enabled}
      label={t('Rule {0}', index + 1)}
      onchange={(enabled) => store.patch({ rules: c.rules.map((r) => (r === rule ? { ...r, enabled } : r)) })}
    />
    <button type="button" class="icon-btn" aria-label={t('Delete rule {0}', index + 1)} onclick={() => store.patch({ rules: c.rules.filter((r) => r !== rule) })}>
      <Icon name="trash" size={16} />
    </button>
  </div>
{/snippet}

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title={t('Rules')} hint={hasSpaces ? t('The top match decides. Rules only for {0} come first.', store.space.name) : t('Send certain links to certain browsers. If several rules match, the top one decides.')}>
      <button type="button" class="btn btn-primary" onclick={() => add()}><Icon name="plus" size={14} />{t('Add rule')}</button>
    </PageHeader>

    <SuggestedRules onadd={addSuggested} />

    <div class="bg-bg border-line mb-5 rounded-lg border p-3">
      <div class="flex gap-2">
        <input class="field h-10 flex-1" placeholder={t('Paste a link to see where it opens')} aria-label={t('Link to test')} spellcheck="false" bind:value={url} />
        <input class="field h-10 w-44" placeholder={t('from any app')} aria-label={t('App it comes from, such as Slack.exe')} spellcheck="false" bind:value={app} />
        {#if hasTitles}<input class="field h-10 w-40" placeholder={t('any window')} aria-label={t('Title of the window it comes from')} spellcheck="false" bind:value={title} />{/if}
      </div>
      {#if result !== undefined}
        <p class="mt-2.5 flex items-center gap-2 px-0.5" aria-live="polite">
          {#if result === null}
            <span class="text-danger">{t('Betterlink refuses this kind of link.')}</span>
          {:else}
            {#if result.block}{t('Is blocked')}{:else if result.ask}{t('Shows the popup')}{:else}{t('Opens in')}{/if}
            {#if result.block}
              <span class="text-danger grid"><Icon name="block" size={16} /></span>
            {:else if result.ask}
              <span class="text-accent grid"><Icon name="popup" size={16} /></span>
            {:else if result.app}
              <ProgramIcon app={c.apps[result.app]} size={16} />
              <strong class="font-semibold">{c.apps[result.app]?.name}</strong>
            {:else if result.protocol}
              <span class="truncate">{result.protocol}</span>
            {:else if result.browser}
              <ProgramIcon browser={c.browsers[result.browser]} size={16} />
              <strong class="font-semibold">{labelOf(c, result.browser)}</strong>
            {:else}
              <span class="text-danger">{result.private ? t('nothing, because its browser cannot open a private window') : t('nothing, because there are no browsers')}</span>
            {/if}
            {#if result.private && result.browser}<span>{t('in a private window')}</span>{/if}
            <span class="text-muted">{result.rule !== null ? t('because of rule {0}', matchedNumber ?? '') : result.app ? t('because it always takes these links') : t('because no rule matches')}</span>
            {#if result.rule === null && !result.app && hostOf(testUrl)}
              <button type="button" class="text-accent ml-auto shrink-0 hover:underline" onclick={() => add({ match: readSite(testUrl).host })}>{t('Make a rule for it')}</button>
            {/if}
          {/if}
        </p>
        {#if result && result.offers.length > 0 && !result.app && !result.block}
          <p class="text-muted mt-1 px-0.5 text-xs">{t('The popup also offers {0}.', listed(result.offers.map((key) => c.apps[key]?.name ?? key)))}</p>
        {/if}
        {#if result && result.url !== testUrl}
          <p class="text-muted mt-1 truncate px-0.5">{t('as {0}', result.url)}</p>
        {/if}
      {/if}
    </div>

    {#if hasSpaces}
      <h2 class="text-muted mt-8 mb-1 flex items-center gap-2 text-xs font-semibold"><span class="text-accent"><SpaceIcon icon={store.space.icon} size={13} /></span>{t('Only for {0}', store.space.name)}</h2>
      {#if own.length === 0}<p class="text-muted border-line border-b py-3">{t('None yet. A rule you add here applies only while {0} is on.', store.space.name)}</p>{/if}
    {/if}
    {@render list(own, t('Rules only for {0}', store.space.name))}
    {#if hasSpaces}
      <h2 class="text-muted mt-8 mb-1 flex items-center gap-2 text-xs font-semibold"><Icon name="spaces" size={13} />{t('All spaces')}</h2>
      {#if shared.length === 0}<p class="text-muted border-line border-b py-3">{t('None yet. Open a rule and choose “All spaces” to have it everywhere.')}</p>{/if}
    {/if}
    {@render list(shared, hasSpaces ? t('Rules for all spaces') : t('Rules'))}
    {#if c.rules.length === 0}
      <RuleIdeas
        fallback={store.own.default_browser ? labelOf(c, store.own.default_browser) : t('the default browser')}
        popupKey={store.own.popup_enabled ? store.own.popup_keybind : ''}
        onpick={add}
      />
    {/if}
  </div>
</div>

{#if editing}
  {#key editing.id}
    <RuleEditor rule={editing} isNew={!c.rules.some((r) => r.id === editing?.id)} onclose={() => (editing = null)} oncommit={commit} onshow={showTwin} />
  {/key}
{/if}

<style>
  /* The route from a link to its browser; it lights up for the tested link. */
  .wire {
    position: relative;
    flex: 1;
    min-width: 24px;
    height: 1px;
    background: var(--line-strong);
  }
  .wire::before {
    content: '';
    position: absolute;
    inset: -0.5px 0;
    background: var(--accent);
    transform: scaleX(0);
    transform-origin: left;
    transition: transform 420ms var(--ease);
  }
  .wire::after {
    content: '';
    position: absolute;
    right: 0;
    top: -2px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--muted);
    transition: background-color 200ms 200ms;
  }
  .wire.live::before {
    transform: none;
  }
  .wire.live::after {
    background: var(--accent);
  }
</style>
