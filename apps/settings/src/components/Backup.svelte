<!-- Moves the settings to another computer or back from a file. -->
<script lang="ts">
  import { api } from '../lib/api';
  import { store } from '../lib/store.svelte';
  import type { Config, Detected, DetectedApp, Incoming } from '../lib/types';
  import ImportDialog from './ImportDialog.svelte';
  import Setting from './Setting.svelte';

  /** Same limit as `betterlink_core::transfer`. Checked before reading the file. */
  const MAX_BYTES = 4 * 1024 * 1024;

  let input = $state<HTMLInputElement>();
  let isBusy = $state(false);
  let preview = $state.raw<{ incoming: Incoming; found: { browsers: Detected[]; apps: DetectedApp[] } } | null>(null);

  async function run(action: () => Promise<void>) {
    if (isBusy) return;
    isBusy = true;
    await store.attempt(action);
    isBusy = false;
  }

  const save = () =>
    run(async () => {
      const day = new Date().toLocaleDateString('sv');
      const file = await api.exportSettings(store.draft, `betterlink-settings-${day}.json`);
      if (file) store.notify(`Saved to ${file}`);
    });

  const open = (file: File) =>
    run(async () => {
      if (file.size > MAX_BYTES) throw new Error('This file is too large to be a settings file');
      const incoming = await api.checkImport(await file.text());
      const [browsers, apps] = await Promise.all([api.detectBrowsers(), api.detectApps()]);
      preview = { incoming, found: { browsers, apps } };
    });

  function apply(config: Config) {
    store.patch(config);
    preview = null;
    store.notify('Imported. Look it over, then save.');
  }
</script>

<Setting title="Settings file" hint="Includes program locations and the sites in your rules, but no history">
  <button type="button" class="btn" aria-disabled={isBusy} onclick={() => !isBusy && input?.click()}>Import…</button>
  <button type="button" class="btn" aria-disabled={isBusy} onclick={save}>Export…</button>
  <input
    bind:this={input}
    type="file"
    accept=".json"
    class="hidden"
    aria-label="Settings file to import"
    onchange={(e) => {
      const file = e.currentTarget.files?.[0];
      // So that choosing the same file again counts as a change.
      e.currentTarget.value = '';
      if (file) void open(file);
    }}
  />
</Setting>

{#if preview}
  <ImportDialog {...preview} onclose={() => (preview = null)} onapply={apply} />
{/if}
