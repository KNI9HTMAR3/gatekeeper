<!-- Programs that are set up, but not used in the space that is on. -->
<script lang="ts" generics="T">
  import { t } from '../lib/i18n';
  import type { Snippet } from 'svelte';
  import { store } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  let {
    items,
    nameOf,
    icon,
    onuse,
    onremove,
  }: { items: [string, T][]; nameOf: (key: string) => string; icon: Snippet<[T]>; onuse: (key: string) => void; onremove: (key: string) => void } = $props();
</script>

{#if items.length > 0}
  <section class="mt-10" aria-label={t('Not used in {0}', store.space.name)}>
    <h2 class="text-muted mb-1 text-xs font-semibold">{t('Not used in {0}', store.space.name)}</h2>
    <ul>
      {#each items as [key, item] (key)}
        <li class="hover:bg-hover group -mx-3 flex h-10 items-center gap-3 rounded-md px-3">
          <span class="grid opacity-60 group-hover:opacity-100">{@render icon(item)}</span>
          <span class="text-muted group-hover:text-text min-w-0 flex-1 truncate">{nameOf(key)}</span>
          <button type="button" class="icon-btn opacity-0 group-hover:opacity-100 focus-visible:opacity-100" aria-label={t('Remove {0} from all spaces', nameOf(key))} data-tip={t('Remove from all spaces')} onclick={() => onremove(key)}><Icon name="trash" size={16} /></button>
          <button type="button" class="icon-btn" aria-label={t('Use {0} in {1}', nameOf(key), store.space.name)} data-tip={t('Use in {0}', store.space.name)} onclick={() => onuse(key)}><Icon name="plus" size={16} /></button>
        </li>
      {/each}
    </ul>
  </section>
{/if}
