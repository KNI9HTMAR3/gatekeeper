<script lang="ts">
  import { tick } from 'svelte';
  import { api } from '../lib/api';
  import { newApps, removeApp, uniqueKey } from '../lib/logic';
  import { store } from '../lib/store.svelte';
  import type { DetectedApp, LinkApp } from '../lib/types';
  import AppEditor from '../components/AppEditor.svelte';
  import Icon from '../components/Icon.svelte';
  import Modal from '../components/Modal.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import ProgramIcon from '../components/ProgramIcon.svelte';
  import Segmented from '../components/Segmented.svelte';

  type When = 'offer' | 'always';
  const WHEN: { value: When; label: string }[] = [
    { value: 'offer', label: 'Offer in popup' },
    { value: 'always', label: 'Always open' },
  ];
  /** Without a site, an app is never offered. */
  const NO_SITES = 'No sites yet. Edit it to add them.';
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
  const apps = $derived(Object.entries(c.apps));
  const rulesUsing = (key: string) => c.rules.filter((r) => r.open_app === key).length;

  function commit(app: LinkApp) {
    // Browsers share the history's name column, so their keys are taken too.
    const key = editing?.key ?? uniqueKey(app.name, { ...c.browsers, ...c.apps });
    store.patch({ apps_found: true, apps: { ...c.apps, [key]: app } });
    editing = null;
  }

  function remove(key: string) {
    store.patch(removeApp(c, key));
    removing = null;
    void tick().then(() => addButton?.focus());
  }

  async function detect() {
    isDetecting = true;
    await store.attempt(async () => {
      const fresh = newApps(store.draft, await api.detectApps());
      if (fresh.length === 0) return store.notify('Every app that Gatekeeper can find is already here.');
      picked = fresh.map((d) => d.key);
      found = fresh;
    });
    isDetecting = false;
  }

  function addPicked() {
    const added = (found ?? []).filter((d) => picked.includes(d.key));
    store.patch({ apps_found: true, apps: { ...c.apps, ...Object.fromEntries(added.map((d) => [d.key, d.app])) } });
    found = null;
  }
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title="Apps" hint="Apps that can open links themselves, such as Steam or YouTube.">
      <button bind:this={addButton} type="button" class="btn" onclick={() => (editing = { key: null, app: EMPTY })}>Add manually</button>
      <button type="button" class="btn btn-primary" disabled={isDetecting} onclick={detect}>
        {isDetecting ? 'Searching…' : 'Find installed'}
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
            label="When a link fits {app.name}"
            value={app.always ? 'always' : 'offer'}
            options={WHEN}
            onchange={(when) => store.patch({ apps_found: true, apps: { ...c.apps, [key]: { ...app, always: when === 'always' } } })}
          />
          <button type="button" class="icon-btn" aria-label="Edit {app.name}" onclick={() => (editing = { key, app })}>
            <Icon name="edit" size={16} />
          </button>
          <button type="button" class="icon-btn" aria-label="Remove {app.name}" onclick={() => (rulesUsing(key) > 0 ? (removing = key) : remove(key))}>
            <Icon name="trash" size={16} />
          </button>
        </li>
      {:else}
        <li class="text-muted py-16 text-center">No apps yet. “Find installed” adds desktop apps that Gatekeeper knows and web apps from your browsers.</li>
      {/each}
    </ul>
    {#if apps.length > 0}
      <p class="text-muted mt-4 text-xs">Rules come first: a rule for a site decides even if an app always opens it.</p>
    {/if}
  </div>
</div>

{#if editing}
  <AppEditor app={editing.app} isNew={editing.key === null} onclose={() => (editing = null)} oncommit={commit} />
{/if}

{#if removing}
  {const count = $derived(rulesUsing(removing))}
  <Modal
    title="Remove {c.apps[removing]?.name}?"
    onclose={() => (removing = null)}
    onsubmit={() => removing && remove(removing)}
  >
    <p class="text-muted">{count === 1 ? 'One rule opens' : `${count} rules open`} links in it. {count === 1 ? 'It' : 'They'} will use your default browser instead.</p>
    {#snippet actions()}<button class="btn btn-danger">Remove</button>{/snippet}
  </Modal>
{/if}

{#if found}
  <Modal title="Add installed apps" onclose={() => (found = null)} onsubmit={addPicked}>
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
      <button class="btn btn-primary" disabled={picked.length === 0}>Add {picked.length}</button>
    {/snippet}
  </Modal>
{/if}
