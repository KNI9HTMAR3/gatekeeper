<script lang="ts">
  import { fly } from 'svelte/transition';
  import { store } from '../lib/store.svelte';
</script>

<div aria-live="polite" class="pointer-events-none absolute top-13 right-4 z-50">
  {#if store.toast}
    <p
      transition:fly={{ y: -12, duration: 160 }}
      class="bg-raised max-w-90 rounded-lg wrap-anywhere border px-4 py-2.5 shadow-xl select-text {store.toast.isError
        ? 'border-danger text-danger'
        : 'border-line-strong'}"
    >
      {store.toast.text}
    </p>
  {/if}
</div>
