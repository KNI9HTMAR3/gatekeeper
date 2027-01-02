<script lang="ts">
  import { t } from '../lib/i18n';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { smallLogo } from '../lib/logo';
  import Icon from './Icon.svelte';
  import Search from './Search.svelte';
  let {
    isPlain,
    isSearching = $bindable(),
  }: { /** Without navigation. */ isPlain: boolean; isSearching: boolean } = $props();
  const current = getCurrentWindow();
  const control = 'text-muted hover:text-text hover:bg-hover grid h-12 w-11 place-items-center transition-colors duration-100';
</script>

<header data-tauri-drag-region class="relative z-20 grid h-12 shrink-0 grid-cols-[1fr_auto_1fr] items-center">
  <div data-tauri-drag-region class="flex items-center pl-[21px]">
    <!-- Our own file. It starts where the icons below it do. -->
    <span class="pointer-events-none [&>svg]:block [&>svg]:h-[18px]">{@html smallLogo}</span>
  </div>
  {#if isPlain}<span data-tauri-drag-region></span>{:else}<Search bind:isOpen={isSearching} />{/if}
  <div class="flex justify-self-end">
    <button type="button" class={control} aria-label={t('Minimize')} onclick={() => current.minimize()}>
      <Icon name="minimize" size={16} />
    </button>
    <button type="button" class={control} aria-label={t('Maximize')} onclick={() => current.toggleMaximize()}>
      <Icon name="maximize" size={16} />
    </button>
    <button
      type="button"
      class="text-muted grid h-12 w-11 place-items-center transition-colors duration-100 hover:bg-[#c42b1c] hover:text-white"
      aria-label={t('Close')}
      onclick={() => current.close()}
    >
      <Icon name="close" size={16} />
    </button>
  </div>
</header>
