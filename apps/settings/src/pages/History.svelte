<script lang="ts">
  import { gap, locale, many, t } from '../lib/i18n';
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../lib/api';
  import { formatDay, formatTime, programName, splitUrl, targetLabel, usedRule } from '../lib/logic';
  import { readSite } from '../lib/ruleForm';
  import { colorOf, numberOf, spaceOfEntry } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import { type Group, HEADING, layOut, ROW, rowCount, slicesBetween, topOfRow, totalHeight } from '../lib/timeline';
  import type { HistoryDay, HistoryFilter, HistoryRow } from '../lib/types';
  import Icon from '../components/Icon.svelte';
  import Modal from '../components/Modal.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Segmented from '../components/Segmented.svelte';
  import ProgramIcon from '../components/ProgramIcon.svelte';
  import SpaceIcon from '../components/SpaceIcon.svelte';

  const CHUNK = 100;
  /** Rows change in steps this tall, not on every pixel scrolled. */
  const STEP = ROW * 8;
  const OVERSCAN = STEP * 2;
  /** Fetched this many rows before they come into view. */
  const AHEAD = 60;
  const SEARCH_DELAY_MS = 150;
  /** Why a link went where it did, if no rule decided. */
  const WITHOUT_RULE: Record<string, string> = { Default: t('No rule'), Popup: t('Popup'), Paused: t('Paused') };

  let search = $state('');
  let scope = $state<'space' | 'all'>('space');
  const hasSpaces = $derived(store.draft.spaces.length > 0);
  const isEverything = $derived(!hasSpaces || scope === 'all');
  const [spaceId, spaceName] = $derived([store.space.id, store.space.name]);
  const filter = $derived<HistoryFilter>({ search: search.trim(), space: isEverything ? null : { id: spaceId, name: spaceName } });
  const NOTHING: HistoryFilter = { search: '', space: null };
  let days = $state.raw<HistoryDay[]>([]);
  let isLoaded = $state(false);
  /** Scroll position, rounded down to a step. */
  let step = $state(0);
  let height = $state(0);
  let isClearing = $state(false);
  /** The day about to be deleted. */
  let removing = $state.raw<Group>();
  /** What `days` was searched for, while `filter` may already be ahead. */
  let shown = $state.raw(NOTHING);
  /** Which links a deletion is about, as sentences. */
  const extent = $derived([
    shown.space ? t('Only those of the space {0}.', shown.space.name) : hasSpaces ? t('This covers all spaces.') : '',
    t('This cannot be undone.'),
  ]);
  const inSpaces = (links: string) =>
    shown.space ? t('{0} in {1}', links, shown.space.name) : hasSpaces ? t('{0} in all spaces', links) : links;
  let viewport = $state<HTMLElement>();
  let searchBox = $state<HTMLElement>();
  /** Loaded parts of the list by position. Replaced on each change. */
  let chunks = $state.raw<ReadonlyMap<number, HistoryRow[]>>(new Map());
  /** Row under the pointer, and the one the keyboard is on. */
  let hovered = $state(-1);
  let current = $state(0);
  let hasFocus = $state(false);
  /** Raised to drop answers to outdated questions. */
  let version = 0;
  const pending = new Set<number>();

  const groups = $derived(layOut(days));
  const total = $derived(rowCount(groups));
  const slices = $derived(slicesBetween(groups, step - OVERSCAN, step + STEP + height + OVERSCAN));
  const first = $derived(slices[0]?.from ?? 0);
  const last = $derived(slices.at(-1)?.to ?? 0);
  /** The one row that Tab leads to. It has to be one that is rendered. */
  const tabStop = $derived(slices.some((s) => current >= s.from && current < s.to) ? current : first);
  const rowAt = (index: number) => chunks.get(Math.floor(index / CHUNK))?.[index % CHUNK];
  const chunksBetween = (from: number, to: number) => {
    const start = Math.floor(Math.max(from, 0) / CHUNK);
    const end = Math.floor(Math.max(to - 1, 0) / CHUNK);
    return Array.from({ length: end - start + 1 }, (_, i) => start + i);
  };

  const isSame = (a: HistoryFilter, b: HistoryFilter) => a.search === b.search && a.space?.id === b.space?.id;

  async function fetchChunk(chunk: number) {
    if (pending.has(chunk)) return;
    pending.add(chunk);
    const asked = version;
    await store.attempt(async () => {
      const rows = await api.historyPage(filter, CHUNK, chunk * CHUNK);
      if (asked === version) chunks = new Map(chunks).set(chunk, rows);
    });
    if (asked === version) pending.delete(chunk);
  }

  /** Swap in fresh data in one step, so that nothing flickers or loses focus. */
  async function load(isFromTop: boolean) {
    version += 1;
    pending.clear();
    const asked = version;
    const selected = rowAt(current)?.id;
    const wanted = isFromTop ? [0] : chunksBetween(first, last);
    await store.attempt(async () => {
      const query = filter;
      // First, because it also takes in links that were still waiting.
      const nextDays = await api.historyDays(query);
      const pages = await Promise.all(wanted.map((c) => api.historyPage(query, CHUNK, c * CHUNK)));
      if (asked !== version) return;
      if (isFromTop) {
        viewport?.scrollTo({ top: 0, behavior: 'instant' });
        [step, current, hovered] = [0, 0, -1];
      }
      days = nextDays;
      // An open question about a day has to stay true.
      const asksFor = isSame(query, shown) ? removing?.day : undefined;
      removing = groups.find((g) => g.day === asksFor);
      // Another space may have turned on. The question was not about that one.
      if (!isSame(query, shown)) isClearing = false;
      shown = query;
      chunks = new Map(wanted.map((c, i) => [c, pages[i] ?? []]));
      if (!isFromTop) await follow(selected);
      isLoaded = true;
    });
  }

  /** Stay on the same entry if new links moved it, so that keys act on that one. */
  async function follow(id: number | undefined) {
    const before = topOfRow(groups, current);
    const [chunk, rows] = [...chunks].find(([, all]) => all.some((r) => r.id === id)) ?? [];
    const index = rows && chunk !== undefined ? chunk * CHUNK + rows.findIndex((r) => r.id === id) : current;
    const isMoved = index !== current;
    current = Math.min(index, Math.max(total - 1, 0));
    if (!isMoved || !viewport) return;
    if (viewport.scrollTop > 0) viewport.scrollTop += topOfRow(groups, current) - before;
    if (hasFocus) await focusRow(current);
  }

  $effect(() => {
    void [search, isEverything, spaceId];
    const timer = setTimeout(() => load(true), untrack(() => isLoaded) ? SEARCH_DELAY_MS : 0);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (total === 0) return;
    for (const c of chunksBetween(first - AHEAD, Math.min(last + AHEAD, total))) {
      if (!chunks.has(c)) void fetchChunk(c);
    }
  });

  onMount(() => {
    const refresh = () => isLoaded && load(false);
    window.addEventListener('focus', refresh);
    return () => window.removeEventListener('focus', refresh);
  });

  async function focusRow(index: number) {
    if (!viewport || index < 0 || index >= total) return;
    current = index;
    const top = topOfRow(groups, index);
    if (top - HEADING < viewport.scrollTop) viewport.scrollTop = top - HEADING;
    else if (top + ROW > viewport.scrollTop + height) viewport.scrollTop = top + ROW - height;
    step = Math.floor(viewport.scrollTop / STEP) * STEP;
    await tick();
    viewport.querySelector<HTMLElement>(`[data-row="${index}"]`)?.focus({ preventScroll: true });
  }

  function pressed(event: KeyboardEvent, index: number) {
    if (event.target !== event.currentTarget) return;
    const row = rowAt(index);
    const page = Math.max(1, Math.floor(height / ROW) - 1);
    const to = { ArrowDown: index + 1, ArrowUp: index - 1, PageDown: Math.min(index + page, total - 1), PageUp: Math.max(index - page, 0), Home: 0, End: total - 1 }[event.key];
    if (to !== undefined) void focusRow(to);
    else if (!row) return;
    else if (event.key === 'Enter') void open(row);
    else if (event.key === 'Delete') void remove(row);
    else if (event.ctrlKey && event.key.toLowerCase() === 'c') void copy(row);
    else return;
    event.preventDefault();
  }

  const countLinks = (n: number, isMatching = false) =>
    many(isMatching ? '{1} matching link|{1} matching links' : '{1} link|{1} links', n, n.toLocaleString(locale()));

  const open = (row: HistoryRow) => store.attempt(() => api.openLink(row.url));

  async function remove(row: HistoryRow) {
    const hadFocus = hasFocus;
    if (!(await store.attempt(() => api.historyRemove(row.id)))) return;
    await load(false);
    if (total === 0) searchBox?.focus();
    else if (hadFocus) await focusRow(current);
  }

  async function removeDay(group: Group) {
    removing = undefined;
    // Reloads even after an error: the links may be gone all the same.
    await store.attempt(() => api.historyRemoveDay(group.day, shown));
    // The day after it moves up to the same place.
    current = group.first;
    await load(false);
    if (total === 0) searchBox?.focus();
    else await focusRow(current);
  }

  async function copy(row: HistoryRow) {
    if (await store.attempt(() => navigator.clipboard.writeText(row.url))) store.notify(t('Link copied'));
  }

  function makeRule(row: HistoryRow) {
    store.newRule = { match: readSite(row.url).host };
    store.page = 'rules';
  }

  function showRule(id: string) {
    store.foundRule = id;
    store.page = 'rules';
  }

  async function clear() {
    isClearing = false;
    await store.attempt(() => api.historyClear(shown));
    await load(true);
    searchBox?.focus();
  }
</script>

<div class="flex h-full flex-col px-10 pt-8">
  <div class="mx-auto w-full max-w-220">
    <PageHeader title={t('History')} hint={inSpaces(countLinks(total, shown.search !== ''))} isShared={isEverything} canWrap={hasSpaces}>
      {#if hasSpaces}
        <Segmented label={t('Which links')} value={scope} options={[{ value: 'space', label: t('This space') }, { value: 'all', label: t('All spaces') }]} onchange={(next) => (scope = next)} />
      {/if}
      <input bind:this={searchBox} class={['field h-10', hasSpaces ? 'w-52' : 'w-60']} type="search" placeholder={t('Search links and apps')} aria-label={t('Search history')} spellcheck="false" bind:value={search} />
      <button type="button" class="btn btn-delete h-10" disabled={total === 0} onclick={() => (isClearing = true)}><Icon name="trash" size={16} />{shown.search ? t('Delete matches') : t('Clear all')}</button>
    </PageHeader>
  </div>

  <!-- Its own solid background lets the graphics card scroll it. -->
  <div
    bind:this={viewport}
    bind:clientHeight={height}
    data-history
    onscroll={(e) => (step = Math.floor(e.currentTarget.scrollTop / STEP) * STEP)}
    class="bg-surface border-line -mx-10 min-h-0 flex-1 overflow-y-auto border-t px-10"
  >
    <div
      role="grid"
      tabindex="-1"
      aria-label={t('History')}
      aria-rowcount={total + groups.length}
      class="relative mx-auto max-w-220 outline-none"
      style:height="{totalHeight(groups)}px"
      onpointerleave={() => (hovered = -1)}
      onfocusin={() => (hasFocus = true)}
      onfocusout={(e) => (hasFocus = e.currentTarget.contains(e.relatedTarget as Node | null))}
    >
      {#each slices as { group, from, to } (group.day)}
        <div role="rowgroup" class="group absolute inset-x-0" style:top="{group.top}px" style:height="{group.height}px">
          <div
            role="row"
            aria-rowindex={group.first + groups.indexOf(group) + 1}
            class="bg-surface border-line sticky top-0 z-10 -mx-3 flex items-end gap-3 border-b px-3 pb-2"
            style:height="{HEADING}px"
          >
            <span role="rowheader" class="font-display text-[15px] font-semibold">{formatDay(group.day)}</span>
            <span role="gridcell" class="text-muted flex-1 text-xs leading-[21px]">{countLinks(group.count)}</span>
            <span role="gridcell" class="-mt-1 -mb-0.5 flex">
              <button
                type="button"
                tabindex={tabStop >= group.first && tabStop < group.first + group.count ? 0 : -1}
                class="btn-inline opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                aria-label={t('Delete the links of {0}', formatDay(group.day))}
                onclick={() => (removing = group)}><Icon name="trash" size={14} />{shown.search ? t('Delete matches') : t('Delete day')}</button
              >
            </span>
          </div>
          {#each Array.from({ length: to - from }, (_, i) => from + i) as index (index)}
            {const row = $derived(rowAt(index))}
            {const isActive = $derived(index === hovered || (hasFocus && index === current))}
            <div
              role="row"
              tabindex={index === tabStop ? 0 : -1}
              data-row={index}
              aria-rowindex={index + groups.indexOf(group) + 2}
              class={['absolute inset-x-0 -mx-3 flex items-center gap-4 rounded-md px-3 -outline-offset-2', isActive && 'bg-raised']}
              style:height="{ROW}px"
              style:top="{HEADING + (index - group.first) * ROW}px"
              onpointermove={() => (hovered = index)}
              onfocusin={() => (current = index)}
              onkeydown={(e) => pressed(e, index)}
            >
              {#if row}
                {const link = $derived(splitUrl(row.url))}
                {const used = $derived(usedRule(store.draft.rules, row))}
                <span role="gridcell" class="text-muted w-18 shrink-0 text-xs whitespace-nowrap tabular-nums">{formatTime(row.time)}</span>
                <span role="gridcell" class="min-w-0 flex-1 truncate" data-tip={row.url}
                  ><span class="font-medium">{link.host}</span><span class="text-muted">{link.rest}</span></span
                >
                <span role="gridcell" class="flex shrink-0 gap-0.5">
                  {#if isActive}
                    <button type="button" class="icon-btn" data-tip={t('Open again (Enter)')} aria-label={t('Open again')} onclick={() => open(row)}><Icon name="open" size={16} /></button>
                    <button type="button" class="icon-btn" data-tip={t('Copy link (Ctrl+C)')} aria-label={t('Copy link')} onclick={() => copy(row)}><Icon name="copy" size={16} /></button>
                    <button type="button" class="icon-btn" data-tip={t('Make a rule for this site')} aria-label={t('Make a rule for this site')} onclick={() => makeRule(row)}><Icon name="rules" size={16} /></button>
                    <button type="button" class="icon-btn" data-tip={t('Remove (Delete)')} aria-label={t('Remove from history')} onclick={() => remove(row)}><Icon name="trash" size={16} /></button>
                  {/if}
                </span>
                <span role="gridcell" class="text-muted w-24 shrink-0 truncate text-xs max-[860px]:hidden" data-tip={row.app}>{programName(row.app)}</span>
                <span role="gridcell" class="text-muted w-20 shrink-0 text-xs whitespace-nowrap">
                  {#if used?.id !== undefined}
                    {const number = $derived(numberOf(store.draft, used.id, [store.space.id, row.space]))}
                    <button
                      type="button"
                      tabindex={isActive ? 0 : -1}
                      class="bg-raised hover:text-accent -ml-1.5 rounded px-1.5 py-0.5 transition-colors duration-100"
                      data-tip={used.before ? t('{0}, which was {1} then (show the rule)', used.label, used.before) : t('{0} (show the rule)', used.label)}
                      aria-label={t('Rule {0} for {1}. Show it', number || '', used.label)}
                      onclick={() => showRule(used.id ?? '')}>{number ? t('Rule {0}', number) : t('Rule')}</button
                    >
                  {:else if used}
                    <span data-tip={used.label ? t('It was for {0}', used.label) : t('It was deleted or changed since')}>{t('Deleted rule')}</span>
                  {:else}
                    {WITHOUT_RULE[row.reason] ?? ''}
                  {/if}
                </span>
                {#if hasSpaces && isEverything}
                  {const space = $derived(spaceOfEntry(store.draft, row.space))}
                  <span role="gridcell" class="grid w-4 shrink-0" style:color={space && colorOf(space.color, store.draft.theme)} aria-label={space?.name ?? t('A deleted space')} data-tip={space ? t('In {0}', space.name) : t('In a space that was deleted')}>
                    {#if space}<SpaceIcon icon={space.icon} size={14} />{/if}
                  </span>
                {/if}
                <span role="gridcell" class="flex w-32 shrink-0 items-center gap-2 text-xs">
                  <ProgramIcon browser={store.draft.browsers[row.target]} app={row.target in store.draft.browsers ? undefined : store.draft.apps[row.target]} size={16} />
                  <span class="truncate">{targetLabel(store.draft, row.target)}</span>
                </span>
              {/if}
            </div>
          {/each}
        </div>
      {/each}
    </div>
    {#if isLoaded && total === 0}
      <p class="text-muted py-20 text-center">
        {shown.search ? t('Nothing matches “{0}”.', shown.search) : shown.space ? t('Links you open while {0} is on will show up here.', shown.space.name) : t('Links you open will show up here.')}
      </p>
    {/if}
  </div>
</div>

{#if removing}
  <Modal
    title={t('{0}: delete {1}?', formatDay(removing.day), countLinks(removing.count, shown.search !== ''))}
    onclose={() => (removing = undefined)}
    onsubmit={() => removing && removeDay(removing)}
  >
    <p class="text-muted">
      {[shown.search ? t('Only links of that day matching “{0}” are deleted.', shown.search) : t('All recorded links of that day are deleted from this computer.'), ...extent].filter(Boolean).join(gap())}
    </p>
    {#snippet actions()}<button class="btn btn-danger">{t('Delete')}</button>{/snippet}
  </Modal>
{/if}

{#if isClearing}
  <Modal title={shown.search ? t('Delete {0}?', countLinks(total, true)) : shown.space ? t('Clear the history of {0}?', shown.space.name) : t('Clear the whole history?')} onclose={() => (isClearing = false)} onsubmit={clear}>
    <p class="text-muted">{[shown.search ? t('The links matching “{0}” are deleted from this computer.', shown.search) : t('All recorded links are deleted from this computer.'), ...extent].filter(Boolean).join(gap())}</p>
    {#snippet actions()}<button class="btn btn-danger">{t('Delete')}</button>{/snippet}
  </Modal>
{/if}
