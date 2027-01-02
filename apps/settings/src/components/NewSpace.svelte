<script lang="ts">
  import { t } from '../lib/i18n';
  import { untrack } from 'svelte';
  import { addSpace, allSpaces, colorOf, freeColor, freeIcon, MAX_NAME, spaceById, spaceProblem } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import type { Space } from '../lib/types';
  import Modal from './Modal.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  import SpaceLooks from './SpaceLooks.svelte';
  let { onclose }: { onclose: () => void } = $props();

  const c = $derived(store.draft);
  let space = $state.raw<Space>(
    untrack(() => ({ id: crypto.randomUUID().slice(0, 8), name: '', icon: freeIcon(store.draft), color: freeColor(store.draft) })),
  );
  let problem = $state('');

  function submit() {
    problem = spaceProblem(space, allSpaces(c));
    if (problem) return;
    const [looks, from, now] = [{ ...space, name: space.name.trim() }, store.space.id, new Date()];
    void store.applyNow((config) => addSpace(config, looks, spaceById(config, from) ?? config.home, now));
    store.page = 'general';
    onclose();
  }
</script>

<Modal title={t('New space')} {onclose} onsubmit={submit}>
  <div class="grid gap-4" style:--accent={colorOf(space.color, c.theme)} style:--accent-soft="color-mix(in srgb, var(--accent) 13%, transparent)">
    <p class="text-muted -mt-1">{t('It starts with the browsers, apps and popup of {0}. After that, each space goes its own way.', store.space.name)}</p>
    <label class="grid gap-1"><span class="font-medium">{t('Name')}</span>
      <span class="flex gap-2.5">
        <span class="bg-accent-soft text-accent grid size-10 shrink-0 place-items-center rounded-lg"><SpaceIcon icon={space.icon} size={18} /></span>
        <input class="field h-10 flex-1" maxlength={MAX_NAME} placeholder={t('Work')} spellcheck="false" value={space.name} oninput={(e) => {
          space = { ...space, name: e.currentTarget.value };
          problem = '';
        }} />
      </span></label>
    <SpaceLooks icon={space.icon} color={space.color} onchange={(looks) => (space = { ...space, ...looks })} />
    {#if problem}<p class="text-danger text-xs" role="alert">{problem}</p>{/if}
  </div>
  {#snippet actions()}<button class="btn btn-primary">{t('Add space')}</button>{/snippet}
</Modal>
