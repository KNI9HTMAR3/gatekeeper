<script lang="ts">
  import { t } from '../lib/i18n';
  import type { Snippet } from 'svelte';
  let {
    title,
    isWide = false,
    closeLabel = t('Cancel'),
    onclose,
    onsubmit,
    children,
    actions,
  }: {
    title: string;
    isWide?: boolean;
    closeLabel?: string;
    onclose: () => void;
    onsubmit: () => void;
    children: Snippet;
    actions?: Snippet;
  } = $props();
  const id = $props.id();

  function open(node: HTMLDialogElement) {
    node.showModal();
    return () => node.close();
  }
</script>

<dialog
  {@attach open}
  aria-labelledby={id}
  class={['bg-surface text-text border-line-strong m-auto rounded-xl border shadow-2xl', isWide ? 'w-[620px]' : 'w-[480px]']}
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      onsubmit();
    }}
  >
    <h2 {id} class="px-5 pt-5 pb-3 text-base font-semibold">{title}</h2>
    <!-- Gets the focus first if it scrolls, where an outline would only look broken. -->
    <div class="max-h-[60vh] overflow-y-auto focus-visible:outline-none px-5 pb-5">{@render children()}</div>
    <footer class="border-line bg-bg flex justify-end gap-2 border-t px-5 py-3">
      <button type="button" class="btn" onclick={onclose}>{closeLabel}</button>
      {@render actions?.()}
    </footer>
  </form>
</dialog>

<style>
  dialog::backdrop {
    background: #0000008c;
  }
  dialog[open] {
    animation: rise 180ms var(--ease);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
