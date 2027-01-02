<script lang="ts">
  import { many, t } from '../lib/i18n';
  import { tick } from 'svelte';
  import { api } from '../lib/api';
  import { newApps, removeApp, uniqueKey } from '../lib/logic';
  import { withApps } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import type { DetectedApp, LinkApp } from '../lib/types';
  import AppEditor from '../components/AppEditor.svelte';
  import Icon from '../components/Icon.svelte';
  import Modal from '../components/Modal.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import ProgramIcon from '../components/ProgramIcon.svelte';
  import Segmented from '../components/Segmented.svelte';
  import UnusedList from '../components/UnusedList.svelte';

  type When = 'offer' | 'always';
  const WHEN: { value: When; label: string }[] = [
    { value: 'offer', label: t('Offer in popup') },
    { value: 'always', label: t('Always open') },
  ];
  /** Without a site, an app is never offered. */
  const NO_SITES = t('No sites yet. Edit it to add them.');
  const EMPTY: LinkApp = { name: '', sites: [], always: false };

  /** `key` is null for a new app. */
  let editing = $state.raw<{ key: string | null; app: LinkApp } | null>(null);
  let removing = $state<string | null>(null);
  let found = $state.raw<DetectedApp[] | null>(null);
  let picked = $state<string[]>([]);
  let isDetecting = $state(false);

  /** Takes the focus when the button that had it is gone. */
  let addButton = $state<HTMLElement>();

  const c = $derived(store.draft);
  const hasSpaces = $derived(c.spaces.length > 0);
  const isUsed = (key: string) => !store.own.unused_apps.includes(key);
  const apps = $derived(Object.entries(c.apps).filter(([key]) => isUsed(key)));
  const unused = $derived(Object.entries(c.apps).filter(([key]) => !isUsed(key)));
  const rulesUsing = (key: string) => c.rules.filter((r) => r.open_app === key).length;

  function commit(app: LinkApp) {
    // Browsers share the history's name column, so their keys are taken too.
    const key = editing?.key ?? uniqueKey(app.name, { ...c.browsers, ...c.apps });
    if (editing?.key === null) store.draft = withApps(c, store.space.id, { [key]: app });
    else store.patch({ apps_found: true, apps: { ...c.apps, [key]: app } });
    editing = null;
  }

  function setUsed(key: string, isWanted: boolean) {
    const others = store.own.unused_apps.filter((k) => k !== key);
    store.patch({ apps_found: true });
    store.setOwn({ unused_apps: isWanted ? others : [...others, key] });
  }

  function setAlways(key: string, isAlways: boolean) {
    const others = store.own.always_apps.filter((k) => k !== key);
    store.patch({ apps_found: true });
    store.setOwn({ always_apps: isAlways ? [...others, key] : others });
  }

  const mayRemove = (key: string) => (rulesUsing(key) > 0 || hasSpaces ? (removing = key) : remove(key));

  function remove(key: string) {
    store.patch(removeApp(c, key));
    removing = null;
    void tick().then(() => addButton?.focus());
  }

  async function detect() {
    isDetecting = true;
    await store.attempt(async () => {
      const fresh = newApps(store.draft, await api.detectApps());
      if (fresh.length === 0) return store.notify(t('Every app that Betterlink can find is already here.'));
      picked = fresh.map((d) => d.key);
      found = fresh;
    });
    isDetecting = false;
  }

  function addPicked() {
    const added = (found ?? []).filter((d) => picked.includes(d.key));
    store.draft = withApps(c, store.space.id, Object.fromEntries(added.map((d) => [d.key, d.app])));
    found = null;
  }
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title={t('Apps')} hint={hasSpaces ? t('Those you use in this space.') : t('Apps that can open links themselves, such as Steam or YouTube.')}>
      <button bind:this={addButton} type="button" class="btn" onclick={() => (editing = { key: null, app: EMPTY })}>{t('Add manually')}</button>
      <button type="button" class="btn btn-primary" disabled={isDetecting} onclick={detect}>
        {isDetecting ? t('Searching…') : t('Find installed')}
      </button>
    </PageHeader>

    <ul>
      {#each apps as [key, app] (key)}
        <li class="border-line hover:bg-hover -mx-3 flex min-h-15 items-center gap-3 border-b px-3 py-2">
          <ProgramIcon {app} size={24} />
          <div class="min-w-0 flex-1">
            <p class="truncate font-medium">{app.name}</p>
            <p class="text-muted truncate text-xs" data-tip={app.sites.join('\n')}>{app.sites.join(', ') || NO_SITES}</p>
          </div>
          <Segmented
            label={t('When a link fits {0}', app.name)}
            value={store.own.always_apps.includes(key) ? 'always' : 'offer'}
            options={WHEN}
            onchange={(when) => setAlways(key, when === 'always')}
          />
          <button type="button" class="icon-btn" aria-label={t('Edit {0}', app.name)} onclick={() => (editing = { key, app })}>
            <Icon name="edit" size={16} />
          </button>
          {#if hasSpaces}
            <button type="button" class="icon-btn" aria-label={t('Do not use {0} in {1}', app.name, store.space.name)} data-tip={t('Do not use in {0}', store.space.name)} onclick={() => setUsed(key, false)}>
              <Icon name="close" size={16} />
            </button>
          {:else}
            <button type="button" class="icon-btn" aria-label={t('Remove {0}', app.name)} onclick={() => mayRemove(key)}>
              <Icon name="trash" size={16} />
            </button>
          {/if}
        </li>
      {:else}
        <li class="text-muted py-16 text-center">{t('No apps yet. “Find installed” adds desktop apps that Betterlink knows and web apps from your browsers.')}</li>
      {/each}
    </ul>
    {#if apps.length > 0}
      <p class="text-muted mt-4 text-xs">{t('Rules come first: a rule for a site decides even if an app always opens it.')}</p>
    {/if}
    <UnusedList items={unused} nameOf={(key) => c.apps[key]?.name ?? key} onuse={(key) => setUsed(key, true)} onremove={mayRemove}>
      {#snippet icon(app)}<ProgramIcon {app} size={20} />{/snippet}
    </UnusedList>
  </div>
</div>

{#if editing}
  <AppEditor app={editing.app} isNew={editing.key === null} onclose={() => (editing = null)} oncommit={commit} />
{/if}

{#if removing}
  {const count = $derived(rulesUsing(removing))}
  <Modal
    title={t('Remove {0}?', c.apps[removing]?.name)}
    onclose={() => (removing = null)}
    onsubmit={() => removing && remove(removing)}
  >
    <p class="text-muted">
      {hasSpaces ? t('This removes it from all spaces.') : ''}
      {#if count > 0}{many('One rule opens links in it and will use your default browser instead.|{0} rules open links in it and will use your default browser instead.', count)}{/if}
    </p>
    {#snippet actions()}<button class="btn btn-danger">{t('Remove')}</button>{/snippet}
  </Modal>
{/if}

{#if found}
  <Modal title={t('Add installed apps')} onclose={() => (found = null)} onsubmit={addPicked}>
    <ul>
      {#each found as d (d.key)}
        <li>
          <label class="hover:bg-hover -mx-2 flex min-h-9 items-center gap-3 rounded-md px-2 py-1">
            <input type="checkbox" class="accent-accent size-4" value={d.key} bind:group={picked} />
            <span class="font-medium">{d.app.name}</span>
            <span class="text-muted min-w-0 truncate text-xs">{d.app.sites.join(', ') || NO_SITES}</span>
          </label>
        </li>
      {/each}
    </ul>
    {#snippet actions()}
      <button class="btn btn-primary" disabled={picked.length === 0}>{t('Add {0}', picked.length)}</button>
    {/snippet}
  </Modal>
{/if}
