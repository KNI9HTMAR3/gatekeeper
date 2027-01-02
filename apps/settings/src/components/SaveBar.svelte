<script lang="ts">
  import { t } from '../lib/i18n';
  import { fly } from 'svelte/transition';
  import { store } from '../lib/store.svelte';
</script>

{#if store.isDirty}
  <div
    transition:fly={{ y: 24, duration: 180 }}
    role="region"
    aria-label={t('Unsaved changes')}
    class="border-line-strong bg-raised absolute bottom-4 left-1/2 flex -translate-x-1/2 items-center gap-3 rounded-lg border py-2 pr-2 pl-4 whitespace-nowrap shadow-xl"
  >
    {#if store.hasConflict}
      <p>{t('Settings were changed elsewhere in the meantime.')}</p>
      <button type="button" class="btn" onclick={() => store.discard()}>{t('Load those')}</button>
      <button type="button" class="btn btn-primary" onclick={() => store.save(true)}>{t('Keep mine')}</button>
    {:else}
      <p>{t('Unsaved changes')}</p>
      <button type="button" class="btn" onclick={() => store.discard()}>{t('Cancel')}</button>
      <button type="button" class="btn btn-primary" disabled={store.isSaving} onclick={() => store.save()}>
        {t('Save')}
      </button>
    {/if}
  </div>
{/if}
