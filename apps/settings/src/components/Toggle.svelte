<script lang="ts">
  let {
    checked,
    label,
    disabled = false,
    onchange,
  }: { checked: boolean; label: string; disabled?: boolean; onchange: (on: boolean) => void } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  class="relative h-5 w-9 shrink-0 rounded-full border transition-colors duration-150 disabled:opacity-40 {checked
    ? 'bg-accent border-transparent'
    : 'bg-raised border-line-strong hover:border-muted'}"
  onclick={() => onchange(!checked)}
>
  <span
    class="absolute top-[3px] left-[3px] size-3 rounded-full transition-transform duration-200 ease-(--ease) {checked
      ? 'bg-on-accent translate-x-4'
      : 'bg-muted'}"
  ></span>
</button>
