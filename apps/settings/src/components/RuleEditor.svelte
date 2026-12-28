<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../lib/api';
  import { cleanRule, destinationOf, destinationProblem, KINDS, withDestination } from '../lib/logic';
  import { store } from '../lib/store.svelte';
  import type { Rule } from '../lib/types';
  import DestinationSelect from './DestinationSelect.svelte';
  import Modal from './Modal.svelte';
  let {
    rule,
    isNew,
    onclose,
    oncommit,
  }: { rule: Rule; isNew: boolean; onclose: () => void; oncommit: (rule: Rule) => void } = $props();

  // A private copy, so that Cancel leaves the rule as it was.
  let edited = $state<Rule>(untrack(() => ({ ...rule })));
  let problem = $state('');
  const kind = $derived(KINDS.find((k) => k.value === edited.type));

  async function submit() {
    const next = cleanRule($state.snapshot(edited));
    await store.attempt(async () => {
      const [found] = await api.checkRules([{ ...next, enabled: true }]);
      const hasTarget = next.type === 'protocol' || next.ask || next.open_app || next.browser in store.draft.browsers;
      problem = found?.message ?? (hasTarget ? '' : 'Choose where it opens');
      if (!problem && next.open_app) problem = destinationProblem(store.draft, next);
      if (!problem) oncommit(next);
    });
  }
</script>

<Modal title={isNew ? 'Add a rule' : 'Edit rule'} {onclose} onsubmit={submit}>
  <div class="grid gap-3.5">
    <label class="grid gap-1"><span class="font-medium">When a link matches</span>
      <select class="field" bind:value={edited.type}>
        {#each KINDS as k (k.value)}<option value={k.value}>{k.label}</option>{/each}
      </select>
      <span class="text-muted text-xs">{kind?.hint}</span></label>

    {#if edited.type === 'app+domain'}
      <label class="grid gap-1"><span class="font-medium">Site</span>
        <input class="field" spellcheck="false" placeholder="github.com" bind:value={edited.domain} /></label>
    {:else}
      <label class="grid gap-1"><span class="font-medium">{edited.type === 'app' ? 'App' : 'Site or pattern'}</span>
        <input class="field" spellcheck="false" placeholder={kind?.example} bind:value={edited.match} /></label>
    {/if}
    {#if edited.type !== 'app'}
      <label class="grid gap-1">
        <span class="font-medium">{edited.type === 'app+domain' ? 'App' : 'Only from this app (optional)'}</span>
        <input class="field" spellcheck="false" placeholder="Slack.exe" bind:value={edited.app} /></label>
    {/if}

    {#if edited.type === 'protocol'}
      <label class="grid gap-1"><span class="font-medium">Open with this in front of the link</span>
        <input class="field" spellcheck="false" placeholder="steam://openurl/" bind:value={edited.protocol} /></label>
    {:else}
      <div class="grid gap-1"><span class="font-medium">Open in</span>
        <DestinationSelect value={destinationOf(edited)} onchange={(value) => (edited = withDestination(edited, value))} />
        {#if edited.ask}
          <span class="text-muted text-xs">
            {store.draft.popup_enabled ? 'The popup opens for these links, even without holding a key' : 'The popup is turned off, so the default browser opens instead'}
          </span>
        {:else if edited.open_app}
          <span class="text-muted text-xs">Only for links this app can open. Others go on to the next rule.</span>
        {/if}</div>
    {/if}
    {#if problem}<p class="text-danger font-mono text-xs whitespace-pre-wrap select-text" role="alert">{problem}</p>{/if}
  </div>
  {#snippet actions()}<button class="btn btn-primary">{isNew ? 'Add' : 'Apply'}</button>{/snippet}
</Modal>
