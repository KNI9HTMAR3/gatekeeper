<script lang="ts">
  import { t } from '../lib/i18n';
  import { onDestroy, untrack } from 'svelte';
  import { api } from '../lib/api';
  import { cleanApp, parseSites } from '../lib/logic';
  import { store } from '../lib/store.svelte';
  import type { LinkApp } from '../lib/types';
  import Modal from './Modal.svelte';
  import Segmented from './Segmented.svelte';
  let {
    app,
    isNew,
    onclose,
    oncommit,
  }: { app: LinkApp; isNew: boolean; onclose: () => void; oncommit: (app: LinkApp) => void } = $props();

  const KINDS: { value: 'link' | 'program'; label: string }[] = [
    { value: 'link', label: t('With its own link') },
    { value: 'program', label: t('As a program') },
  ];
  // A private copy, so that Cancel leaves the app as it was.
  let kind = $state<'link' | 'program'>(untrack(() => (app.command ? 'program' : 'link')));
  let edited = $state(
    untrack(() => ({
      name: app.name,
      sites: app.sites.join('\n'),
      link: app.link ?? '',
      command: app.command ?? '',
      args: (app.args ?? []).join('\n'),
      shortcut: app.shortcut ?? '',
    })),
  );
  let problem = $state('');

  let isChecking = false;
  let isClosed = false;
  onDestroy(() => (isClosed = true));

  async function submit() {
    if (isChecking) return;
    isChecking = true;
    const { sites, args, ...fields } = $state.snapshot(edited);
    const next = cleanApp({ ...app, ...fields, sites: parseSites(sites), args: args.split('\n') }, kind === 'program');
    await store.attempt(async () => {
      const isUnfinished = kind === 'program' && !next.command;
      problem = isUnfinished ? t('Enter the program to start') : ((await api.checkApp(next)) ?? '');
      if (!problem && !isClosed) oncommit(next);
    });
    isChecking = false;
  }
</script>

<Modal title={isNew ? t('Add an app') : t('Edit {0}', app.name)} {onclose} onsubmit={submit}>
  <div class="grid gap-3.5">
    <div class="grid grid-cols-[1fr_72px] gap-3">
      <label class="grid gap-1"><span class="font-medium">{t('Name')}</span>
        <input class="field" required maxlength="40" placeholder="Steam" bind:value={edited.name} /></label>
      <label class="grid gap-1"><span class="font-medium">{t('Key')}</span>
        <input
          class="field text-center"
          maxlength="1"
          placeholder={t('Auto')}
          data-tip={t('A letter or digit that picks it in the popup')}
          value={edited.shortcut}
          oninput={(e) => (edited.shortcut = e.currentTarget.value = e.currentTarget.value.replace(/[^a-z0-9]/gi, '').toUpperCase())}
        /></label>
    </div>
    <label class="grid gap-1"><span class="font-medium">{t('Sites it can open')}</span>
      <textarea class="field" rows="3" required spellcheck="false" placeholder="store.steampowered.com" bind:value={edited.sites}></textarea>
      <span class="text-muted text-xs">{t('One per line. Add a path, like discord.com/channels, to cover only part of a site.')}</span></label>
    <div class="grid justify-items-start gap-1.5"><span class="font-medium">{t('How to open it')}</span>
      <Segmented label={t('How to open it')} value={kind} options={KINDS} onchange={(value) => (kind = value)} /></div>
    {#if kind === 'link'}
      <label class="grid gap-1"><span class="font-medium">{t('App link')}</span>
        <input class="field font-mono text-xs" spellcheck="false" placeholder={'steam://openurl/{url}'} bind:value={edited.link} />
        <span class="text-muted text-xs">
          {t('{0} is the whole link, {1} what follows the site, and {2}, {3}… single parts of the path.', '{url}', '{path}', '{1}', '{2}')}
        </span></label>
    {:else}
      <label class="grid gap-1"><span class="font-medium">{t('Program')}</span>
        <input class="field font-mono text-xs" spellcheck="false" placeholder="C:\Program Files\…\app.exe" bind:value={edited.command} /></label>
      <label class="grid gap-1"><span class="font-medium">{t('Arguments')}</span>
        <textarea class="field font-mono text-xs" rows="2" spellcheck="false" bind:value={edited.args}></textarea>
        <span class="text-muted text-xs">{t('One per line. The link is added at the end, or put where you write {0}.', '{url}')}</span></label>
    {/if}
    {#if problem}<p class="text-danger text-xs select-text" role="alert">{problem}</p>{/if}
  </div>
  {#snippet actions()}<button class="btn btn-primary">{isNew ? t('Add') : t('Apply')}</button>{/snippet}
</Modal>
