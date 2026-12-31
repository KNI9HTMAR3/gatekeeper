<script lang="ts" generics="T extends string">
  let {
    value,
    options,
    label,
    disabled = false,
    onchange,
  }: {
    value: T;
    options: { value: T; label: string }[];
    label: string;
    disabled?: boolean;
    onchange: (value: T) => void;
  } = $props();
  const group = $props.id();
</script>

<div role="radiogroup" aria-label={label} class={['bg-bg border-line-strong flex rounded-md border p-0.5', disabled && 'opacity-45']}>
  {#each options as option (option.value)}
    <label
      class="has-focus-visible:outline-accent relative grid place-items-center rounded px-2.5 py-1 font-medium transition-colors duration-150 has-focus-visible:outline-2 {option.value ===
      value
        ? 'bg-raised text-text'
        : 'text-muted hover:text-text'}"
    >
      <input
        type="radio"
        class="sr-only"
        name={group}
        {disabled}
        checked={option.value === value}
        onchange={() => onchange(option.value)}
      />
      {option.label}
    </label>
  {/each}
</div>
