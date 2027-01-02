<script lang="ts">
  import { t } from '../lib/i18n';
  import { labelOf } from '../lib/logic';
  import { store } from '../lib/store.svelte';
  import ProgramIcon from './ProgramIcon.svelte';
  let {
    value,
    label,
    exclude = '',
    isForAll = false,
    onchange,
  }: { value: string; label: string; exclude?: string; /** Also those that are not used in the space that is on. */ isForAll?: boolean; onchange: (key: string) => void } = $props();
  const keys = $derived(
    Object.keys(store.draft.browsers).filter((k) => k !== exclude && (isForAll || k === value || !store.own.unused_browsers.includes(k))),
  );
</script>

<!-- Each icon has its own span: the closed list only notices changes inside one. -->
<select class="field w-56" aria-label={label} {value} onchange={(e) => onchange(e.currentTarget.value)}>
  <button type="button"><selectedcontent></selectedcontent></button>
  {#if !keys.includes(value)}
    <option {value} disabled>{value ? t('{0} (removed)', labelOf(store.draft, value)) : t('Choose a browser')}</option>
  {/if}
  {#each keys as key (key)}
    <option value={key}><span class="grid"><ProgramIcon browser={store.draft.browsers[key]} size={16} /></span><span class="truncate">{labelOf(store.draft, key)}</span></option>
  {/each}
</select>
