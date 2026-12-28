<!-- The finer conditions of a rule, for those who know what they look for. -->
<script lang="ts">
  import { KINDS } from '../lib/logic';
  import { PATTERNS } from '../lib/ruleForm';
  import type { Rule } from '../lib/types';
  let { rule = $bindable() }: { rule: Rule } = $props();
  const kinds = KINDS.filter((k) => PATTERNS.includes(k.value));
  const kind = $derived(kinds.find((k) => k.value === rule.type));
</script>

<label class="grid gap-1"><span class="font-medium">Match by</span>
  <select class="field" bind:value={rule.type}>
    {#each kinds as k (k.value)}<option value={k.value}>{k.label}</option>{/each}
  </select>
  <span class="text-muted text-xs">{kind?.hint}</span></label>
<label class="grid gap-1"><span class="font-medium">{rule.type === 'protocol' ? 'Website' : 'Pattern'}</span>
  <input class="field" spellcheck="false" placeholder={kind?.example} bind:value={rule.match} /></label>
<label class="grid gap-1"><span class="font-medium">Only from this app (optional)</span>
  <input class="field" spellcheck="false" placeholder="Slack.exe" bind:value={rule.app} /></label>
{#if rule.type === 'protocol'}
  <label class="grid gap-1"><span class="font-medium">Open with this in front of the link</span>
    <input class="field" spellcheck="false" placeholder="steam://openurl/" bind:value={rule.protocol} /></label>
{/if}
