<!-- Where a rule sends its links: the popup, a browser, an app or nowhere. -->
<script lang="ts">
  import { labelOf } from '../lib/logic';
  import { store } from '../lib/store.svelte';
  import ProgramIcon from './ProgramIcon.svelte';
  let { value, onchange }: { value: string; onchange: (value: string) => void } = $props();
  const c = $derived(store.draft);
  // Those used in this space, and what was chosen before.
  const browsers = $derived(Object.entries(c.browsers).filter(([k]) => value === `browser:${k}` || !store.own.unused_browsers.includes(k)));
  const apps = $derived(Object.entries(c.apps).filter(([k]) => value === `app:${k}` || !store.own.unused_apps.includes(k)));
  const values = $derived([
    'ask',
    'block',
    ...browsers.map(([k]) => `browser:${k}`),
    ...apps.map(([k]) => `app:${k}`),
  ]);
</script>

<select class="field w-full" aria-label="Open in" {value} onchange={(e) => onchange(e.currentTarget.value)}>
  <button type="button"><selectedcontent></selectedcontent></button>
  {#if !values.includes(value)}<option {value} disabled>Choose where it opens</option>{/if}
  <option value="ask">Ask every time (show the popup)</option>
  <option value="block">Nowhere (block them)</option>
  <optgroup label="Browsers">
    {#each browsers as [key, browser] (key)}
      <option value="browser:{key}"><span class="grid"><ProgramIcon {browser} size={16} /></span><span class="truncate">{labelOf(c, key)}</span></option>
    {/each}
  </optgroup>
  {#if apps.length > 0}
    <optgroup label="Apps">
      {#each apps as [key, app] (key)}
        <option value="app:{key}"><span class="grid"><ProgramIcon {app} size={16} /></span><span class="truncate">{app.name}</span></option>
      {/each}
    </optgroup>
  {/if}
</select>
