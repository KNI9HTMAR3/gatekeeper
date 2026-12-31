<script lang="ts">
  import { PAGES } from '../lib/pages';
  import { store } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  import SpaceSwitcher from './SpaceSwitcher.svelte';
  let { isCollapsed }: { isCollapsed: boolean } = $props();
</script>

<!-- The page lies on top and covers the labels when the sidebar is narrow. -->
<nav aria-label="Settings" class="flex shrink-0 flex-col gap-0.5 px-2 pt-2 pb-3 {isCollapsed ? 'w-14' : 'w-50'}">
  {#each PAGES as page, i (page.id)}
    {const isCurrent = $derived(store.page === page.id)}
    {const hasUpdate = $derived(page.id === 'about' && !!store.info?.update.version)}
    {const hasProblem = $derived(page.id === 'rules' && store.problems.length > 0)}
    {const hints = $derived(page.id === 'rules' ? store.suggestions.length : 0)}
    <button
      type="button"
      aria-current={isCurrent ? 'page' : undefined}
      aria-label={hasProblem ? `${page.label}, needs attention` : hasUpdate ? `${page.label}, new version` : hints ? `${page.label}, ${hints} suggested` : page.label}
      data-tip="{page.label} (Ctrl+{i + 1})"
      class="relative flex h-9 items-center gap-3 rounded-md px-[11px] font-medium whitespace-nowrap transition-colors duration-100 {isCurrent
        ? 'bg-raised text-text'
        : 'text-muted hover:bg-hover hover:text-text'}"
      onclick={() => (store.page = page.id)}
    >
      <Icon name={page.icon} />
      <span class={['transition-opacity duration-150', isCollapsed && 'pointer-events-none opacity-0']}>{page.label}</span>
      {#if hasProblem || hasUpdate}
        <span class={[hasProblem ? 'bg-danger' : 'bg-accent', 'absolute size-1.5 rounded-full', isCollapsed ? 'top-1.5 right-1.5' : 'right-3']} data-tip={hasProblem ? 'Some rules need attention' : `Gatekeeper ${store.info?.update.version} is available`}></span>
      {:else if hints > 0}
        <span class={['bg-accent-soft text-accent absolute grid h-4.5 min-w-4.5 place-items-center rounded-full px-1 text-xs tabular-nums', isCollapsed ? 'top-0 right-0' : 'right-2.5']} data-tip="{hints} suggested {hints === 1 ? 'rule' : 'rules'}">{hints}</span>
      {/if}
    </button>
  {/each}
  <SpaceSwitcher {isCollapsed} />
</nav>
