<!-- The space that is on, at the bottom of the sidebar. It looks the same with one or ten of them; the rest is in its menu. -->
<script lang="ts">
  import { formatClock } from '../lib/logic';
  import { describeSchedule } from '../lib/schedule';
  import { allSpaces, colorOf } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  let { isCollapsed }: { isCollapsed: boolean } = $props();

  const GAP = 6;
  const id = $props.id();
  const c = $derived(store.draft);
  let row = $state<HTMLElement>();
  let menu = $state<HTMLElement>();
  let isOpen = $state(false);
  let bottom = $state(0);

  function toggled(event: ToggleEvent) {
    isOpen = event.newState === 'open';
    if (isOpen) menu?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
  }

  function pressed(event: KeyboardEvent) {
    const items = [...(menu?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[event.key];
    if (event.key === 'Tab') menu?.hidePopover();
    if (to === undefined) return;
    event.preventDefault();
    items.at(to % items.length)?.focus();
  }

  function run(action: () => void) {
    menu?.hidePopover();
    action();
  }
</script>

<div class="border-line mt-auto border-t pt-2">
  <button
    bind:this={row}
    type="button"
    popovertarget={id}
    aria-haspopup="menu"
    aria-expanded={isOpen}
    aria-label="Space: {store.space.name}"
    data-tip={isCollapsed ? store.space.name : undefined}
    class={['relative flex h-10 w-full items-center gap-3 rounded-md px-[11px] text-left font-medium transition-colors duration-100', isOpen ? 'bg-raised' : 'hover:bg-hover']}
  >
    <span class="text-accent grid shrink-0"><SpaceIcon icon={store.space.icon} size={18} /></span>
    {#if !isCollapsed}
      <span class="min-w-0 flex-1 truncate">{store.space.name}</span>
      <span class="text-muted grid shrink-0"><Icon name="upDown" size={16} /></span>
    {/if}
  </button>
</div>

<!-- svelte-ignore a11y_interactive_supports_focus (its items take the focus) -->
<div
  bind:this={menu}
  {id}
  popover="auto"
  role="menu"
  aria-label="Spaces"
  class="bg-surface text-text border-line-strong fixed inset-auto left-2 m-0 w-60 rounded-[10px] border p-1 shadow-2xl"
  style:bottom="{bottom}px"
  onbeforetoggle={() => (bottom = innerHeight - (row?.getBoundingClientRect().top ?? 0) + GAP)}
  ontoggle={toggled}
  onkeydown={pressed}
>
  <div class="max-h-[min(440px,calc(100vh-200px))] overflow-y-auto">
    {#each allSpaces(c) as space (space.id)}
      {const isOn = $derived(space.id === store.space.id)}
      <button
        type="button"
        role="menuitemradio"
        aria-checked={isOn}
        class="hover:bg-hover focus-visible:bg-hover flex min-h-10 w-full items-center gap-3 rounded-md px-2.5 py-1.5 text-left focus-visible:-outline-offset-2"
        onclick={() => run(() => !isOn && void store.setSpace(space.id))}
      >
        <span class="grid shrink-0" style:color={colorOf(space.color, c.theme)}><SpaceIcon icon={space.icon} size={18} /></span>
        <span class="min-w-0 flex-1">
          <span class={['block truncate', isOn && 'font-medium']}>{space.name}</span>
          {#if space.schedule}<span class="text-muted block truncate text-xs">{describeSchedule(space.schedule, formatClock)}</span>{/if}
        </span>
        {#if isOn}<span class="text-accent grid shrink-0"><Icon name="check" size={16} /></span>{/if}
      </button>
    {/each}
  </div>
  <div class="border-line mt-1 border-t pt-1">
    <button
      type="button"
      role="menuitem"
      class="text-muted hover:bg-hover hover:text-text focus-visible:bg-hover flex h-9 w-full items-center gap-3 rounded-md px-2.5 focus-visible:-outline-offset-2"
      onclick={() => run(() => (store.isAddingSpace = true))}
    >
      <span class="grid w-4.5 place-items-center"><Icon name="plus" size={16} /></span>New space
    </button>
  </div>
</div>

<style>
  div:popover-open {
    animation: rise 140ms var(--ease);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
</style>
