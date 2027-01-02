<!-- Shows what a settings file would do, before any of it is used. -->
<script lang="ts">
  import { many, t } from '../lib/i18n';
  import { describeRule, destinationOf, formatClock, labelOf } from '../lib/logic';
  import { describeSchedule } from '../lib/schedule';
  import { either, MAX_SPACES, spaceNames } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import { merge, type Program, programsIn, type RulesMode, visible } from '../lib/transfer';
  import type { Config, Detected, DetectedApp, Incoming, Rule } from '../lib/types';
  import Modal from './Modal.svelte';
  import Segmented from './Segmented.svelte';

  let {
    incoming,
    found,
    onclose,
    onapply,
  }: {
    incoming: Incoming;
    found: { browsers: Detected[]; apps: DetectedApp[] };
    onclose: () => void;
    onapply: (config: Config) => void;
  } = $props();

  const RULES: { value: RulesMode; label: string }[] = [
    { value: 'add', label: t('Add to mine') },
    { value: 'replace', label: t('Replace mine') },
    { value: 'skip', label: t('Leave out') },
  ];

  const programs = $derived(programsIn(store.draft, incoming, found));
  const isSafe = (p: Program) => p.isTrusted && !p.isMissing;
  // svelte-ignore state_referenced_locally
  let allowed = $state(programs.filter(isSafe).map((p) => p.id));
  let rules = $state<RulesMode>('add');
  let hasPreferences = $state(true);

  const merged = $derived(merge(store.draft, incoming.config, { programs: allowed, rules, hasPreferences }));
  const added = $derived(merged.rules > 0 ? merged.config.rules.slice(-merged.rules) : []);
  const isUnchanged = $derived(JSON.stringify(merged.config) === JSON.stringify(store.draft));
  const hasUnknown = $derived(programs.some((p) => !p.isTrusted));

  const summary = $derived(
    [
      merged.browsers && many('{0} browser|{0} browsers', merged.browsers),
      merged.apps && many('{0} app|{0} apps', merged.apps),
      merged.rules && many('{0} rule|{0} rules', merged.rules),
      merged.spaces && many('{0} space|{0} spaces', merged.spaces),
    ]
      .filter(Boolean)
      .join(', '),
  );

  function condition(rule: Rule): string {
    const { app, link } = describeRule(rule);
    return visible([link, app && t('if clicked in {0}', app), rule.spaces?.length && t('in {0}', either(spaceNames(merged.config, rule.spaces))), rule.schedule && describeSchedule(rule.schedule, formatClock)].filter(Boolean).join(' ')) || t('Every link');
  }

  function destination(rule: Rule): string {
    if (rule.type === 'protocol') return visible(rule.protocol ?? '');
    const to = destinationOf(rule);
    if (to === 'ask') return t('Ask');
    if (to === 'block') return t('Blocked');
    return visible(rule.open_app ? (merged.config.apps[rule.open_app]?.name ?? '') : rule.private ? t('{0}, private window', labelOf(merged.config, rule.browser)) : labelOf(merged.config, rule.browser));
  }
</script>

<Modal title={t('Import settings')} isWide {onclose} onsubmit={() => onapply(merged.config)}>
  {#if programs.length > 0}
    <h3 class="font-semibold">{t('Programs in this file')}</h3>
    <p class="text-muted mb-2 text-xs">
      {hasUnknown
        ? t('Betterlink would start these when you open a link. Tick only the ones you know.')
        : t('All of these are installed on this computer.')}
    </p>
    <ul class="mb-5">
      {#each programs as p (p.id)}
        <li>
          <label class="hover:bg-hover -mx-2 flex items-start gap-3 rounded-md px-2 py-2">
            <input type="checkbox" class="accent-accent mt-0.5 size-4 shrink-0" value={p.id} bind:group={allowed} />
            <span class="min-w-0 flex-1">
              <span class="block font-medium wrap-anywhere">{p.name}</span>
              <!-- Laid out strictly left to right, so that no script can reorder it. -->
              <span dir="ltr" class="text-muted block font-mono text-xs wrap-anywhere whitespace-pre-wrap [unicode-bidi:bidi-override]">{p.detail}</span>
            </span>
            {#if p.isMissing}
              <span class="text-danger shrink-0 text-xs font-medium">{t('Not on this computer')}</span>
            {:else if !p.isTrusted}
              <span class="text-danger shrink-0 text-xs font-medium">{t('Not recognized')}</span>
            {/if}
          </label>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="border-line flex min-h-13 items-center justify-between gap-6 border-t">
    <p class="font-medium">{t('Rules')}</p>
    <Segmented label={t('Rules')} value={rules} options={RULES} onchange={(mode) => (rules = mode)} />
  </div>
  <label class="border-line flex min-h-13 items-center gap-3 border-t">
    <span class="flex-1">
      <span class="block font-medium">{t('Preferences')}</span>
      <span class="text-muted block text-xs">{t('Default browser, popup, click actions, spaces, link cleaning and theme')}</span>
    </span>
    <input type="checkbox" class="accent-accent size-4" bind:checked={hasPreferences} />
  </label>

  <div class="border-line border-t pt-4" aria-live="polite">
    <p class="font-medium">
      {isUnchanged ? t('You already have all of this.') : summary ? t('Adds {0}.', summary) : t('Changes existing settings only.')}
    </p>
    {#if rules === 'replace' && store.draft.rules.length > 0}
      <p class="text-danger text-xs">{t('Removes your {0}.', many('{0} rule|{0} rules', store.draft.rules.length))}</p>
    {/if}
    {#if merged.keptApps.length > 0}
      <p class="text-muted text-xs">{t('Keeps your own sites for {0}.', merged.keptApps.join(', '))}</p>
    {/if}
    {#if merged.leftOutSpaces > 0}
      <p class="text-muted text-xs">{t('Leaves out {0}, because there is room for {1}. Their rules are turned off.', many('{0} space|{0} spaces', merged.leftOutSpaces), MAX_SPACES)}</p>
    {/if}
    {#if merged.leftOut > 0}
      <p class="text-muted text-xs">
        {t('Leaves out {0} for browsers or apps that are not set up here or not ticked.', many('{0} rule|{0} rules', merged.leftOut))}
      </p>
    {/if}
  </div>
  {#if added.length > 0}
    <details class="mt-2">
      <summary class="text-muted hover:text-text w-fit rounded text-xs font-medium">{t('Show the new rules')}</summary>
      <ul class="mt-1">
        {#each added as rule (rule.id)}
          <li class="border-line flex gap-4 border-b py-1.5 text-xs last:border-b-0">
            <span class="min-w-0 flex-1 wrap-anywhere">{condition(rule)}</span>
            <span class="text-muted max-w-60 text-right wrap-anywhere">{destination(rule)}{rule.enabled ? '' : ' (off)'}</span>
          </li>
        {/each}
      </ul>
    </details>
  {/if}
  {#snippet actions()}<button class="btn btn-primary" disabled={isUnchanged}>{t('Import')}</button>{/snippet}
</Modal>
