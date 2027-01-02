<!-- Icons and colours to tell spaces apart. -->
<script lang="ts">
  import { t } from '../lib/i18n';
  import { colorOf, COLORS, ICONS } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  let { icon, color, onchange }: { icon: string; color: string; onchange: (looks: { icon?: string; color?: string }) => void } = $props();
  const id = $props.id();
</script>

<div class="flex gap-6">
  <div role="radiogroup" aria-label={t('Icon')} class="grid grid-cols-8 gap-1">
    {#each Object.keys(ICONS) as name (name)}
      <label class={['has-focus-visible:outline-accent grid size-8 place-items-center rounded-md transition-colors duration-150 has-focus-visible:outline-2', icon === name ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-hover hover:text-text']}>
        <input type="radio" class="sr-only" name="icon-{id}" aria-label={name} checked={icon === name} onchange={() => onchange({ icon: name })} />
        <SpaceIcon icon={name} />
      </label>
    {/each}
  </div>
  <div role="radiogroup" aria-label={t('Colour')} class="grid grid-cols-4 content-start gap-1">
    {#each Object.keys(COLORS) as name (name)}
      <label class="has-focus-visible:outline-accent grid size-8 place-items-center rounded-md has-focus-visible:outline-2" style:--own={colorOf(name, store.draft.theme)}>
        <input type="radio" class="sr-only" name="color-{id}" aria-label={name} checked={color === name} onchange={() => onchange({ color: name })} />
        <span class={['size-4.5 rounded-full bg-(--own) outline-offset-2 transition-[outline-color] duration-150', color === name ? 'outline-2 outline-(--own)' : 'hover:outline-line-strong outline-2 outline-transparent']}></span>
      </label>
    {/each}
  </div>
</div>
