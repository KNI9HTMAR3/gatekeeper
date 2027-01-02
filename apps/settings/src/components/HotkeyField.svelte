<!-- A key that works in every program: select it, then press the new one. -->
<script lang="ts">
  import { t } from '../lib/i18n';
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { heldKeys, hotkeyOf, isUsable } from '../lib/hotkey';
  import { store } from '../lib/store.svelte';
  import type { KeyPurpose } from '../lib/types';
  import Icon from './Icon.svelte';
  let { value, purpose, other, label, onchange }: { value: string; purpose: KeyPurpose; /** The key that Betterlink uses for something else. */ other: string; label: string; onchange: (value: string) => void } = $props();

  let isListening = $state(false);
  let held = $state.raw<string[]>([]);
  let problem = $state('');
  const shown = $derived(isListening ? held : value.split('+').filter(Boolean));

  const cannotUse = (key: string) => t('{0} is taken by another program or types a character', key);

  onMount(async () => {
    const known = value;
    if (known && (await api.isKeyUseless(purpose)) && value === known) problem = cannotUse(known);
  });

  function listen(isOn: boolean) {
    isListening = isOn;
    held = [];
  }

  async function pressed(event: KeyboardEvent) {
    if (!isListening || event.key === 'Tab') return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === 'Escape') return listen(false);
    const key = hotkeyOf(event);
    held = heldKeys(event);
    if (!key || event.repeat) return;
    if (!isUsable(key)) {
      problem = t('Hold two of Ctrl, Alt and Shift with it');
      return;
    }
    listen(false);
    if (key === other) {
      problem = t('Betterlink already uses {0} for something else', key);
      return;
    }
    await store.attempt(async () => {
      const isFree = await api.isKeyFree(key, purpose);
      problem = isFree ? '' : cannotUse(key);
      if (isFree) onchange(key);
    });
  }
</script>

{#if problem}<span class="text-danger text-xs" role="alert">{problem}</span>{/if}
<button
  type="button"
  class={['hover:bg-hover flex h-8 items-center gap-1 rounded-md px-2 font-medium transition-colors duration-100', isListening && 'bg-accent-soft']}
  aria-label="{label}: {value || t('Off')}"
  onclick={() => {
    problem = '';
    listen(true);
  }}
  onkeydown={pressed}
  onkeyup={(e) => isListening && (held = heldKeys(e))}
  onblur={() => listen(false)}
>
  {#each shown as key (key)}<kbd class="keycap w-auto! px-1.5">{key}</kbd>{:else}<span class="text-muted">{isListening ? t('Press the keys…') : t('Off')}</span>{/each}
</button>
{#if value}
  <button
    type="button"
    class="icon-btn"
    aria-label={t('Turn off')}
    onclick={() => {
      problem = '';
      onchange('');
    }}><Icon name="close" size={14} /></button
  >
{/if}
