<!-- First start: from nothing to links that open where they should. -->
<script lang="ts">
  import { t } from '../lib/i18n';
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../lib/api';
  import { loadIcons } from '../lib/programIcons.svelte';
  import { type Looks, READY_SPACES, withAnswers } from '../lib/setup';
  import { colorOf, MAX_NAME, MAX_SPACES, spaceProblem } from '../lib/spaces';
  import { store } from '../lib/store.svelte';
  import type { Detected, Modifier } from '../lib/types';
  import Icon from './Icon.svelte';
  import Chip from './Chip.svelte';
  import ProgramIcon from './ProgramIcon.svelte';
  import Segmented from './Segmented.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  import SpaceLooks from './SpaceLooks.svelte';
  import Toggle from './Toggle.svelte';

  const STEPS = [t('Browsers'), t('Spaces'), t('Choosing'), 'Windows'];
  const MODIFIERS: { value: Modifier; label: string }[] = [
    { value: 'Shift', label: 'Shift' },
    { value: 'Ctrl', label: 'Ctrl' },
    { value: 'Alt', label: 'Alt' },
  ];

  let step = $state(0);
  let found = $state.raw<Detected[] | null>(null);
  let picked = $state<string[]>([]);
  let favourite = $state('');
  let modifier = $state<Modifier>('Shift');
  let isAlwaysAsking = $state(false);
  let home = $state.raw<Looks>(untrack(() => ({ name: store.draft.home.name, icon: store.draft.home.icon, color: store.draft.home.color })));
  let spaceError = $state('');
  let wanted = $state.raw<readonly string[]>([]);
  let isBusy = $state(false);
  let heading = $state<HTMLElement>();

  const nameOf = (d: Detected) => d.browser.display_name || d.key;
  const chosen = $derived((found ?? []).filter((d) => picked.includes(d.key)));
  const main = $derived(chosen.find((d) => d.key === favourite) ?? chosen[0]);
  const isSameName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();
  /** Two spaces cannot have the same name. */
  const ready = $derived(READY_SPACES.filter((s) => !isSameName(s.name, home.name)));
  const others = $derived(ready.filter((s) => wanted.includes(s.name)));
  const isConnected = $derived(store.info?.registered && store.info.is_default);

  onMount(async () => {
    await store.attempt(async () => {
      const browsers = await api.detectBrowsers();
      picked = browsers.map((d) => d.key);
      favourite = browsers[0]?.key ?? '';
      found = browsers;
      const all = Object.fromEntries(browsers.map((d) => [d.key, d.browser]));
      void loadIcons({ browsers: all, apps: {} });
    });
    found ??= [];
  });

  async function go(to: number) {
    step = to;
    await tick();
    // Read out, and the keyboard goes on from here.
    heading?.focus();
  }

  function finishSpaces() {
    spaceError = spaceProblem({ ...home, id: '' }, []);
    if (!spaceError) void go(2);
  }

  async function finishQuestions() {
    if (isBusy) return;
    isBusy = true;
    await saveAnswers();
    isBusy = false;
  }

  async function saveAnswers() {
    // The background program may have written the file since.
    await store.refresh();
    const before = store.draft;
    store.draft = withAnswers(before, { picked: chosen, favourite: main?.key ?? '', modifier, isAlwaysAsking, home, others });
    await store.save();
    if (!store.isDirty) return go(3);
    if (store.hasConflict) store.notify(t('Something else changed the settings just now. Try again.'), true);
    await store.discard();
  }
</script>

<div class="bg-surface border-line flex min-h-0 flex-1 border-t">
  <ol class="border-line bg-bg w-52 shrink-0 border-r px-6 pt-14 max-[860px]:w-40 max-[860px]:px-4" aria-label={t('Setup steps')}>
    {#each STEPS as name, i (name)}
      <li
        class={['flex h-10 items-center gap-3 font-medium', i === step ? 'text-text' : 'text-muted']}
        aria-current={i === step ? 'step' : undefined}
      >
        <span
          class={[
            'grid size-6 place-items-center rounded-full border text-xs font-semibold',
            i < step ? 'bg-accent-soft text-accent border-transparent' : i === step ? 'border-accent text-accent' : 'border-line-strong',
          ]}
        >
          {#if i < step}<Icon name="check" size={14} />{:else}{i + 1}{/if}
        </span>
        {name}
      </li>
    {/each}
  </ol>

  <div class="flex min-w-0 flex-1 flex-col">
    <div class="min-h-0 flex-1 overflow-y-auto px-14 pt-14 pb-8 max-[860px]:px-8">
      {#key step}
        <section class="step max-w-140">
          <h1 bind:this={heading} tabindex="-1" class="outline-none">
            {[t('Which browsers do you use?'), t('Name your first space'), t('When should Betterlink ask?'), t('Connect Betterlink to Windows')][step]}
          </h1>
          {#if step === 0}
            <p class="text-muted mt-2 mb-6">{t('Untick any you never use. Links go to your main browser unless a rule or you say otherwise.')}</p>
            {#if found === null}
              <p class="text-muted" role="status">{t('Looking for browsers…')}</p>
            {:else if found.length === 0}
              <p>{t('No browsers found. Skip the setup and add one by hand on the Browsers page.')}</p>
            {:else}
              <ul>
                {#each found as d (d.key)}
                  {const isPicked = $derived(picked.includes(d.key))}
                  {const isMain = $derived(main?.key === d.key)}
                  <li class="border-line hover:bg-hover -mx-3 flex h-12 items-center gap-3 border-b px-3">
                    <label class="flex h-full min-w-0 flex-1 items-center gap-3">
                      <input type="checkbox" class="accent-accent size-4" value={d.key} bind:group={picked} />
                      <ProgramIcon browser={d.browser} size={20} />
                      <span class={['truncate font-medium', !isPicked && 'text-muted']}>{nameOf(d)}</span>
                    </label>
                    {#if isPicked}
                      <label
                        class="has-focus-visible:outline-accent rounded px-2 py-1 text-xs font-semibold has-focus-visible:outline-2 {isMain
                          ? 'text-accent'
                          : 'text-muted hover:text-text'}"
                      >
                        <input
                          type="radio"
                          name="main-browser"
                          class="sr-only"
                          checked={isMain}
                          aria-label={t('{0} as main browser', nameOf(d))}
                          onchange={() => (favourite = d.key)}
                        />
                        {isMain ? t('Main browser') : t('Make main')}
                      </label>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          {:else if step === 1}
            <p class="text-muted mt-2 mb-6">{t('A space keeps its own browsers, rules and popup, for example for work. One is always on, and you can change all of this later.')}</p>
            <div class="grid gap-4" style:--accent={colorOf(home.color, store.draft.theme)} style:--accent-soft="color-mix(in srgb, var(--accent) 13%, transparent)">
              <label class="grid gap-1"><span class="font-medium">{t('Name')}</span>
                <span class="flex max-w-80 gap-2.5">
                  <span class="bg-accent-soft text-accent grid size-10 shrink-0 place-items-center rounded-lg"><SpaceIcon icon={home.icon} size={18} /></span>
                  <input class="field h-10 min-w-0 flex-1" maxlength={MAX_NAME} spellcheck="false" aria-invalid={spaceError !== ''} value={home.name} oninput={(e) => {
                    home = { ...home, name: e.currentTarget.value };
                    spaceError = '';
                  }} onkeydown={(e) => e.key === 'Enter' && finishSpaces()} />
                </span></label>
              {#if spaceError}<p class="text-danger text-xs" role="alert">{spaceError}</p>{/if}
              <SpaceLooks icon={home.icon} color={home.color} onchange={(looks) => (home = { ...home, ...looks })} />
            </div>
            <div role="group" aria-label={t('More spaces')} class="border-line mt-6 border-t pt-5">
              <p class="font-medium">{t('Do you want more than one?')}</p>
              <p class="text-muted mb-3 text-xs">{t('Each starts with the same browsers. There is room for {0}, which you can also add later.', MAX_SPACES)}</p>
              <div class="flex flex-wrap gap-1.5">
                {#each ready as space (space.name)}
                  {const isOn = $derived(wanted.includes(space.name))}
                  <Chip {isOn} onclick={() => (wanted = isOn ? wanted.filter((n) => n !== space.name) : [...wanted, space.name])}><SpaceIcon icon={space.icon} size={14} />{space.name}</Chip>
                {/each}
              </div>
            </div>
          {:else if step === 2}
            <p class="text-muted mt-2 mb-6">{t('A small popup at the cursor lets you pick a browser for one link.')}</p>
            <fieldset>
              <legend class="sr-only">{t('When to ask')}</legend>
              {#each [false, true] as always (always)}
                <label class="border-line hover:bg-hover -mx-3 flex items-start gap-3 border-b px-3 py-4">
                  <input
                    type="radio"
                    name="when-to-ask"
                    class="accent-accent mt-0.5 size-4"
                    checked={isAlwaysAsking === always}
                    onchange={() => (isAlwaysAsking = always)}
                  />
                  <span>
                    <span class="block font-medium">{always ? t('For every link') : t('Only while I hold {0}', modifier)}</span>
                    <span class="text-muted block text-xs">
                      {always
                        ? t('You choose each time you click.')
                        : t('A plain click goes straight to {0}.', main ? nameOf(main) : t('your main browser'))}
                    </span>
                  </span>
                </label>
              {/each}
            </fieldset>
            {#if !isAlwaysAsking}
              <div class="mt-5 flex items-center justify-between">
                <span class="font-medium">{t('Key to hold')}</span>
                <Segmented label={t('Key to hold')} value={modifier} options={MODIFIERS} onchange={(key) => (modifier = key)} />
              </div>
            {/if}
          {:else}
            <p class="text-muted mt-2 mb-6">{t('Windows only lets you make this choice yourself.')}</p>
            <div class="border-line flex min-h-16 items-center justify-between gap-6 border-b py-3">
              <div>
                <p class="font-medium">{t('Default browser')}</p>
                <p class="text-muted text-xs" role="status">
                  {isConnected
                    ? t('Done. Links from every program come here first.')
                    : t('In the window that opens, choose Betterlink for HTTP and HTTPS, then come back.')}
                </p>
              </div>
              {#if isConnected}
                <span class="text-accent grid"><Icon name="check" size={20} /></span>
              {:else}
                <button type="button" class="btn btn-primary" onclick={() => store.connect()}>{t('Open Windows Settings')}</button>
              {/if}
            </div>
            <div class="border-line flex min-h-16 items-center justify-between gap-6 border-b py-3">
              <div>
                <p class="font-medium">{t('Start with Windows')}</p>
                <p class="text-muted text-xs">{t('Keeps the popup ready. Links work either way.')}</p>
              </div>
              <Toggle
                checked={store.info?.autostart ?? false}
                label={t('Start with Windows')}
                onchange={(on) => store.setAutostart(on)}
              />
            </div>
            <div class="flex min-h-16 items-center justify-between gap-6 py-3">
              <div>
                <p class="font-medium">{t('Try it')}</p>
                <p class="text-muted text-xs">
                  {isAlwaysAsking ? t('Opens example.com. The popup asks where.') : t('Opens example.com. Hold {0} while you click to choose the browser.', modifier)}
                </p>
              </div>
              <button type="button" class="btn" onclick={() => store.attempt(api.tryLink)}>{t('Open a test link')}</button>
            </div>
          {/if}
        </section>
      {/key}
    </div>

    <footer class="border-line flex items-center gap-2 border-t px-14 py-4 max-[860px]:px-8">
      {#if step < 3}
        <button type="button" class="text-muted hover:text-text mr-auto rounded" onclick={() => store.finishSetup()}>{t('Skip setup')}</button>
      {:else}
        <p class="text-muted mr-auto text-xs">{t('Moving from another computer? Import your settings on the General page.')}</p>
      {/if}
      {#if step === 1 || step === 2}<button type="button" class="btn" onclick={() => go(step - 1)}>{t('Back')}</button>{/if}
      {#if step === 0}
        <button type="button" class="btn btn-primary" disabled={chosen.length === 0} onclick={() => go(1)}>{t('Continue')}</button>
      {:else if step === 1}
        <button type="button" class="btn btn-primary" onclick={finishSpaces}>{t('Continue')}</button>
      {:else if step === 2}
        <button type="button" class="btn btn-primary" disabled={isBusy} onclick={finishQuestions}>{t('Continue')}</button>
      {:else}
        <button type="button" class={['btn', isConnected && 'btn-primary']} onclick={() => store.finishSetup()}>
          {isConnected ? t('Finish') : t('Finish later')}
        </button>
      {/if}
    </footer>
  </div>
</div>

<style>
  .step {
    animation: arrive 220ms var(--ease);
  }
  @keyframes arrive {
    from {
      opacity: 0;
      transform: translateX(12px);
    }
  }
</style>
