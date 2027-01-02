<script lang="ts">
  import { t } from '../lib/i18n';
  import changelog from '../../../../CHANGELOG.md?raw';
  import { aboutLogo } from '../lib/logo';
  import Details from '../components/Details.svelte';
  import Modal from '../components/Modal.svelte';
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
    { value: 'ask', label: t('Ask me'), hint: t('Looks once a day and tells you. You decide when to install.') },
    { value: 'auto', label: t('Automatic'), hint: t('Looks once a day and installs it while this window is closed.') },
    { value: 'off', label: t('Off'), hint: t('Never looks by itself') },
  ];
  const [newest] = parseChangelog(changelog);
  let areNotesOpen = $state(false);

  const update = $derived(store.info?.update);
  const mode = $derived(store.draft.updates);
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader isShared title={t('About')} hint={t('Betterlink {0}, link router for Windows.', store.info?.version)}>
      <!-- Our own file. -->
      <div class="w-36 [&>svg]:block">{@html aboutLogo}</div>
    </PageHeader>

    {#if update?.version}
      <section aria-label={t('New version')} class="bg-accent-soft mb-6 rounded-lg px-5 py-4">
        <div class="flex items-center justify-between gap-6">
          <div>
            <h2 class="text-base font-semibold">{t('Betterlink {0} is available', update.version)}</h2>
            <p class="text-muted text-xs">
              {#if !update.can_install}
                {t('This copy was not installed with the setup file, so it cannot update itself.')}
              {:else if store.isDirty}
                {t('Save or cancel your changes first.')}
              {:else}
                {t('This window closes and opens again. Your settings and history stay.')}
              {/if}
            </p>
          </div>
          {#if update.can_install}
            <button type="button" class="btn btn-primary shrink-0" disabled={store.updating !== '' || store.isDirty} onclick={() => store.installUpdate()}>
              {store.updating === 'downloading' ? t('Downloading…') : t('Update now')}
            </button>
          {:else}
            <button type="button" class="btn btn-primary shrink-0" onclick={() => store.attempt(() => api.openLink(RELEASES))}>{t('Open download page')}</button>
          {/if}
        </div>
        {#if update.notes.trim()}
          <div class="mt-4 max-h-60 overflow-y-auto"><NoteList notes={parseNotes(update.notes)} /></div>
        {/if}
      </section>
    {/if}

    <Section title={t('Updates')}>
      <Setting title={t('When there is a new version')} hint={MODES.find((m) => m.value === mode)?.hint}>
        <Segmented label={t('When there is a new version')} value={mode} options={MODES} onchange={(updates) => store.patch({ updates })} />
      </Setting>
      <Setting title={t('Check now')} hint={formatChecked(update?.checked_at ?? 0)}>
        <button type="button" class="btn" disabled={store.updating !== ''} onclick={() => store.checkUpdate()}>{store.updating === 'checking' ? t('Checking…') : t('Check')}</button>
      </Setting>
      {#if newest}
        <Setting title={t('What’s new')} hint={t('Version {0}, {1}', newest.version, formatDate(newest.date))}>
          <button type="button" class="btn" onclick={() => (areNotesOpen = true)}>{t('Show changes')}</button>
        </Setting>
      {/if}
    </Section>
    <Details />
  </div>
</div>

{#if areNotesOpen && newest}
  <Modal title={t('What’s new in {0}', newest.version)} closeLabel="Close" isWide onclose={() => (areNotesOpen = false)} onsubmit={() => (areNotesOpen = false)}>
    <NoteList notes={newest.notes} />
  </Modal>
{/if}
