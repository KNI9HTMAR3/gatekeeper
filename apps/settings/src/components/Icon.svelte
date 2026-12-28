<script lang="ts">
  import { icons, type IconName } from '../lib/icons';
  let { name, size = 18 }: { name: IconName; size?: number } = $props();
</script>

<span class="inline-grid shrink-0" style:width="{size}px" style:height="{size}px" aria-hidden="true">
  <!-- Only our own bundled files. -->
  {@html icons[name]}
</span>

<style>
  span :global(svg) {
    width: 100%;
    height: 100%;
  }
</style>
