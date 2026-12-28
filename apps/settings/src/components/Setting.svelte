<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, hint = '', children }: { title: string; hint?: string; children: Snippet } = $props();
</script>

<div class="border-line flex min-h-13 items-center justify-between gap-6 border-b py-2.5 last:border-b-0">
  <div class="min-w-0">
    <p class="font-medium">{title}</p>
    {#if hint}<p class="text-muted text-xs">{hint}</p>{/if}
  </div>
  <div class="flex shrink-0 items-center gap-2">{@render children()}</div>
</div>
