<!-- Shows the text in `data-tip` of whatever the pointer rests on. -->
<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  const DELAY_MS = 450;
  const GAP = 6;
  const EDGE = 8;
  /** Wider elements get it at the pointer, not in their middle. */
  const WIDE = 160;

  let box = $state<HTMLElement>();
  let text = $state('');
  let target: Element | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function hide() {
    clearTimeout(timer);
    target = null;
    if (box?.matches(':popover-open')) box.hidePopover();
  }

  async function show(from: Element, pointerX: number) {
    text = from.getAttribute('data-tip') ?? '';
    await tick();
    if (!box || !text || target !== from || !from.isConnected) return;
    // A popover is on top of everything, open dialogs included.
    box.showPopover();
    const [at, own] = [from.getBoundingClientRect(), box.getBoundingClientRect()];
    const left = at.width > WIDE ? pointerX - EDGE : at.left + (at.width - own.width) / 2;
    const below = at.bottom + GAP;
    const isTooLow = below + own.height > innerHeight - EDGE;
    box.style.left = `${Math.max(EDGE, Math.min(left, innerWidth - own.width - EDGE))}px`;
    box.style.top = `${isTooLow ? Math.max(EDGE, at.top - GAP - own.height) : below}px`;
  }

  function over(event: PointerEvent) {
    const next = event.target instanceof Element ? event.target.closest('[data-tip]') : null;
    if (next === target) return;
    hide();
    if (!next || event.buttons !== 0) return;
    target = next;
    timer = setTimeout(() => void show(next, event.clientX), DELAY_MS);
  }

  onDestroy(() => clearTimeout(timer));
</script>

<svelte:document onpointerover={over} onpointerleave={hide} onpointerdown={hide} onkeydown={hide} onscrollcapture={hide} />
<svelte:window onblur={hide} />

<div
  bind:this={box}
  popover="manual"
  role="tooltip"
  class="bg-raised text-text border-line-strong pointer-events-none fixed inset-auto m-0 max-w-90 rounded-lg border px-2.5 py-1.5 text-xs leading-5 wrap-anywhere whitespace-pre-line shadow-xl"
>
  {text}
</div>

<style>
  div:popover-open {
    animation: appear 120ms var(--ease);
  }
  @keyframes appear {
    from {
      opacity: 0;
      transform: translateY(-2px);
    }
  }
</style>
