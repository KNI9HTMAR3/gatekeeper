<!-- The icon of a page. Its parts move when `play` is called. -->
<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { MOTIONS } from '../lib/navMotion';
  import type { PAGES } from '../lib/pages';
  import Icon from './Icon.svelte';
  let { page }: { page: (typeof PAGES)[number] } = $props();
  let box = $state<HTMLElement>();

  const TIMING = { duration: 460, easing: 'cubic-bezier(0.34, 1.3, 0.5, 1)', fill: 'backwards' } as const;

  export function play() {
    if (prefersReducedMotion.current) return;
    box?.querySelectorAll('path, rect, circle').forEach((part, i) => {
      const motion = MOTIONS[page.id][i];
      // One that is still moving finishes first, so that nothing jumps.
      if (motion && !part.getAnimations().length) part.animate(motion.frames, { ...TIMING, delay: motion.delay ?? 0 });
    });
  }
</script>

<span bind:this={box} class="grid"><Icon name={page.icon} /></span>

<style>
  span :global(:is(path, rect, circle)) {
    transform-box: fill-box;
    transform-origin: center;
  }
  /* Lines grow from where they start. */
  span :global(svg) {
    overflow: visible;
  }
</style>
