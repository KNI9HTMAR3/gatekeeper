<!-- Rules offered because the same browser was picked by hand again and again. -->
<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { slide } from 'svelte/transition';
  import { labelOf, programName, suggestedRule } from '../lib/logic';
  import { spacesOfNew } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import type { Rule, Suggestion } from '../lib/types';
  import Icon from './Icon.svelte';
  import ProgramIcon from './ProgramIcon.svelte';
  let { onadd }: { onadd: (rule: Rule) => void } = $props();
  /** The oldest answers are forgotten beyond this many. */
  const MAX_DISMISSED = 200;

  const c = $derived(store.draft);
  const targetOf = (s: Suggestion) => (s.open_app ? c.apps[s.open_app]?.name : labelOf(c, s.browser));

  function dismiss({ id }: Suggestion) {
    void store.applyNow(({ dismissed_suggestions }) => ({
      dismissed_suggestions: [...dismissed_suggestions.filter((d) => d !== id), id].slice(-MAX_DISMISSED),
    }));
  }
</script>

{#if store.suggestions.length > 0}
  <section class="border-accent bg-accent-soft mb-5 rounded-r-lg border-l-2 py-3 pr-2 pl-4" aria-label="Suggested rules" transition:slide={{ duration: prefersReducedMotion.current ? 0 : 180 }}>
    <h2 class="font-semibold">You keep making the same choice</h2>
    <p class="text-muted text-xs">A rule can do it for you. Based on your history, which stays on this computer.</p>
    <ul class="mt-1.5">
      {#each store.suggestions as s (s.id)}
        <li class="flex min-h-10 items-center gap-3">
          <span class="grid shrink-0">
            {#if s.open_app}<ProgramIcon app={c.apps[s.open_app]} size={20} />{:else}<ProgramIcon browser={c.browsers[s.browser]} size={20} />{/if}
          </span>
          <p class="min-w-0 flex-1 truncate" data-tip="Picked {s.count} of the last {s.total} times">
            {#if s.app}Links from <strong class="font-semibold">{programName(s.app)}</strong>{:else}<strong class="font-semibold">{s.site}</strong>{/if}
            in <strong class="font-semibold">{targetOf(s)}</strong>
            <span class="text-muted">· {s.count} times</span>
          </p>
          <button type="button" class="btn" aria-label="Add a rule for {s.site || programName(s.app)}" onclick={() => onadd({ ...suggestedRule(s), ...spacesOfNew(c, store.space.id) })}>Add rule</button>
          <button type="button" class="icon-btn" aria-label="Do not suggest {s.site || programName(s.app)} again" data-tip="Do not suggest again" onclick={() => dismiss(s)}>
            <Icon name="close" size={16} />
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}
