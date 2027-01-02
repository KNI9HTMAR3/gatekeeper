<script lang="ts">
  import { t } from '../lib/i18n';
  import { prefersReducedMotion } from 'svelte/motion';
  import { slide } from 'svelte/transition';
  import type { IconName } from '../lib/icons';
  import { conditionOf, fuzzy, labelOf } from '../lib/logic';
  import { PAGES } from '../lib/pages';
  import { allSpaces, isFull } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  let { isOpen = $bindable(false) }: { isOpen?: boolean } = $props();

  interface Entry {
    label: string;
    group: string;
    icon: IconName;
    run: () => void;
  }
  const MAX_SHOWN = 50;
  let input = $state<HTMLInputElement>();
  let query = $state('');
  let selected = $state(0);

  const entries = $derived<Entry[]>([
    ...PAGES.map((p) => ({ label: p.label, group: t('Go to'), icon: p.icon, run: () => (store.page = p.id) })),
    { label: t('Add a rule'), group: t('Action'), icon: 'plus', run: () => {
      store.newRule = {};
      store.page = 'rules';
    } },
    { label: store.draft.paused ? t('Resume routing') : t('Pause routing'), group: t('Action'), icon: 'pause', run: () => void store.togglePause() },
    ...allSpaces(store.draft)
      .filter((s) => s.id !== store.space.id)
      .map((s) => ({ label: t('Switch to {0}', s.name), group: t('Space'), icon: 'spaces' as const, run: () => void store.setSpace(s.id) })),
    ...(isFull(store.draft) ? [] : [{ label: t('New space'), group: t('Action'), icon: 'plus' as const, run: () => (store.isAddingSpace = true) }]),
    { label: t('Check for updates'), group: t('Action'), icon: 'update', run: () => {
      store.page = 'about';
      void store.checkUpdate();
    } },
    { label: t('Switch between dark and light'), group: t('Action'), icon: 'settings', run: () => store.patch({ theme: store.draft.theme === 'dark' ? 'light' : 'dark' }) },
    ...Object.keys(store.draft.browsers).filter((key) => !store.own.unused_browsers.includes(key)).map((key) => ({
      label: t('Make {0} the default', labelOf(store.draft, key)), group: t('Browser'), icon: 'star' as const,
      run: () => store.setOwn({ default_browser: key }),
    })),
    ...Object.values(store.draft.apps).map((app) => ({
      label: app.name, group: t('App'), icon: 'apps' as const, run: () => (store.page = 'apps'),
    })),
    ...store.draft.rules.map((r) => ({
      label: conditionOf(r), group: t('Rule'), icon: 'rules' as const, run: () => {
        store.shownRule = r.id;
        store.page = 'rules';
      },
    })),
  ]);
  const found = $derived(
    entries
      .map((entry) => ({ entry, score: fuzzy(query, entry.label) }))
      .filter((r): r is { entry: Entry; score: number } => r.score !== null)
      .sort((a, b) => (query.trim() ? b.score - a.score : 0))
      .slice(0, MAX_SHOWN)
      .map((r) => r.entry),
  );

  /** Where the focus was before, to give it back. */
  let previous: HTMLElement | null = null;

  // Ctrl+K opens and closes it from outside.
  $effect(() => {
    if (!isOpen) return;
    input?.focus();
    return () => {
      query = '';
      selected = 0;
      if (document.activeElement !== input) return;
      if (previous?.isConnected) previous.focus();
      else input?.blur();
    };
  });

  function run(entry: Entry | undefined) {
    if (!entry) return;
    isOpen = false;
    entry.run();
  }

  function pressed(event: KeyboardEvent) {
    const by = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (by) {
      event.preventDefault();
      if (!isOpen) {
        isOpen = true;
        return;
      }
      selected = (selected + by + found.length) % Math.max(found.length, 1);
      document.getElementById(`search-${selected}`)?.scrollIntoView({ block: 'nearest' });
    } else if (event.key === 'Enter' && isOpen) {
      event.preventDefault();
      run(found[selected]);
    } else if (event.key === 'Escape') {
      isOpen = false;
    }
  }
</script>

<!-- The box in the title bar is the field itself. It grows into the results. -->
<div class="relative h-9 w-72" role="search">
  <div class={['bg-bg/60 fixed inset-x-0 top-12 bottom-0 transition-opacity duration-150', !isOpen && 'pointer-events-none opacity-0']}></div>
  <div
    class={[
      'bg-surface absolute top-0 left-1/2 -translate-x-1/2 overflow-hidden rounded-md border transition-[width,border-color,box-shadow] duration-200 ease-(--ease)',
      isOpen
        ? 'border-line-strong w-[min(520px,calc(100vw-308px))] shadow-2xl'
        : 'border-line hover:border-line-strong has-focus-visible:border-accent w-72',
    ]}
  >
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions (the field takes the keys) -->
    <label
      class="text-muted flex h-8.5 items-center gap-2.5 px-3"
      onpointerdown={() => (isOpen = true)}
      onmousedown={(e) => {
        // Pressing beside the field must not take the focus from it.
        if (e.target !== input) e.preventDefault();
      }}
    >
      <Icon name="search" size={16} />
      <input
        bind:this={input}
        bind:value={query}
        disabled={!store.info}
        oninput={() => {
          isOpen = true;
          selected = 0;
        }}
        onfocus={(e) => (previous = e.relatedTarget as HTMLElement | null)}
        onblur={() => {
          // Switching to another window is no reason to lose what was typed.
          if (document.hasFocus()) isOpen = false;
        }}
        onkeydown={pressed}
        role="combobox"
        aria-expanded={isOpen}
        aria-controls="search-list"
        aria-activedescendant={isOpen && found.length > 0 ? `search-${selected}` : undefined}
        aria-label={t('Search or jump to')}
        placeholder={isOpen ? t('Search pages, browsers, apps and rules') : t('Search or jump to')}
        spellcheck="false"
        autocomplete="off"
        class="placeholder:text-muted text-text h-full min-w-0 flex-1 bg-transparent outline-none select-text"
      />
      <span class="text-xs font-medium">{isOpen ? 'Esc' : 'Ctrl K'}</span>
    </label>
    {#if isOpen}
      <ul
        id="search-list"
        role="listbox"
        aria-label={t('Results')}
        class="border-line max-h-80 overflow-y-auto border-t p-1.5"
        transition:slide={{ duration: prefersReducedMotion.current ? 0 : 180 }}
        onmousedown={(e) => e.preventDefault()}
      >
        {#each found as entry, i (i)}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <li
            id="search-{i}"
            role="option"
            aria-selected={i === selected}
            class={['flex h-9 items-center gap-3 rounded-md px-2.5', (i === selected) && 'bg-raised']}
            onpointermove={() => (selected = i)}
            onclick={() => run(entry)}
          >
            <span class="text-muted grid"><Icon name={entry.icon} size={16} /></span>
            <span class="truncate">{entry.label}</span>
            <span class="text-muted ml-auto text-xs">{entry.group}</span>
          </li>
        {:else}
          <li class="text-muted px-3 py-6 text-center">{t('Nothing matches “{0}”', query)}</li>
        {/each}
      </ul>
    {/if}
  </div>
</div>
