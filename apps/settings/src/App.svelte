<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount, tick, untrack } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import Icon from './components/Icon.svelte';
  import Modal from './components/Modal.svelte';
  import SaveBar from './components/SaveBar.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import Setup from './components/Setup.svelte';
  import Titlebar from './components/Titlebar.svelte';
  import Toast from './components/Toast.svelte';
  import Tooltip from './components/Tooltip.svelte';
  import { api } from './lib/api';
  import { labelOf } from './lib/logic';
  import { PAGES } from './lib/pages';
  import { loadIcons } from './lib/programIcons.svelte';
  import { store } from './lib/store.svelte';
  import type { Page } from './lib/types';
  import About from './pages/About.svelte';
  import Apps from './pages/Apps.svelte';
  import Browsers from './pages/Browsers.svelte';
  import General from './pages/General.svelte';
  import History from './pages/History.svelte';
  import Popup from './pages/Popup.svelte';
  import Rules from './pages/Rules.svelte';

  const COLLAPSED_KEY = 'sidebar-collapsed';
  /** Difference between the wide and the narrow sidebar, in pixels. */
  const SLIDE = 144;
  const views = { general: General, browsers: Browsers, apps: Apps, popup: Popup, rules: Rules, history: History, about: About };
  const View = $derived(views[store.page]);
  let main = $state<HTMLElement>();
  let isSearching = $state(false);
  let isClosing = $state(false);
  let isCollapsed = $state(localStorage.getItem(COLLAPSED_KEY) === '1');

  onMount(async () => {
    await getCurrentWindow().onCloseRequested((event) => {
      if (!store.isDirty) return;
      event.preventDefault();
      isClosing = true;
    });
    // Sent when a notification is clicked while this window is open.
    await listen<Page>('show-page', ({ payload }) => {
      if (!document.querySelector('dialog[open]')) store.page = payload;
    });
    await store.load();
    // The window starts hidden, so that it never shows an empty page.
    requestAnimationFrame(async () => {
      await getCurrentWindow().show();
      await getCurrentWindow().setFocus();
    });
  });

  $effect(() => {
    if (store.info) document.documentElement.dataset.theme = store.draft.theme;
  });

  $effect(() => {
    if (store.info) void loadIcons(store.draft);
  });

  // Checked here because the sidebar shows problems on every page.
  const rules = $derived(store.info ? store.draft.rules : null);
  $effect(() => {
    if (!rules) return;
    const checked = rules;
    untrack(() =>
      api.checkRules(checked).then(
        (found) => checked === store.draft.rules && (store.problems = found),
        (e: unknown) => store.notify(String(e), true),
      ),
    );
  });

  async function saveAndClose() {
    isClosing = false;
    await store.save();
    // Still dirty means it failed, which the page explains.
    if (!store.isDirty) await getCurrentWindow().destroy();
  }

  async function toggleSidebar() {
    isCollapsed = !isCollapsed;
    localStorage.setItem(COLLAPSED_KEY, isCollapsed ? '1' : '0');
    if (prefersReducedMotion.current) return;
    await tick();
    // Laid out once, then slid into place, which stays smooth on any page.
    const from = isCollapsed ? SLIDE : -SLIDE;
    main?.animate([{ transform: `translateX(${from}px)` }, { transform: 'none' }], {
      duration: 220,
      easing: 'cubic-bezier(0.16, 1, 0.3, 1)',
    });
  }

  function pressed(event: KeyboardEvent) {
    if (!event.ctrlKey || event.altKey || !store.info || store.isSettingUp) return;
    const page = PAGES[Number(event.key) - 1];
    const key = event.key.toLowerCase();
    // Leaving the page would throw away what was typed into an open dialog.
    const isInDialog = document.querySelector('dialog[open]') !== null;
    if (key === 'k') isSearching = !isSearching && !isInDialog;
    else if (key === 's') {
      if (store.isDirty && !store.hasConflict) void store.save();
    } else if (key === 'b') void toggleSidebar();
    else if (page) {
      if (isInDialog) return event.preventDefault();
      isSearching = false;
      store.page = page.id;
    }
    // The browser's own shortcuts make no sense in an app window.
    else if (!['r', 'p', 'f', 'j', 'g', 'u'].includes(key)) return;
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={pressed} onfocus={() => store.refresh()} />
<svelte:document
  oncontextmenu={(e) => {
    if (!(e.target as Element).closest('input, textarea')) e.preventDefault();
  }}
/>

<div class="flex h-full flex-col">
  <Titlebar {isCollapsed} isPlain={store.isSettingUp} bind:isSearching ontoggle={toggleSidebar} />
  {#if store.isSettingUp}
    <Setup />
  {:else if store.info}
    <div class="flex min-h-0 flex-1">
      <Sidebar {isCollapsed} />
      <main
        bind:this={main}
        class="bg-surface border-line relative flex min-w-0 flex-1 flex-col rounded-tl-xl border-t border-l shadow-[144px_0_0_var(--surface)]"
      >
        {#if store.draft.paused}
          <div role="status" class="bg-accent-soft flex shrink-0 items-center gap-3 rounded-tl-xl py-2 pr-3 pl-10">
            <span class="text-accent grid"><Icon name="pause" size={16} /></span>
            <p class="min-w-0 flex-1">
              <strong class="font-semibold">Gatekeeper is paused.</strong>
              Every link opens in {labelOf(store.draft, store.draft.default_browser) || 'the default browser'}.
            </p>
            <button type="button" class="btn" onclick={() => store.togglePause()}>Resume</button>
          </div>
        {/if}
        <div class="min-h-0 flex-1 overflow-clip"><View /></div>
        <SaveBar />
      </main>
    </div>
    {#if isClosing}
      <Modal title="Save your changes?" onclose={() => (isClosing = false)} onsubmit={saveAndClose}>
        <p class="text-muted">Closing now would lose them.</p>
        {#snippet actions()}
          <button type="button" class="btn btn-danger" onclick={() => getCurrentWindow().destroy()}>Discard</button>
          <button class="btn btn-primary">Save and close</button>
        {/snippet}
      </Modal>
    {/if}
  {:else if store.loadError}
    <div class="m-auto max-w-100 text-center">
      <h1>Settings could not be read</h1>
      <p class="text-muted my-3 select-text">{store.loadError}</p>
      <button type="button" class="btn" onclick={() => store.load()}>Try again</button>
    </div>
  {/if}
  <Toast />
  <Tooltip />
</div>
