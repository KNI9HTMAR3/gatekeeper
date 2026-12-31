<script lang="ts">
  import changelog from '../../../../CHANGELOG.md?raw';
  import logo from '../../../../assets/logo.svg?raw';
  import Details from '../components/Details.svelte';
  import NoteList from '../components/NoteList.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Section from '../components/Section.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Setting from '../components/Setting.svelte';
  import { api } from '../lib/api';
  import { formatChecked, formatDate } from '../lib/logic';
  import { REPOSITORY } from '../lib/links';
  import { parseChangelog, parseNotes } from '../lib/notes';
  import { store } from '../lib/store.svelte';
  import type { UpdateMode } from '../lib/types';

  const RELEASES = `${REPOSITORY}/releases`;
  const MODES: { value: UpdateMode; label: string; hint: string }[] = [
    { value: 'ask', label: 'Ask me', hint: 'Looks once a day and tells you. You decide when to install.' },
    { value: 'auto', label: 'Automatic', hint: 'Looks once a day and installs it while this window is closed.' },
    { value: 'off', label: 'Off', hint: 'Never looks by itself' },
  ];
  const versions = parseChangelog(changelog);

  const update = $derived(store.info?.update);
  const mode = $derived(store.draft.updates);
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader isShared title="About" hint="Gatekeeper {store.info?.version}, link router for Windows.">
      <!-- Our own file. Its two colours follow the theme. -->
      <div class="w-24 [&>svg]:block">{@html logo.replaceAll('#15181d', 'currentColor').replaceAll('#18794e', 'var(--brand)')}</div>
    </PageHeader>

    {#if update?.version}
      <section aria-label="New version" class="bg-accent-soft mb-6 rounded-lg px-5 py-4">
        <div class="flex items-center justify-between gap-6">
          <div>
            <h2 class="text-base font-semibold">Gatekeeper {update.version} is available</h2>
            <p class="text-muted text-xs">
              {#if !update.can_install}
                This copy was not installed with the setup file, so it cannot update itself.
              {:else if store.isDirty}
                Save or cancel your changes first.
              {:else}
                This window closes and opens again. Your settings and history stay.
              {/if}
            </p>
          </div>
          {#if update.can_install}
            <button type="button" class="btn btn-primary shrink-0" disabled={store.updating !== '' || store.isDirty} onclick={() => store.installUpdate()}>
              {store.updating === 'downloading' ? 'Downloading…' : 'Update now'}
            </button>
          {:else}
            <button type="button" class="btn btn-primary shrink-0" onclick={() => store.attempt(() => api.openLink(RELEASES))}>Open download page</button>
          {/if}
        </div>
        {#if update.notes.trim()}
          <div class="mt-4 max-h-60 overflow-y-auto"><NoteList notes={parseNotes(update.notes)} /></div>
        {/if}
      </section>
    {/if}

    <Section title="Updates">
      <Setting title="When there is a new version" hint={MODES.find((m) => m.value === mode)?.hint}>
        <Segmented label="When there is a new version" value={mode} options={MODES} onchange={(updates) => store.patch({ updates })} />
      </Setting>
      <Setting title="Check now" hint={formatChecked(update?.checked_at ?? 0)}>
        <button type="button" class="btn" disabled={store.updating !== ''} onclick={() => store.checkUpdate()}>{store.updating === 'checking' ? 'Checking…' : 'Check'}</button>
      </Setting>
    </Section>
    <Details />

    <h2 class="border-line font-display border-t pt-8 pb-2 text-xl font-semibold">What’s new</h2>
    {#each versions as entry (entry.version)}
      <section class="border-line grid grid-cols-[132px_1fr] gap-x-8 border-b py-6 last:border-b-0 max-[860px]:grid-cols-1 max-[860px]:gap-y-3">
        <div>
          <h3 class="font-display text-lg leading-tight font-semibold tabular-nums">{entry.version}</h3>
          <p class="text-muted text-xs">{formatDate(entry.date)}</p>
          {#if entry.version === store.info?.version}
            <span class="bg-accent-soft text-accent mt-2 inline-block rounded px-1.5 py-0.5 text-xs font-semibold">Installed</span>
          {/if}
        </div>
        <NoteList notes={entry.notes} />
      </section>
    {/each}
  </div>
</div>
