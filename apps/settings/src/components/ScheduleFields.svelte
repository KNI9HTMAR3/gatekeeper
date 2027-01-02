<!-- Days, times and optionally the first and last day. -->
<script lang="ts">
  import { t } from '../lib/i18n';
  import { DAYS } from '../lib/schedule';
  import type { Schedule } from '../lib/types';
  import Chip from './Chip.svelte';
  import Icon from './Icon.svelte';
  let { schedule = $bindable() }: { schedule: Schedule } = $props();

  let isAskingDates = $state(false);
  const hasDates = $derived(isAskingDates || !!(schedule.first_day || schedule.last_day));

  function toggleDay(day: number) {
    const days = schedule.days.includes(day) ? schedule.days.filter((d) => d !== day) : [...schedule.days, day].sort((a, b) => a - b);
    schedule = { ...schedule, days };
  }

  function clearDates() {
    isAskingDates = false;
    schedule = { ...schedule, first_day: '', last_day: '' };
  }
</script>

<div class="grid gap-3">
  <div role="group" aria-label={t('Days')} class="grid grid-cols-7 gap-1.5">
    {#each DAYS as day, i (day)}
      <Chip isOn={schedule.days.includes(i + 1)} onclick={() => toggleDay(i + 1)}>{day}</Chip>
    {/each}
  </div>
  <div class="flex items-center gap-2.5">
    <label class="flex items-center gap-2.5">{t('From')} <input type="time" class="field h-9 w-28" value={schedule.from} oninput={(e) => (schedule = { ...schedule, from: e.currentTarget.value })} /></label>
    <label class="flex items-center gap-2.5">{t('to')} <input type="time" class="field h-9 w-28" value={schedule.to} oninput={(e) => (schedule = { ...schedule, to: e.currentTarget.value })} /></label>
    {#if schedule.from && schedule.from === schedule.to}
      <span class="text-muted text-xs">{t('All day')}</span>
    {:else if schedule.from && schedule.to && schedule.from > schedule.to}
      <span class="text-muted text-xs">{t('Ends the next day')}</span>
    {/if}
  </div>
  {#if hasDates}
    <div class="flex items-end gap-2.5">
      <label class="grid flex-1 gap-1"><span class="text-muted text-xs">{t('First day, if any')}</span>
        <input type="date" class="field h-9" min="1970-01-01" max="9999-12-31" value={schedule.first_day ?? ''} onchange={(e) => (schedule = { ...schedule, first_day: e.currentTarget.value })} /></label>
      <label class="grid flex-1 gap-1"><span class="text-muted text-xs">{t('Last day, if any')}</span>
        <input type="date" class="field h-9" min={schedule.first_day || '1970-01-01'} max="9999-12-31" value={schedule.last_day ?? ''} onchange={(e) => (schedule = { ...schedule, last_day: e.currentTarget.value })} /></label>
      <button type="button" class="icon-btn mb-1" aria-label={t('Remove the dates')} data-tip={t('Remove the dates')} onclick={clearDates}><Icon name="close" size={14} /></button>
    </div>
  {:else}
    <button type="button" class="text-accent justify-self-start hover:underline" onclick={() => (isAskingDates = true)}>{t('Only between certain dates…')}</button>
  {/if}
</div>
