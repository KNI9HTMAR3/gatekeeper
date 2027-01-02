<!-- The space that is on, at the bottom of the sidebar. The button grows upwards into a list of the others. -->
<script lang="ts">
  import { t } from '../lib/i18n';
  import { tick } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { prefersReducedMotion } from 'svelte/motion';
  import { formatClock } from '../lib/logic';
  import { describeSchedule } from '../lib/schedule';
  import { allSpaces, colorOf, isFull } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  let { isCollapsed }: { isCollapsed: boolean } = $props();

  /** Height of the button, which is all there is at first. */
  const CLOSED = 40;
  const MORPH_MS = 260;
  const id = $props.id();
  const c = $derived(store.draft);
  const others = $derived(allSpaces(c).filter((s) => s.id !== store.space.id));
  let card = $state<HTMLElement>();
  let button = $state<HTMLElement>();
  let isOpen = $state(false);
  const row = 'flex w-full shrink-0 items-center gap-3 rounded-md px-[11px] text-left focus-visible:-outline-offset-2';

  /** Uncovers the card from the button up, while its rows rise into place. */
  function morph(node: HTMLElement) {
    const hidden = node.offsetHeight - CLOSED;
    return {
      duration: prefersReducedMotion.current ? 0 : MORPH_MS,
      easing: cubicOut,
      css: (_: number, u: number) => `clip-path: inset(${u * hidden}px 0 0 0 round 8px); --rise: ${u * 14}px; --seen: ${1 - u}`,
    };
  }

  function close(shouldFocus = false) {
    isOpen = false;
    if (shouldFocus) button?.focus();
  }

  const rows = () => [...(card?.querySelectorAll('button') ?? [])];

  async function toggle(event: MouseEvent) {
    isOpen = !isOpen;
    await tick();
    // By key, which has no position. The nearest row comes first.
    if (isOpen && event.detail === 0) rows().at(-2)?.focus();
  }

  function pressed(event: KeyboardEvent) {
    if (!isOpen) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      return close(true);
    }
    const all = rows();
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    all.at(to % all.length)?.focus();
  }

  const isOutside = (target: EventTarget | null) => !(target instanceof Node && card?.contains(target));
</script>

<svelte:window onblur={() => close()} />
<svelte:document onpointerdowncapture={(e) => isOpen && isOutside(e.target) && close()} />

<!-- As tall as what the pages leave, which is as far as the card can grow. -->
<div class="relative min-h-12 flex-1">
  <div class="bg-line absolute inset-x-0 bottom-12 h-px"></div>
  <!-- svelte-ignore a11y_no_static_element_interactions (only for keys that bubble up from its buttons) -->
  <div
    bind:this={card}
    class="absolute inset-x-0 bottom-0 flex max-h-full flex-col"
    onkeydown={pressed}
    onfocusout={(e) => e.relatedTarget && isOutside(e.relatedTarget) && close()}
  >
    {#if isOpen}
      <div {id} role="group" aria-label={t('Other spaces')} class="bg-raised flex min-h-0 flex-col rounded-lg pb-10" style:margin-bottom="-{CLOSED}px" transition:morph>
        <div class="rows min-h-0 overflow-x-clip overflow-y-auto pt-1">
          {#each others as space (space.id)}
            <button
              type="button"
              class="{row} hover:bg-hover min-h-9.5 py-1"
              aria-label={space.name}
              data-tip={isCollapsed ? space.name : undefined}
              onclick={(e) => {
                close(e.detail === 0);
                void store.setSpace(space.id);
              }}
            >
              <span class="grid shrink-0" style:color={colorOf(space.color, c.theme)}><SpaceIcon icon={space.icon} size={18} /></span>
              {#if !isCollapsed}
                <span class="min-w-0 flex-1">
                  <span class="block truncate font-medium">{space.name}</span>
                  {#if space.schedule}<span class="text-muted block truncate text-xs">{describeSchedule(space.schedule, formatClock)}</span>{/if}
                </span>
              {/if}
            </button>
          {/each}
        </div>
        <div class="rows border-line shrink-0 border-b pb-1">
          {#if !isFull(c)}<button
            type="button"
            class="{row} text-muted hover:bg-hover hover:text-text h-9.5"
            aria-label={t('New space')}
            data-tip={isCollapsed ? t('New space') : undefined}
            onclick={(e) => {
              close(e.detail === 0);
              store.isAddingSpace = true;
            }}
          >
            <span class="grid w-4.5 shrink-0 place-items-center"><Icon name="plus" size={16} /></span>
            {#if !isCollapsed}{t('New space')}{/if}
          </button>{/if}
        </div>
      </div>
    {/if}
    <button
      bind:this={button}
      type="button"
      aria-expanded={isOpen}
      aria-controls={isOpen ? id : undefined}
      aria-label={t('Space: {0}', store.space.name)}
      data-tip={isCollapsed && !isOpen ? store.space.name : undefined}
      class="{row} hover:bg-hover relative h-10 font-medium transition-colors duration-100"
      onclick={toggle}
    >
      <span class="text-accent grid shrink-0"><SpaceIcon icon={store.space.icon} size={18} /></span>
      {#if !isCollapsed}
        <span class="min-w-0 flex-1 truncate">{store.space.name}</span>
        <span class={['text-muted grid shrink-0 transition-transform duration-200', !isOpen && 'rotate-180']}><Icon name="chevron" size={16} /></span>
      {/if}
    </button>
  </div>
</div>

<style>
  /* Both are set by the morph, and are missing once it is done. */
  .rows {
    opacity: var(--seen, 1);
    transform: translateY(var(--rise, 0));
  }
</style>
