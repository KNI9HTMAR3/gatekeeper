<!-- A list whose rows move by dragging the handle, or with arrow keys on it. -->
<script lang="ts" generics="T">
  import { t } from '../lib/i18n';
  import type { Snippet } from 'svelte';
  import { flip } from 'svelte/animate';
  import { prefersReducedMotion } from 'svelte/motion';
  import { move } from '../lib/logic';
  import Icon from './Icon.svelte';
  let {
    items,
    keyOf,
    nameOf,
    onmove,
    row,
    label,
  }: {
    items: T[];
    keyOf: (item: T) => string;
    nameOf: (item: T) => string;
    onmove: (items: T[]) => void;
    row: Snippet<[T, number]>;
    label: string;
  } = $props();

  let dragged = $state<string | null>(null);

  function over(event: DragEvent, index: number) {
    if (dragged === null) return;
    event.preventDefault();
    const from = items.findIndex((i) => keyOf(i) === dragged);
    if (from < 0 || from === index) return;
    // Wait for the middle, or rows of different height would keep swapping.
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const isPastMiddle = event.clientY > box.top + box.height / 2;
    if (isPastMiddle === from < index) onmove(move(items, from, index));
  }

  function pressed(event: KeyboardEvent, index: number) {
    const by = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (!by) return;
    event.preventDefault();
    const handle = event.currentTarget as HTMLElement;
    onmove(move(items, index, index + by));
    requestAnimationFrame(() => handle.focus());
  }
</script>

<ul aria-label={label}>
  {#each items as item, index (keyOf(item))}
    <li
      class={['group flex items-center transition-opacity duration-100', (dragged === keyOf(item)) && 'opacity-40']}
      animate:flip={{ duration: prefersReducedMotion.current ? 0 : 160 }}
      ondragover={(e) => over(e, index)}
      ondrop={(e) => e.preventDefault()}
    >
      <button
        type="button"
        draggable="true"
        class="text-muted hover:text-text grid h-8 w-5 shrink-0 cursor-grab place-items-center opacity-35 group-hover:opacity-100 focus-visible:opacity-100"
        aria-label={t('Move {0}. Use the up and down arrow keys.', nameOf(item))}
        ondragstart={(e) => {
          dragged = keyOf(item);
          const line = e.currentTarget.closest('li');
          if (e.dataTransfer) {
            e.dataTransfer.effectAllowed = 'move';
            if (line) e.dataTransfer.setDragImage(line, 10, line.clientHeight / 2);
          }
        }}
        ondragend={() => (dragged = null)}
        onkeydown={(e) => pressed(e, index)}
      >
        <Icon name="grip" size={16} />
      </button>
      <div class="min-w-0 flex-1">{@render row(item, index)}</div>
    </li>
  {/each}
</ul>
