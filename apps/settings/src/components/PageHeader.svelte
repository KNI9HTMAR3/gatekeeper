<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, hint, children }: { title: string; hint: string; children?: Snippet } = $props();
</script>

<header class="mb-6 flex items-end justify-between gap-6">
  <div class="min-w-0">
    <h1>{title}</h1>
    <p class="text-muted mt-1">{hint}</p>
  </div>
  {#if children}<div class="flex shrink-0 gap-2">{@render children()}</div>{/if}
</header>
