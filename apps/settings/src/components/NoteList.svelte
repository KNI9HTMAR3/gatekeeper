<script lang="ts">
  import type { Notes } from '../lib/notes';
  let { notes }: { notes: Notes[] } = $props();
</script>

<div class="space-y-2 select-text">
  {#each notes as note, i (i)}
    <p class={['leading-relaxed wrap-anywhere', note.isPoint ? 'before:bg-accent relative pl-4 before:absolute before:top-[9px] before:left-0 before:size-1.5 before:rounded-full' : 'text-muted']}>
      {note.text}
    </p>
  {/each}
</div>
