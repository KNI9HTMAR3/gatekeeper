<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../lib/api';
  import { conditionOf, describeRule, destinationProblem, hostOf, isSameRule, KINDS, labelOf } from '../lib/logic';
  import { readSite } from '../lib/ruleForm';
  import { type NewRule, store } from '../lib/store.svelte';
  import type { Rule, TestResult } from '../lib/types';
  import ProgramIcon from '../components/ProgramIcon.svelte';
  import Icon from '../components/Icon.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Reorder from '../components/Reorder.svelte';
  import RuleEditor from '../components/RuleEditor.svelte';
  import RuleIdeas from '../components/RuleIdeas.svelte';
  import Toggle from '../components/Toggle.svelte';

  const TEST_DELAY_MS = 120;
  const c = $derived(store.draft);
  let editing = $state.raw<Rule | null>(null);
  let url = $state('');
  let app = $state('');
  /** `null` means the link would be refused, `undefined` that nothing was tested. */
  let result = $state.raw<TestResult | null | undefined>(undefined);

  const testUrl = $derived.by(() => {
    const text = url.trim();
    return !text || /^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`;
  });
  const matched = $derived(result?.rule == null ? undefined : c.rules[result.rule]?.id);

  $effect(() => {
    const [config, link, source] = [c, testUrl, app];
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

  /** Where it leads stays open: the default browser would make it pointless. */
  function add({ match, app, ask }: NewRule = {}) {
    const condition = app === undefined ? { type: 'domain' as const, match: match ?? '' } : { type: 'app' as const, match: app };
    editing = { id: crypto.randomUUID().slice(0, 8), enabled: true, ...condition, browser: '', ...(ask ? { ask } : {}) };
  }

  function commit(rule: Rule) {
    editing = null;
    const known = c.rules.find((r) => r.id === rule.id);
    // Otherwise there would be something to save after changing nothing.
    if (known && isSameRule(known, rule)) return;
    store.patch({ rules: known ? c.rules.map((r) => (r === known ? rule : r)) : [rule, ...c.rules] });
  }

  function problemOf(rule: Rule, index: number): string {
    return destinationProblem(c, rule) || (store.problems.find((p) => p.index === index)?.message ?? '');
  }
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title="Rules" hint="Send certain links to certain browsers. If several rules match, the top one decides.">
      <button type="button" class="btn btn-primary" onclick={() => add()}><Icon name="plus" size={14} />Add rule</button>
    </PageHeader>

    <div class="bg-bg border-line mb-5 rounded-lg border p-3">
      <div class="flex gap-2">
        <input class="field h-10 flex-1" placeholder="Paste a link to see where it opens" aria-label="Link to test" spellcheck="false" bind:value={url} />
        <input class="field h-10 w-44" placeholder="from any app" aria-label="App it comes from, such as Slack.exe" spellcheck="false" bind:value={app} />
      </div>
      {#if result !== undefined}
        <p class="mt-2.5 flex items-center gap-2 px-0.5" aria-live="polite">
          {#if result === null}
            <span class="text-danger">Gatekeeper refuses this kind of link.</span>
          {:else}
            {#if result.ask}Shows the popup{:else}Opens in{/if}
            {#if result.ask}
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
              <span class="text-danger">nothing, because there are no browsers</span>
            {/if}
            <span class="text-muted">{result.rule !== null ? `because of rule ${result.rule + 1}` : result.app ? 'because it always takes these links' : 'because no rule matches'}</span>
            {#if result.rule === null && !result.app && hostOf(testUrl)}
              <button type="button" class="text-accent ml-auto shrink-0 hover:underline" onclick={() => add({ match: readSite(testUrl).host })}>Make a rule for it</button>
            {/if}
          {/if}
        </p>
        {#if result && result.offers.length > 0 && !result.app}
          <p class="text-muted mt-1 px-0.5 text-xs">The popup also offers {result.offers.map((key) => c.apps[key]?.name).join(' and ')}.</p>
        {/if}
        {#if result && result.url !== testUrl}
          <p class="text-muted mt-1 truncate px-0.5">as {result.url}</p>
        {/if}
      {/if}
    </div>

    <Reorder
      items={c.rules}
      label="Rules"
      keyOf={(r) => r.id}
      nameOf={conditionOf}
      onmove={(rules) => store.patch({ rules })}
    >
      {#snippet row(rule, index)}
        {const { app: source, link } = $derived(describeRule(rule))}
        {const problem = $derived(problemOf(rule, index))}
        {const kind = $derived(KINDS.find((k) => k.value === rule.type))}
        <div
          class="border-line hover:bg-hover flex min-h-12 items-center gap-3 border-b py-1.5 pr-1 pl-2 transition-colors duration-150 {matched ===
          rule.id
            ? 'bg-accent-soft'
            : ''}"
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
            {#if problem}<span class="text-danger mt-0.5 block text-xs">{problem}</span>{/if}
          </button>
          <Toggle
            checked={rule.enabled}
            label="Rule {index + 1}"
            onchange={(enabled) => store.patch({ rules: c.rules.map((r) => (r === rule ? { ...r, enabled } : r)) })}
          />
          <button type="button" class="icon-btn" aria-label="Delete rule {index + 1}" onclick={() => store.patch({ rules: c.rules.filter((r) => r !== rule) })}>
            <Icon name="trash" size={16} />
          </button>
        </div>
      {/snippet}
    </Reorder>
    {#if c.rules.length === 0}
      <RuleIdeas
        fallback={c.default_browser ? labelOf(c, c.default_browser) : 'the default browser'}
        popupKey={c.popup_enabled ? c.popup_keybind : ''}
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
