<!-- From the icon font that Windows has, as in the popup. -->
<script lang="ts">
  import { glyphOf } from '../lib/spaces';
  let { icon, size = 16 }: { icon: string; size?: number } = $props();
</script>

<span class="grid shrink-0 place-items-center leading-none" style:width="{size}px" style:height="{size}px" style:font-size="{size}px" aria-hidden="true">{glyphOf(icon)}</span>

<style>
  span {
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets';
  }
</style>
