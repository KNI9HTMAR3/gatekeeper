<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { api } from '../lib/api';
  import { blockerOf, conditionOf, describeRule, destinationProblem, formatClock, hostOf, isSameRule, KINDS, labelOf } from '../lib/logic';
  import { describeSchedule } from '../lib/schedule';
  import { either, reordered, rulesIn, spaceNames, spacesOfNew, withRule } from '../lib/spaces';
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
  /** `null` means the link would be refused, `undefined` that nothing was tested. */
  let result = $state.raw<TestResult | null | undefined>(undefined);

  const testUrl = $derived.by(() => {
    const text = url.trim();
    return !text || /^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`;
  });
  const matched = $derived(result?.rule == null ? undefined : c.rules[result.rule]?.id);
  const matchedNumber = $derived(order.findIndex((r) => r.id === matched) + 1);

  $effect(() => {
    const [config, link, source] = [c, testUrl, app];
    // It decides which rules apply.
    void store.space.id;
    if (!link) {
      result = undefined;
      return;
    }
    let isStale = false;
    const timer = setTimeout(async () => {
      await store.attempt(async () => {
        const next = await api.testLink(config, link, source);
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
    void put(rule, known ? 'Rule saved' : 'Rule added', (rules) => withRule(rules, rule));
  }

  async function put(rule: Rule, text: string, change: (rules: readonly Rule[]) => Rule[]) {
    if (await store.setRules(change, rule)) store.notify(text);
  }

  async function remove(rule: Rule) {
    const at = c.rules.indexOf(rule);
    const isGone = await store.setRules((rules) => rules.filter((r) => r.id !== rule.id));
    if (!isGone) return;
    const restore = () => store.setRules((rules) => rules.toSpliced(at, 0, rule), rule);
    store.notify(`Rule for ${conditionOf(rule) || 'links'} deleted`, false, () => void restore());
  }

  function problemOf(rule: Rule): string {
    const index = c.rules.indexOf(rule);
    const blocker = rule.enabled ? blockerOf(c, rule) : undefined;
    if (blocker) return `Blocked first by the rule for ${conditionOf(blocker)} under “All spaces”`;
    return destinationProblem(c, rule, store.privateBrowsers, store.own.popup_enabled) || (store.problems.find((p) => p.index === index)?.message ?? '');
  }
</script>

{#snippet list(rules: Rule[], label: string)}
  <Reorder items={rules} {label} keyOf={(r) => r.id} nameOf={conditionOf} onmove={(moved) => store.setRules((all) => reordered(all, moved))} {row} />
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
          {#if link}<span class="truncate">{link}</span>{/if}
          {#if !source && !link}<span class="text-muted">{kind?.label ?? 'Made by a newer version'}</span>{/if}
        </span>
        <span class={['wire', (matched === rule.id) && 'live']} aria-hidden="true"></span>
        <span class="flex w-44 min-w-24 items-center gap-2">
          {#if rule.type === 'protocol'}
            <span class="text-muted grid"><Icon name="open" size={16} /></span>
            <span class="truncate">{rule.protocol}</span>
          {:else if rule.block}
            <span class="text-danger grid"><Icon name="block" size={16} /></span>
            <span class="truncate font-medium">Blocked</span>
          {:else if rule.ask}
            <span class="text-accent grid"><Icon name="popup" size={16} /></span>
            <span class="truncate font-medium">Ask every time</span>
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
          {#if isElsewhere}<span class="flex min-w-0 items-center gap-1"><Icon name="spaces" size={12} /><span class="truncate">Only in {either(spaceNames(c, rule.spaces))}</span></span>{/if}
          {#if rule.schedule}<span class="flex min-w-0 items-center gap-1"><Icon name="clock" size={12} /><span class="truncate">{describeSchedule(rule.schedule, formatClock)}</span></span>{/if}
          {#if rule.private}<span class="flex shrink-0 items-center gap-1"><Icon name="private" size={13} />Private window</span>{/if}
        </span>
      {/if}
      {#if problem}<span class="text-danger mt-0.5 block text-xs">{problem}</span>{/if}
    </button>
    <Toggle
      checked={rule.enabled}
      label="Rule {index + 1}"
      onchange={(enabled) => store.setRules((all) => all.map((r) => (r.id === rule.id ? { ...r, enabled } : r)))}
    />
    <button type="button" class="icon-btn" aria-label="Delete rule {index + 1}" onclick={() => remove(rule)}>
      <Icon name="trash" size={16} />
    </button>
  </div>
{/snippet}

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title="Rules" hint={hasSpaces ? `The top match decides. Rules only for ${store.space.name} come first.` : 'Send certain links to certain browsers. If several rules match, the top one decides.'}>
      <button type="button" class="btn btn-primary" onclick={() => add()}><Icon name="plus" size={14} />Add rule</button>
    </PageHeader>

    <SuggestedRules onadd={(rule) => put(rule, 'Rule added', (rules) => [...rules, rule])} />

    <div class="bg-bg border-line mb-5 rounded-lg border p-3">
      <div class="flex gap-2">
        <input class="field h-10 flex-1" placeholder="Paste a link to see where it opens" aria-label="Link to test" spellcheck="false" bind:value={url} />
        <input class="field h-10 w-44" placeholder="from any app" aria-label="App it comes from, such as Slack.exe" spellcheck="false" bind:value={app} />
      </div>
      {#if result !== undefined}
        <p class="mt-2.5 flex items-center gap-2 px-0.5" aria-live="polite">
          {#if result === null}
            <span class="text-danger">Betterlink refuses this kind of link.</span>
          {:else}
            {#if result.block}Is blocked{:else if result.ask}Shows the popup{:else}Opens in{/if}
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
              <span class="text-danger">nothing, because {result.private ? 'its browser cannot open a private window' : 'there are no browsers'}</span>
            {/if}
            {#if result.private && result.browser}<span>in a private window</span>{/if}
            <span class="text-muted">{result.rule !== null ? `because of rule ${matchedNumber}` : result.app ? 'because it always takes these links' : 'because no rule matches'}</span>
            {#if result.rule === null && !result.app && hostOf(testUrl)}
              <button type="button" class="text-accent ml-auto shrink-0 hover:underline" onclick={() => add({ match: readSite(testUrl).host })}>Make a rule for it</button>
            {/if}
          {/if}
        </p>
        {#if result && result.offers.length > 0 && !result.app && !result.block}
          <p class="text-muted mt-1 px-0.5 text-xs">The popup also offers {result.offers.map((key) => c.apps[key]?.name).join(' and ')}.</p>
        {/if}
        {#if result && result.url !== testUrl}
          <p class="text-muted mt-1 truncate px-0.5">as {result.url}</p>
        {/if}
      {/if}
    </div>

    {#if hasSpaces}
      <h2 class="text-muted mt-8 mb-1 flex items-center gap-2 text-xs font-semibold"><span class="text-accent"><SpaceIcon icon={store.space.icon} size={13} /></span>Only for {store.space.name}</h2>
      {#if own.length === 0}<p class="text-muted border-line border-b py-3">None yet. A rule you add here applies only while {store.space.name} is on.</p>{/if}
    {/if}
    {@render list(own, `Rules only for ${store.space.name}`)}
    {#if hasSpaces}
      <h2 class="text-muted mt-8 mb-1 flex items-center gap-2 text-xs font-semibold"><Icon name="spaces" size={13} />All spaces</h2>
      {#if shared.length === 0}<p class="text-muted border-line border-b py-3">None yet. Open a rule and choose “All spaces” to have it everywhere.</p>{/if}
    {/if}
    {@render list(shared, hasSpaces ? 'Rules for all spaces' : 'Rules')}
    {#if c.rules.length === 0}
      <RuleIdeas
        fallback={store.own.default_browser ? labelOf(c, store.own.default_browser) : 'the default browser'}
        popupKey={store.own.popup_enabled ? store.own.popup_keybind : ''}
        onpick={add}
      />
    {/if}
  </div>
</div>

{#if editing}
  {#key editing.id}
    <RuleEditor rule={editing} isNew={!c.rules.some((r) => r.id === editing?.id)} onclose={() => (editing = null)} oncommit={commit} />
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
