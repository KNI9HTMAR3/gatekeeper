<!-- One of several choices that can be on together. -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  let { isOn, onclick, children }: { isOn: boolean; onclick: () => void; children: Snippet } = $props();
</script>

<button
  type="button"
  aria-pressed={isOn}
  class={[
    'flex h-8 max-w-48 min-w-0 items-center justify-center gap-2 rounded-md border px-2.5 font-medium transition-colors duration-150',
    isOn ? 'border-accent bg-accent-soft text-accent' : 'border-line-strong text-muted hover:bg-hover hover:text-text',
  ]}
  {onclick}>{@render children()}</button
>
