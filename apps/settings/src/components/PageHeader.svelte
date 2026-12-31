<script lang="ts">
  import type { Snippet } from 'svelte';
  import { store } from '../lib/store.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  let { title, hint, isShared = false, canWrap = false, children }: { title: string; hint: string; /** The page is the same in every space. */ isShared?: boolean; /** Lets the controls go below the title where both do not fit. */ canWrap?: boolean; children?: Snippet } = $props();
</script>

<header class={['mb-6 flex items-end justify-between gap-x-6 gap-y-4', canWrap && 'flex-wrap']}>
  <div class="min-w-0">
    <h1 class="flex items-center gap-3">
      {title}
      {#if !isShared && store.draft.spaces.length > 0}
        <span class="bg-accent-soft text-accent flex min-w-0 items-center gap-1.5 rounded-md px-2 py-1 font-sans text-xs leading-4 font-medium tracking-normal"><SpaceIcon icon={store.space.icon} size={13} /><span class="max-w-40 truncate">{store.space.name}</span></span>
      {/if}
    </h1>
    <p class="text-muted mt-1">{hint}</p>
  </div>
  {#if children}<div class="flex shrink-0 gap-2">{@render children()}</div>{/if}
</header>
