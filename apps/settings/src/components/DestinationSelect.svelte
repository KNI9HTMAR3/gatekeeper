<!-- Where a rule sends its links: the popup, a browser or an app. -->
<script lang="ts">
  import { labelOf } from '../lib/logic';
  import { store } from '../lib/store.svelte';
  import ProgramIcon from './ProgramIcon.svelte';
  let { value, onchange }: { value: string; onchange: (value: string) => void } = $props();
  const c = $derived(store.draft);
  const values = $derived([
    'ask',
    ...Object.keys(c.browsers).map((k) => `browser:${k}`),
    ...Object.keys(c.apps).map((k) => `app:${k}`),
  ]);
</script>

<select class="field w-full" aria-label="Open in" {value} onchange={(e) => onchange(e.currentTarget.value)}>
  <button type="button"><selectedcontent></selectedcontent></button>
  {#if !values.includes(value)}<option {value} disabled>Choose where it opens</option>{/if}
  <option value="ask">Ask every time (show the popup)</option>
  <optgroup label="Browsers">
    {#each Object.entries(c.browsers) as [key, browser] (key)}
      <option value="browser:{key}"><span class="grid"><ProgramIcon {browser} size={16} /></span><span class="truncate">{labelOf(c, key)}</span></option>
    {/each}
  </optgroup>
  {#if Object.keys(c.apps).length > 0}
    <optgroup label="Apps">
      {#each Object.entries(c.apps) as [key, app] (key)}
        <option value="app:{key}"><span class="grid"><ProgramIcon {app} size={16} /></span><span class="truncate">{app.name}</span></option>
      {/each}
    </optgroup>
  {/if}
</select>
