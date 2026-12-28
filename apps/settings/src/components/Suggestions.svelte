<!-- Values to pick instead of typing them. -->
<script lang="ts">
  /** The list goes away once something is picked, so the focus moves on to the field. */
  function pick(event: MouseEvent, value: string) {
    const field = (event.currentTarget as Element).closest('[data-field]')?.querySelector('input');
    onpick(value);
    field?.focus();
  }
  let { label, values, nameOf = (v) => v, onpick }: { label: string; values: string[]; nameOf?: (value: string) => string; onpick: (value: string) => void } = $props();
</script>

{#if values.length > 0}
  <div role="group" aria-label={label} class="flex flex-wrap items-center gap-1.5 pt-0.5">
    <span class="text-muted mr-0.5 text-xs">{label}</span>
    {#each values as value (value)}
      <button
        type="button"
        class="bg-raised hover:bg-accent-soft hover:text-accent max-w-44 truncate rounded px-2 py-0.5 text-xs font-medium transition-colors duration-100"
        onclick={(e) => pick(e, value)}>{nameOf(value)}</button
      >
    {/each}
  </div>
{/if}
