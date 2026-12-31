<script lang="ts">
  import { api } from '../lib/api';
  import { labelOf, newlyDetected, profileOf, removeBrowser, uniqueKey, usageOf } from '../lib/logic';
  import { withBrowsers, withoutBrowserIn } from '../lib/spaces';
  import { loadIcons } from '../lib/programIcons.svelte';
  import { store } from '../lib/store.svelte';
  import type { Browser, Detected } from '../lib/types';
  import ProgramIcon from '../components/ProgramIcon.svelte';
  import BrowserSelect from '../components/BrowserSelect.svelte';
  import Icon from '../components/Icon.svelte';
  import Modal from '../components/Modal.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import UnusedList from '../components/UnusedList.svelte';

  /** `key` is null for a new browser. */
  let editing = $state<{ key: string | null; name: string; command: string; args: string } | null>(null);
  let removing = $state<{ key: string; replacement: string } | null>(null);
  let found = $state.raw<Detected[] | null>(null);
  let picked = $state<string[]>([]);
  let isDetecting = $state(false);

  const both = (names: string[]) => new Intl.ListFormat('en').format(names);
  const c = $derived(store.draft);
  const hasSpaces = $derived(c.spaces.length > 0);
  const isUsed = (key: string) => !store.own.unused_browsers.includes(key);
  const keys = $derived(Object.keys(c.browsers).filter(isUsed));
  const unused = $derived(Object.entries(c.browsers).filter(([key]) => !isUsed(key)));

  function edit(key: string | null) {
    const b = key === null ? undefined : c.browsers[key];
    editing = {
      key,
      name: key === null ? '' : labelOf(c, key),
      command: b?.command ?? '',
      args: b?.args.join('\n') ?? '',
    };
  }

  function commitEdit() {
    if (!editing) return;
    const name = editing.name.trim();
    const key = editing.key ?? uniqueKey(name, c.browsers);
    const browser: Browser = {
      ...c.browsers[key],
      command: editing.command.trim().replace(/^"(.*)"$/, '$1'),
      args: editing.args.split('\n').map((a) => a.trim()).filter(Boolean),
      display_name: name,
    };
    if (editing.key === null) store.draft = withBrowsers(c, store.space.id, { [key]: browser });
    else store.patch({ browsers: { ...c.browsers, [key]: browser } });
    editing = null;
  }

  function remove(key: string) {
    const usage = usageOf(c, key);
    const others = Object.keys(c.browsers).filter((k) => k !== key);
    const isElsewhere = hasSpaces && usage.usedIn.length > 0;
    if (usage.defaultIn.length === 0 && usage.rules === 0 && !isElsewhere) return store.patch(removeBrowser(c, key, ''));
    const { default_browser } = store.own;
    removing = { key, replacement: others.find((k) => k === default_browser) ?? others.find(isUsed) ?? others[0] ?? '' };
  }

  function use(key: string) {
    store.setOwn({ unused_browsers: store.own.unused_browsers.filter((k) => k !== key) });
  }

  async function detect() {
    isDetecting = true;
    await store.attempt(async () => {
      const fresh = newlyDetected(store.draft, await api.detectBrowsers());
      if (fresh.length === 0) return store.notify('Every installed browser and profile is already here.');
      picked = fresh.map((d) => d.key);
      found = fresh;
      void loadIcons({ browsers: Object.fromEntries(fresh.map((d) => [d.key, d.browser])), apps: {} });
    });
    isDetecting = false;
  }

  function addPicked() {
    const added = (found ?? []).filter((d) => picked.includes(d.key));
    store.draft = withBrowsers(c, store.space.id, Object.fromEntries(added.map((d) => [d.key, d.browser])));
    found = null;
  }
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title="Browsers" hint={hasSpaces ? 'Those you use in this space.' : 'Browsers, profiles and other programs that can open links.'}>
      <button type="button" class="btn" onclick={() => edit(null)}>Add manually</button>
      <button type="button" class="btn btn-primary" disabled={isDetecting} onclick={detect}>
        {isDetecting ? 'Searching…' : 'Find installed'}
      </button>
    </PageHeader>

    <ul>
      {#each keys as key (key)}
        {const browser = $derived(c.browsers[key])}
        {const isDefault = $derived(store.own.default_browser === key)}
        {#if browser}
          <li class="border-line group hover:bg-hover -mx-3 flex h-13 items-center gap-3 border-b px-3">
            <ProgramIcon {browser} size={20} />
            <div class="min-w-0 flex-1">
              <p class="truncate font-medium">{labelOf(c, key)}</p>
              <p class="text-muted truncate font-mono text-xs" data-tip={browser.command}>{profileOf(browser)}</p>
            </div>
            {#if isDefault}
              <span class="text-accent text-xs font-semibold">Default</span>
            {:else}
              <button
                type="button"
                class="text-muted hover:text-text text-xs opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                onclick={() => store.setOwn({ default_browser: key })}>Make default</button
              >
            {/if}
            <button type="button" class="icon-btn" aria-label="Edit {labelOf(c, key)}" onclick={() => edit(key)}>
              <Icon name="edit" size={16} />
            </button>
            {#if !hasSpaces}
              <button type="button" class="icon-btn" aria-label="Remove {labelOf(c, key)}" onclick={() => remove(key)}>
                <Icon name="trash" size={16} />
              </button>
            {:else}
              <button
                type="button"
                class="icon-btn aria-disabled:opacity-30"
                aria-label="Do not use {labelOf(c, key)} in {store.space.name}"
                aria-disabled={isDefault}
                data-tip={isDefault ? 'Choose another default browser first' : `Do not use in ${store.space.name}`}
                onclick={() => (store.draft = withoutBrowserIn(c, store.space.id, key))}
              >
                <Icon name="close" size={16} />
              </button>
            {/if}
          </li>
        {/if}
      {:else}
        <li class="text-muted py-16 text-center">No browsers yet. “Find installed” adds yours, with their profiles.</li>
      {/each}
    </ul>
    <UnusedList items={unused} nameOf={(key) => labelOf(c, key)} onuse={use} onremove={remove}>
      {#snippet icon(browser)}<ProgramIcon {browser} size={20} />{/snippet}
    </UnusedList>
  </div>
</div>

{#if editing}
  <Modal title={editing.key === null ? 'Add a browser' : 'Edit browser'} onclose={() => (editing = null)} onsubmit={commitEdit}>
    <div class="grid gap-3">
      <label class="grid gap-1"><span class="font-medium">Name</span>
        <input class="field" required maxlength="60" bind:value={editing.name} /></label>
      <label class="grid gap-1"><span class="font-medium">Program</span>
        <input class="field font-mono text-xs" required spellcheck="false" placeholder="C:\Program Files\…\browser.exe" bind:value={editing.command} /></label>
      <label class="grid gap-1"><span class="font-medium">Arguments</span>
        <textarea class="field font-mono text-xs" rows="3" spellcheck="false" placeholder="--profile-directory=Default" bind:value={editing.args}></textarea>
        <span class="text-muted text-xs">One per line. The link is added at the end.</span></label>
    </div>
    {#snippet actions()}<button class="btn btn-primary">{editing?.key === null ? 'Add' : 'Apply'}</button>{/snippet}
  </Modal>
{/if}

{#if removing}
  {const usage = $derived(usageOf(c, removing.key))}
  <Modal
    title="Remove {labelOf(c, removing.key)}?"
    onclose={() => (removing = null)}
    onsubmit={() => {
      if (removing) store.patch(removeBrowser(c, removing.key, removing.replacement));
      removing = null;
    }}
  >
    <p class="text-muted mb-3">
      It is {[
        usage.defaultIn.length > 0 && (hasSpaces ? `the default browser of ${both(usage.defaultIn)}` : 'the default browser'),
        usage.rules > 0 && `used by ${usage.rules} ${usage.rules === 1 ? 'rule' : 'rules'}`,
        hasSpaces && usage.usedIn.length > 0 && `in use in ${both(usage.usedIn)}`,
      ]
        .filter(Boolean)
        .join(', ')}. {hasSpaces ? 'This removes it from all spaces. ' : ''}Choose what takes over.
    </p>
    <BrowserSelect
      value={removing.replacement}
      exclude={removing.key}
      isForAll
      label="Replacement"
      onchange={(key) => removing && (removing.replacement = key)}
    />
    {#snippet actions()}<button class="btn btn-danger">Remove</button>{/snippet}
  </Modal>
{/if}

{#if found}
  <Modal title="Add installed browsers" onclose={() => (found = null)} onsubmit={addPicked}>
    <ul>
      {#each found as d (d.key)}
        <li>
          <label class="hover:bg-hover -mx-2 flex h-9 items-center gap-3 rounded-md px-2">
            <input type="checkbox" class="accent-accent size-4" value={d.key} bind:group={picked} />
            <ProgramIcon browser={d.browser} />
            <span class="truncate">{d.browser.display_name || d.key}</span>
          </label>
        </li>
      {/each}
    </ul>
    {#snippet actions()}
      <button class="btn btn-primary" disabled={picked.length === 0}>Add {picked.length}</button>
    {/snippet}
  </Modal>
{/if}
