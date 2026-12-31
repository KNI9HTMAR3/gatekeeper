<!-- Shown while there are no rules: what they are for, as examples to start from. -->
<script lang="ts">
  import type { IconName } from '../lib/icons';
  import type { NewRule } from '../lib/store.svelte';
  import Icon from './Icon.svelte';
  let { fallback, popupKey, onpick }: { /** Where links open now. */ fallback: string; /** Empty if the popup is off. */ popupKey: string; onpick: (rule: NewRule) => void } = $props();

  const IDEAS: { icon: IconName; title: string; example: string; rule: NewRule }[] = [
    { icon: 'browsers', title: 'Send a website to one browser', example: 'GitHub always opens in your work profile', rule: {} },
    { icon: 'apps', title: 'Send an app’s links to one browser', example: 'Links you click in Slack open in Edge', rule: { app: '' } },
    { icon: 'popup', title: 'Ask me each time for a website', example: 'YouTube links show the popup first', rule: { ask: true } },
    { icon: 'block', title: 'Block a website', example: 'Links to it ask before they open anything', rule: { block: true } },
  ];
</script>

<section class="pt-4" aria-label="Ideas for a first rule">
  <h2 class="font-display text-lg font-semibold">No rules yet</h2>
  <p class="text-muted mt-0.5 mb-3">Every link opens in {fallback}. A rule sends some of them elsewhere. What would you like to do?</p>
  <ul class="border-line border-t">
    {#each IDEAS as idea (idea.title)}
      <li class="border-line border-b">
        <button type="button" class="hover:bg-hover group flex w-full items-center gap-4 rounded-md px-2 py-3.5 text-left transition-colors duration-150" onclick={() => onpick(idea.rule)}>
          <span class="bg-accent-soft text-accent grid size-9 shrink-0 place-items-center rounded-lg"><Icon name={idea.icon} size={18} /></span>
          <span class="min-w-0 flex-1"><span class="block font-medium">{idea.title}</span><span class="text-muted block text-xs">{idea.example}</span></span>
          <span class="text-muted group-hover:text-accent grid"><Icon name="plus" size={16} /></span>
        </button>
      </li>
    {/each}
  </ul>
  {#if popupKey}
    <p class="text-muted mt-4 text-xs">You can also make rules as you go: hold {popupKey} while you click a link, and have the popup remember your choice.</p>
  {/if}
</section>
