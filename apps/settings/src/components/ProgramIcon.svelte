<!-- The icon a browser or app has on this computer, or a plain symbol if it has none. -->
<script lang="ts">
  import { iconOf } from '../lib/programIcons.svelte';
  import type { Browser, LinkApp } from '../lib/types';
  import Icon from './Icon.svelte';
  let { browser, app, size = 18 }: { browser?: Browser; app?: LinkApp; size?: number } = $props();
  const program = $derived(app ?? browser);
  const source = $derived(program ? iconOf(program) : null);
</script>

{#if source}
  <img class="shrink-0" src={source} width={size} height={size} alt="" draggable="false" />
{:else if source === undefined}
  <!-- Nothing yet, so that the symbol does not flash up first. -->
  <span class="inline-block shrink-0" style:width="{size}px" style:height="{size}px"></span>
{:else}
  <span class="text-muted inline-grid"><Icon name={app ? 'apps' : 'browsers'} {size} /></span>
{/if}
