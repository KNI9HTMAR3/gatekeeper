<script lang="ts">
  import license from '../../../../LICENSE?raw';
  import { api } from '../lib/api';
  import { REPOSITORY } from '../lib/links';
  import { store } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import Section from './Section.svelte';
  import Setting from './Setting.svelte';

  let isLicenseOpen = $state(false);
  let notices = $state<string | null>(null);
  let report = $state<string | null>(null);

  /** Single line breaks only wrap the text; empty lines part paragraphs. */
  const paragraphs = license.trim().split(/\r?\n\s*\r?\n/);

  const show = () => store.attempt(async () => (report = await api.diagnostics()));

  /** Loaded on demand: it is larger than the rest of the app. */
  const showNotices = () =>
    store.attempt(async () => (notices = (await import('../../../../THIRD-PARTY-NOTICES.txt?raw')).default));

  async function copy() {
    const text = report ?? '';
    if (!(await store.attempt(() => navigator.clipboard.writeText(text)))) return;
    report = null;
    store.notify('Report copied');
  }
</script>

<Section title="Betterlink">
  <Setting title="GitHub" hint="Source code, all versions and a place to report problems">
    <button type="button" class="btn" data-tip={REPOSITORY} onclick={() => store.attempt(() => api.openLink(REPOSITORY))}><Icon name="open" size={16} />Open on GitHub</button>
  </Setting>
  <Setting title="Licence" hint="Free and open source, © 2026 KNI9HTMAR3">
    <button type="button" class="btn" onclick={() => (isLicenseOpen = true)}>MIT licence</button>
  </Setting>
  <Setting title="Included software" hint="Open-source projects that Betterlink is built with, and their licences">
    <button type="button" class="btn" onclick={showNotices}>Show notices</button>
  </Setting>
  <Setting title="Problem report" hint="Technical details to paste into a bug report. You see them before anything is copied.">
    <button type="button" class="btn" onclick={show}>Show report</button>
  </Setting>
</Section>

{#if isLicenseOpen}
  <Modal title="Licence" closeLabel="Close" isWide onclose={() => (isLicenseOpen = false)} onsubmit={() => (isLicenseOpen = false)}>
    <div class="text-muted space-y-3 select-text">
      {#each paragraphs as text (text)}<p>{text}</p>{/each}
    </div>
  </Modal>
{/if}

{#if notices !== null}
  <Modal title="Included software" closeLabel="Close" isWide onclose={() => (notices = null)} onsubmit={() => (notices = null)}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (so that the keyboard can scroll it) -->
    <pre
      tabindex="0"
      role="region"
      aria-label="Notices"
      class="bg-bg border-line h-[46vh] overflow-y-auto rounded-md border p-3 font-mono text-xs wrap-anywhere whitespace-pre-wrap select-text">{notices}</pre>
  </Modal>
{/if}

{#if report !== null}
  <Modal title="Problem report" isWide onclose={() => (report = null)} onsubmit={copy}>
    <p class="text-muted mb-3">Links, sites, program names and your user name are left out. Nothing is sent anywhere.</p>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (so that the keyboard can scroll it) -->
    <pre
      tabindex="0"
      role="region"
      aria-label="Report"
      class="bg-bg border-line max-h-80 overflow-y-auto rounded-md border p-3 font-mono text-xs wrap-anywhere whitespace-pre-wrap select-text">{report}</pre>
    {#snippet actions()}<button class="btn btn-primary">Copy</button>{/snippet}
  </Modal>
{/if}
