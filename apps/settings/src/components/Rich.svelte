<script lang="ts">
  import { around } from '../lib/i18n';
  /** A text whose values stand out. */
  let { text, values }: { text: string; values: (string | undefined)[] } = $props();
  const parts = $derived(around(text));
</script>

{#each parts as part, i (i)}{part.text}{#if part.at !== undefined}<strong class="font-semibold wrap-anywhere">{values[part.at]}</strong>{/if}{/each}
