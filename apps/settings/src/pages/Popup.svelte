<script lang="ts">
  import { describeRule, labelOf, nextShortcut, withShortcut } from '../lib/logic';
  import { store } from '../lib/store.svelte';
  import type { Modifier } from '../lib/types';
  import ProgramIcon from '../components/ProgramIcon.svelte';
  import Icon from '../components/Icon.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Reorder from '../components/Reorder.svelte';
  import Section from '../components/Section.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Setting from '../components/Setting.svelte';
  import Toggle from '../components/Toggle.svelte';

  const KEYS: { value: Modifier; label: string }[] = [
    { value: 'Shift', label: 'Shift' },
    { value: 'Ctrl', label: 'Ctrl' },
    { value: 'Alt', label: 'Alt' },
  ];

  const c = $derived(store.draft);
  const items = $derived(
    c.popup_items.filter(
      (item, i, all) => item.browser in c.browsers && all.findIndex((o) => o.browser === item.browser) === i,
    ),
  );
  const hidden = $derived(Object.keys(c.browsers).filter((k) => !items.some((i) => i.browser === k)));
  const asking = $derived(c.rules.filter((r) => r.ask && r.enabled));
  const apps = $derived(Object.values(c.apps));
  /** The browser whose key is being set. */
  let listening = $state<string | null>(null);

  function pressed(event: KeyboardEvent, index: number) {
    if (listening === null || event.ctrlKey || event.altKey) return;
    if (event.key === 'Tab') return;
    event.preventDefault();
    event.stopPropagation();
    const isClear = event.key === 'Backspace' || event.key === 'Delete';
    if (/^[a-z0-9]$/i.test(event.key) || isClear) {
      store.patch({ popup_items: withShortcut(items, index, isClear ? '' : event.key.toUpperCase()) });
    } else if (event.key !== 'Escape') return;
    listening = null;
  }
</script>

<div class="h-full overflow-y-auto px-10 pt-8 pb-20">
  <div class="mx-auto max-w-190">
    <PageHeader title="Popup" hint="Pick where a single link opens. Drag to reorder, or select a key to change it." />

    <div class="grid grid-cols-[minmax(300px,360px)_1fr] gap-10 max-[860px]:grid-cols-1">
      <!-- Looks like the real popup, so what you arrange is what you get. -->
      <div>
        <div class={['border-line-strong bg-surface overflow-hidden rounded-lg border shadow-lg', !c.popup_enabled && 'opacity-50']}>
          <div class="px-4 pt-3 pb-1.5">
            <p class="font-semibold">github.com</p>
            <p class="text-muted text-xs">/rust-lang/rust</p>
          </div>
          <div class="px-1.5 pb-1.5">
            <Reorder
              {items}
              label="Browsers in the popup"
              keyOf={(i) => i.browser}
              nameOf={(i) => labelOf(c, i.browser)}
              onmove={(popup_items) => store.patch({ popup_items })}
            >
              {#snippet row(item, index)}
                <div class="hover:bg-hover flex h-10 items-center gap-2.5 rounded-md px-1.5">
                  <ProgramIcon browser={c.browsers[item.browser]} size={20} />
                  <span class="min-w-0 flex-1 truncate">{labelOf(c, item.browser)}</span>
                  <button
                    type="button"
                    class="icon-btn opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                    aria-label="Hide {labelOf(c, item.browser)}"
                    onclick={() => store.patch({ popup_items: items.filter((i) => i !== item) })}
                  >
                    <Icon name="close" size={14} />
                  </button>
                  <button
                    type="button"
                    class="keycap hover:text-text {listening === item.browser ? 'border-accent! text-accent!' : ''}"
                    aria-label="Key for {labelOf(c, item.browser)}: {item.shortcut || 'none'}"
                    onclick={() => (listening = item.browser)}
                    onkeydown={(e) => pressed(e, index)}
                    onblur={() => (listening = null)}
                  >
                    {listening === item.browser ? '…' : item.shortcut.toUpperCase() || '–'}
                  </button>
                </div>
              {/snippet}
            </Reorder>
            {#if items.length === 0}
              <p class="text-muted px-3 py-6">Nothing to choose from yet.</p>
            {/if}
          </div>
        </div>
        <p class="text-muted mt-3 text-xs">
          {#if apps.length > 0}
            {apps.length === 1 ? apps[0]?.name : `Your ${apps.length} apps`} will show up above these, for links {apps.length === 1 ? 'it' : 'they'} can open.
          {:else}
            Apps such as Steam can show up here for their own links.
          {/if}
          <button type="button" class="text-accent hover:underline" onclick={() => (store.page = 'apps')}>Manage apps</button>
        </p>
      </div>

      <div>
        <h2 class="text-muted mb-2 text-xs font-semibold">Not in the popup</h2>
        <ul>
          {#each hidden as key (key)}
            <li>
              <button
                type="button"
                class="hover:bg-hover group -mx-2 flex h-9 w-full items-center gap-2.5 rounded-md px-2 text-left"
                onclick={() => store.patch({ popup_items: [...items, { browser: key, shortcut: nextShortcut(items) }] })}
              >
                <ProgramIcon browser={c.browsers[key]} />
                <span class="min-w-0 flex-1 truncate">{labelOf(c, key)}</span>
                <span class="text-muted group-hover:text-accent grid"><Icon name="plus" size={16} /></span>
              </button>
            </li>
          {:else}
            <li class="text-muted">Every browser is in the popup.</li>
          {/each}
        </ul>
      </div>
    </div>

    <div class="mt-10">
      <Section title="When it shows">
        <Setting title="Popup" hint="Turn off to always follow your rules">
          <Toggle checked={c.popup_enabled} label="Popup" onchange={(popup_enabled) => store.patch({ popup_enabled })} />
        </Setting>
        <Setting title="Hold to show it" hint="Hold this key while clicking a link">
          <Segmented
            label="Popup key"
            value={c.popup_keybind}
            options={KEYS}
            disabled={!c.popup_enabled}
            onchange={(popup_keybind) => store.patch({ popup_keybind })}
          />
        </Setting>
        <Setting
          title="Always ask for"
          hint={asking.length > 0
            ? asking.map((r) => Object.values(describeRule(r)).filter(Boolean).join(' ')).join(', ')
            : 'Sites or apps whose links should show the popup every time'}
        >
          {#if asking.length > 0}
            <button type="button" class="btn" onclick={() => (store.page = 'rules')}>Show rules</button>
          {/if}
          <button
            type="button"
            class="btn"
            onclick={() => {
              store.newRule = { match: '', ask: true };
              store.page = 'rules';
            }}>Add a site</button
          >
        </Setting>
        <Setting title="If closed without choosing" hint="When you held the key">
          <Segmented
            label="If closed without choosing"
            value={c.keybind_click_action === 'popup_fallback' ? 'popup_fallback' : 'popup_only'}
            options={[
              { value: 'popup_only', label: 'Do nothing' },
              { value: 'popup_fallback', label: 'Follow rules' },
            ]}
            disabled={!c.popup_enabled}
            onchange={(keybind_click_action) => store.patch({ keybind_click_action })}
          />
        </Setting>
      </Section>
    </div>
  </div>
</div>
