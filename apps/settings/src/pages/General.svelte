<script lang="ts">
  import { store } from '../lib/store.svelte';
  import type { ClickAction, Theme } from '../lib/types';
  import Backup from '../components/Backup.svelte';
  import BrowserSelect from '../components/BrowserSelect.svelte';
  import HotkeyField from '../components/HotkeyField.svelte';
  import SpaceSettings from '../components/SpaceSettings.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Section from '../components/Section.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Setting from '../components/Setting.svelte';
  import Toggle from '../components/Toggle.svelte';

  const CLICK: { value: ClickAction; label: string }[] = [
    { value: 'rules', label: 'Follow rules' },
    { value: 'popup_only', label: 'Ask' },
    { value: 'popup_fallback', label: 'Ask, else follow rules' },
  ];
  const THEMES: { value: Theme; label: string }[] = [
    { value: 'dark', label: 'Dark' },
    { value: 'light', label: 'Light' },
  ];
  const MAX_HISTORY = 1_000_000;

  const c = $derived(store.draft);
  const info = $derived(store.info);

  function setParams(text: string) {
    const params = [...new Set(text.split(/[\s,]+/).filter(Boolean))];
    store.patch({ strip_params: { ...c.strip_params, params } });
  }

  function setLimit(input: HTMLInputElement) {
    const wanted = Math.round(input.valueAsNumber);
    const max_entries = Number.isFinite(wanted) ? Math.min(Math.max(wanted, 1), MAX_HISTORY) : c.history.max_entries;
    input.valueAsNumber = max_entries;
    store.patch({ history: { ...c.history, max_entries } });
  }
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title="General" hint="What happens when you click a link anywhere in Windows." />

    {#if info && !(info.registered && info.is_default)}
      <div class="bg-accent-soft mb-6 flex items-center justify-between gap-6 rounded-lg px-4 py-3">
        <div>
          <p class="font-semibold">Windows does not send links here yet</p>
          <p class="text-muted text-xs">
            Choose Gatekeeper for HTTP and HTTPS in Windows Settings.
          </p>
        </div>
        <button type="button" class="btn btn-primary" onclick={() => store.connect()}>Open Windows Settings</button>
      </div>
    {/if}

    {#key store.space.id}<SpaceSettings space={store.space} />{/key}

    <Section title="Links">
      <Setting title="Default browser" hint="Used when no rule matches">
        <BrowserSelect
          value={store.own.default_browser}
          label="Default browser"
          onchange={(default_browser) => store.setOwn({ default_browser })}
        />
      </Setting>
      <Setting title="On click" hint={store.own.popup_enabled ? '' : 'Asking needs the popup turned on'}>
        <Segmented
          label="On click"
          value={store.own.default_click_action}
          options={CLICK}
          disabled={!store.own.popup_enabled}
          onchange={(default_click_action) => store.setOwn({ default_click_action })}
        />
      </Setting>
    </Section>

    {#if c.spaces.length > 0}
      <h2 class="border-line font-display mt-8 border-t pt-7 text-lg font-semibold">All spaces</h2>
      <p class="text-muted mb-4">The same whichever one is on.</p>
    {/if}
    <Section title="Privacy">
      <Setting title="Skip redirect pages" hint="Goes straight to the link behind pages like l.facebook.com, and past any warning they show">
        <Toggle checked={c.skip_redirects} label="Skip redirect pages" onchange={(skip_redirects) => store.patch({ skip_redirects })} />
      </Setting>
      <Setting title="Remove tracking from links" hint="Deletes these parameters before opening">
        <Toggle
          checked={c.strip_params.enabled}
          label="Remove tracking from links"
          onchange={(enabled) => store.patch({ strip_params: { ...c.strip_params, enabled } })}
        />
      </Setting>
      {#if c.strip_params.enabled}
        <textarea
          class="field mb-3 w-full font-mono text-xs"
          rows="2"
          spellcheck="false"
          aria-label="Parameters to remove. A star matches any ending."
          value={c.strip_params.params.join(', ')}
          onchange={(e) => setParams(e.currentTarget.value)}
        ></textarea>
      {/if}
      <Setting title="Keep a history" hint="Stored only on this computer">
        {#if c.history.enabled}
          <label class="text-muted flex items-center gap-2">
            up to
            <input
              type="number"
              min="1"
              max={MAX_HISTORY}
              class="field w-24"
              value={c.history.max_entries}
              onchange={(e) => setLimit(e.currentTarget)}
            />
            links
          </label>
        {/if}
        <Toggle
          checked={c.history.enabled}
          label="Keep a history"
          onchange={(enabled) => store.patch({ history: { ...c.history, enabled } })}
        />
      </Setting>
    </Section>

    <Section title="App">
      <Setting title="Route links" hint="Turn off to pause: every link then goes straight to your default browser, without rules or the popup">
        <Toggle checked={!c.paused} label="Route links" onchange={() => store.togglePause()} />
      </Setting>
      <Setting title="Theme">
        <Segmented label="Theme" value={c.theme} options={THEMES} onchange={(theme) => store.patch({ theme })} />
      </Setting>
      <Setting title="Start with Windows" hint="Keeps the popup ready. Links work either way.">
        <Toggle checked={info?.autostart ?? false} label="Start with Windows" onchange={(on) => store.setAutostart(on)} />
      </Setting>
      {#if c.spaces.length > 0 || c.next_space_key}
        <Setting title="Switch to the next space" hint="A key that works in every program">
          <HotkeyField value={c.next_space_key} purpose="next_space" other={c.copied_link_key} label="Key for the next space" onchange={(next_space_key) => store.patch({ next_space_key })} />
        </Setting>
      {/if}
      <Backup />
    </Section>
  </div>
</div>
