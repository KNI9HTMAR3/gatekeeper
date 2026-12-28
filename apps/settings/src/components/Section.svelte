<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, children }: { title: string; children: Snippet } = $props();
</script>

<section class="border-line grid grid-cols-[132px_1fr] gap-x-8 border-t py-3 max-[860px]:grid-cols-1">
  <h2 class="text-muted pt-4 text-xs font-semibold max-[860px]:pt-1">{title}</h2>
  <div class="min-w-0">{@render children()}</div>
</section>
