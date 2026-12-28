<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from './Icon.svelte';
  import Search from './Search.svelte';
  let {
    isCollapsed,
    isPlain,
    isSearching = $bindable(),
    ontoggle,
  }: { isCollapsed: boolean; /** Without navigation. */ isPlain: boolean; isSearching: boolean; ontoggle: () => void } = $props();
  const current = getCurrentWindow();
  const control = 'text-muted hover:text-text hover:bg-hover grid h-12 w-11 place-items-center transition-colors duration-100';
</script>

<header data-tauri-drag-region class="relative z-20 grid h-12 shrink-0 grid-cols-[1fr_auto_1fr] items-center">
  <div data-tauri-drag-region class="flex items-center gap-2 pl-2">
    {#if !isPlain}<button
      type="button"
      class="text-muted hover:bg-hover hover:text-text grid h-8 w-10 place-items-center rounded-md transition-colors duration-100"
      aria-label="Sidebar"
      aria-expanded={!isCollapsed}
      data-tip="{isCollapsed ? 'Show' : 'Hide'} labels (Ctrl+B)"
      onclick={ontoggle}
    >
      <Icon name="sidebar" size={18} />
    </button>{/if}
    <span class="text-accent pointer-events-none grid"><Icon name="gatekeeper" size={16} /></span>
    <span class="pointer-events-none font-semibold">Gatekeeper</span>
  </div>
  {#if isPlain}<span data-tauri-drag-region></span>{:else}<Search bind:isOpen={isSearching} />{/if}
  <div class="flex justify-self-end">
    <button type="button" class={control} aria-label="Minimize" onclick={() => current.minimize()}>
      <Icon name="minimize" size={16} />
    </button>
    <button type="button" class={control} aria-label="Maximize" onclick={() => current.toggleMaximize()}>
      <Icon name="maximize" size={16} />
    </button>
    <button
      type="button"
      class="text-muted grid h-12 w-11 place-items-center transition-colors duration-100 hover:bg-[#c42b1c] hover:text-white"
      aria-label="Close"
      onclick={() => current.close()}
    >
      <Icon name="close" size={16} />
    </button>
  </div>
</header>
