<!-- What the space that is on is called, how it looks and when it turns on. -->
<script lang="ts">
  import { gap, many, t } from '../lib/i18n';
  import { prefersReducedMotion } from 'svelte/motion';
  import { slide } from 'svelte/transition';
  import { cleanSchedule, scheduleProblem, WORK_HOURS } from '../lib/schedule';
  import { allSpaces, editSpace, HOME, MAX_NAME, moveSpace, spaceProblem } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import type { Schedule, Space } from '../lib/types';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import ScheduleFields from './ScheduleFields.svelte';
  import Section from './Section.svelte';
  import Setting from './Setting.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  import SpaceLooks from './SpaceLooks.svelte';
  import Toggle from './Toggle.svelte';
  let { space }: { space: Space } = $props();

  const c = $derived(store.draft);
  const isHome = $derived(space.id === HOME);
  const at = $derived(c.spaces.findIndex((s) => s.id === space.id));
  /** Takes the place of the first space if that is deleted. */
  const heir = $derived(isHome ? c.spaces[0] : undefined);
  const ownRules = $derived(c.rules.filter((r) => r.enabled && r.spaces?.length === 1 && r.spaces[0] === space.id).length);
  /** What is typed, which only becomes the name if it can be one. */
  let name = $derived(space.name);
  let nameProblem = $state('');
  /** Turning it off and on again keeps the times. */
  let last = $state.raw<Schedule>(WORK_HOURS);
  let schedule = $derived<Schedule>(space.schedule ?? last);
  const timeProblem = $derived(space.schedule ? scheduleProblem(schedule) : '');
  let hasLooks = $state(false);
  let isRemoving = $state(false);

  const edit = (change: Partial<Space>) => (store.draft = editSpace(c, space.id, change, new Date()));

  function rename(text: string) {
    const others = allSpaces(c).filter((s) => s.id !== space.id);
    nameProblem = spaceProblem({ ...space, name: text, schedule: undefined }, others);
    if (!nameProblem) edit({ name: text.trim() });
    name = text;
  }

  function setSchedule(next: Schedule) {
    if (!scheduleProblem(next)) edit({ schedule: cleanSchedule(next) });
    schedule = next;
  }

  function remove() {
    isRemoving = false;
    store.deleteSpace(space.id);
  }
</script>

<Section title={t('This space')}>
  <Setting title={t('Name and look')} hint={nameProblem}>
    <button type="button" class="bg-accent-soft text-accent grid size-8 place-items-center rounded-md" aria-label={t('Icon and colour')} aria-expanded={hasLooks} data-tip={t('Change the icon and colour')} onclick={() => (hasLooks = !hasLooks)}><SpaceIcon icon={space.icon} /></button>
    <input
      class="field w-56"
      maxlength={MAX_NAME}
      spellcheck="false"
      aria-label={t('Name of this space')}
      aria-invalid={nameProblem !== ''}
      value={name}
      oninput={(e) => rename(e.currentTarget.value)}
      onblur={() => {
        name = space.name;
        nameProblem = '';
      }}
    />
  </Setting>
  {#if hasLooks}
    <div class="border-line border-b py-4" transition:slide={{ duration: prefersReducedMotion.current ? 0 : 180 }}>
      <SpaceLooks icon={space.icon} color={space.color} onchange={edit} />
    </div>
  {/if}
  {#if !isHome}
    <Setting title={t('Turn on by itself')} hint={t('If you switch by hand, that lasts until a space is next scheduled to start or end')}>
      <Toggle checked={space.schedule !== undefined} label={t('Turn on by itself')} onchange={(isOn) => {
        last = space.schedule ?? last;
        edit({ schedule: isOn ? last : undefined });
      }} />
    </Setting>
    {#if space.schedule}
      <div class="border-line border-b py-4">
        <ScheduleFields bind:schedule={() => schedule, setSchedule} />
        {#if timeProblem}<p class="text-danger mt-3 text-xs" role="alert">{t('{0}. Until then the previous times count.', timeProblem)}</p>{/if}
      </div>
    {/if}
    {#if c.spaces.length > 1}
      <Setting title={t('Order')} hint={t('If the times of two spaces overlap, the first one is used')}>
        <button type="button" class="icon-btn aria-disabled:opacity-35" aria-label={t('Move forward')} aria-disabled={at === 0} onclick={() => (store.draft = moveSpace(c, space.id, at - 1, new Date()))}><span class="grid rotate-90"><Icon name="chevron" size={16} /></span></button>
        <span class="text-muted w-12 text-center text-xs tabular-nums" aria-live="polite">{t('{0} of {1}', at + 1, c.spaces.length)}</span>
        <button type="button" class="icon-btn aria-disabled:opacity-35" aria-label={t('Move back')} aria-disabled={at === c.spaces.length - 1} onclick={() => (store.draft = moveSpace(c, space.id, at + 1, new Date()))}><span class="grid -rotate-90"><Icon name="chevron" size={16} /></span></button>
      </Setting>
    {/if}
  {/if}
  {#if c.spaces.length > 0}
    <Setting title={t('Delete this space')} hint={t('Your browsers, apps and history stay')}>
      <button type="button" class="btn btn-delete" onclick={() => (isRemoving = true)}><Icon name="trash" size={16} />{t('Delete')}</button>
    </Setting>
  {/if}
</Section>

{#if isRemoving}
  <Modal title={t('Delete {0}?', space.name)} onclose={() => (isRemoving = false)} onsubmit={remove}>
    <p class="text-muted">
      {[
        t('Its settings are gone once you save.'),
        heir && (heir.schedule ? t('{0} becomes your first space, which is on whenever no other one is, so its schedule goes too.', heir.name) : t('{0} becomes your first space.', heir.name)),
        ownRules > 0 && many('One rule is only for this space. It moves to “All spaces” and is turned off.|{0} rules are only for this space. They move to “All spaces” and are turned off.', ownRules),
      ]
        .filter(Boolean)
        .join(gap())}
    </p>
    {#snippet actions()}<button class="btn btn-danger">{t('Delete')}</button>{/snippet}
  </Modal>
{/if}
