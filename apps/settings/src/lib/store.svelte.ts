import { t } from './i18n';
import { api, toFailure } from './api';
import { needsSetup } from './setup';
import { activeSpace, HOME, needsUnsaved, type Own, picking, removeSpace, settingsIn, withOwn } from './spaces';
import type { AppState, Config, Page, Problem, Rule, Suggestion } from './types';

const TOAST_MS = 5000;
const SETUP_KEY = 'setup-finished';

/** What is known about a rule before its editor opens. */
export interface NewRule {
  match?: string;
  app?: string;
  ask?: boolean;
  block?: boolean;
}

interface Toast {
  text: string;
  isError: boolean;
}

/** What the window was asked to show was shown already. */
const isReloaded = (performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined)?.type === 'reload';

/**
 * `saved` is what is on disk, `draft` what the user is editing. Both are only
 * ever replaced, never changed in place.
 */
class Store {
  page = $state<Page>('general');
  info = $state.raw<AppState | null>(null);
  loadError = $state('');
  isSettingUp = $state(false);
  draft = $state.raw<Config>(undefined as unknown as Config);
  hasConflict = $state(false);
  isSaving = $state(false);
  updating = $state<'' | 'checking' | 'downloading'>('');
  toast = $state.raw<Toast | null>(null);
  /** The dialog for a new space is open. */
  isAddingSpace = $state(false);
  now = $state.raw(new Date());
  /** The space that is on, and what applies in it. */
  space = $derived(activeSpace(this.draft, this.now));
  own = $derived(settingsIn(this.draft, this.space));
  problems = $state.raw<Problem[]>([]);
  suggestions = $state.raw<Suggestion[]>([]);
  /** Browsers that can open private windows, or null while that is not known. */
  privateBrowsers = $state.raw<string[] | null>(null);
  /** Rule to open in the editor when the Rules page shows. */
  newRule = $state.raw<NewRule | null>(null);
  /** Likewise, but one that exists, by its id. */
  shownRule = $state<string | null>(null);
  /** One to point out in the list there. */
  foundRule = $state<string | null>(null);

  #saved = $state.raw<Config | null>(null);
  #stamp = '';
  /** The last of the changes that are written one after the other, and how many are left. */
  #last: Promise<unknown> = Promise.resolve();
  #waiting = 0;
  /** Spaces that took the place of the first one, which the history learns after saving. */
  #heirs: readonly string[] = [];
  #toastTimer: ReturnType<typeof setTimeout> | undefined;
  isDirty = $derived(
    this.#saved !== null && JSON.stringify(this.draft) !== JSON.stringify(this.#saved),
  );

  patch(change: Partial<Config>) {
    this.draft = { ...this.draft, ...change };
  }

  notify(text: string, isError = false) {
    clearTimeout(this.#toastTimer);
    this.toast = { text, isError };
    this.#toastTimer = setTimeout(() => (this.toast = null), TOAST_MS);
  }

  /** Run a backend call and report a failure. Returns whether it succeeded. */
  async attempt(action: () => Promise<unknown>): Promise<boolean> {
    try {
      await action();
      return true;
    } catch (e) {
      this.notify(toFailure(e).message, true);
      return false;
    }
  }

  /** Opens the rule in its editor. */
  editRule(id: string) {
    this.page = 'rules';
    this.shownRule = id;
  }

  async load() {
    try {
      const info = await api.loadState();
      this.#accept(info.config, info.stamp);
      this.draft = info.config;
      this.#heirs = [];
      if (!this.info && info.page) this.page = info.page;
      if (!this.info && !isReloaded && info.rule) this.editRule(info.rule);
      if (!this.info) this.isSettingUp = needsSetup(info) && !localStorage.getItem(SETUP_KEY);
      this.info = info;
      this.loadError = '';
      if (info.recovered) {
        this.notify(t('Your settings file could not be read. It was kept as {0}', info.recovered), true);
      }
    } catch (e) {
      const { message } = toFailure(e);
      if (this.info) this.notify(message, true);
      else this.loadError = message;
    }
  }

  /** Pick up outside changes. Those to the config wait if the user is mid-edit. */
  async refresh() {
    if (this.isSaving || this.#waiting || !this.info) return;
    const before = this.draft;
    try {
      const info = await api.loadState();
      this.info = info;
      if (this.#wasDamaged(info)) return;
      if (this.isDirty || this.isSaving || this.draft !== before) return;
      if (info.stamp !== this.#stamp) {
        this.#accept(info.config, info.stamp);
        this.draft = info.config;
      }
    } catch (e) {
      this.notify(toFailure(e).message, true);
    }
  }

  /** Notice a switch by key or tray while this window is open. */
  async poll() {
    if (this.isSaving || this.#waiting || !this.info) return;
    // Only a second look: what fails here also fails, and is reported, elsewhere.
    const info = await api.loadState().catch(() => null);
    if (!info || this.isSaving || this.#waiting || this.#wasDamaged(info) || info.stamp === this.#stamp) return;
    if (!this.isDirty) return this.refresh();
    // What is on right now does not wait for the edits to be saved.
    const { paused, space, picked_at } = info.config;
    const isNew = paused !== this.#saved?.paused || space !== this.#saved.space || picked_at !== this.#saved.picked_at;
    if (!isNew || !this.#saved) return;
    this.#saved = { ...this.#saved, paused, space, picked_at };
    this.patch({ paused, space, picked_at });
  }

  finishSetup() {
    localStorage.setItem(SETUP_KEY, '1');
    this.isSettingUp = false;
  }

  discard() {
    if (this.hasConflict) return this.load();
    if (this.#saved) this.draft = this.#saved;
    this.#heirs = [];
  }

  async save(shouldOverwrite = false) {
    if (this.isSaving) return;
    this.isSaving = true;
    await this.#last;
    const [sent, heirs] = [this.draft, this.#heirs];
    try {
      const stamp = shouldOverwrite ? (await api.loadState()).stamp : this.#stamp;
      const result = await api.saveConfig(sent, stamp);
      this.#accept(result.config, result.stamp);
      // Keep what was typed while saving.
      if (this.draft === sent) this.draft = result.config;
      this.#heirs = this.#heirs.slice(heirs.length);
      await this.attempt(async () => {
        for (const id of heirs) await api.historyReplaceHome(id);
      });
    } catch (e) {
      const failure = toFailure(e);
      if (failure.kind === 'conflict') this.hasConflict = true;
      else this.notify(t('Not saved: {0}', failure.message), true);
    } finally {
      this.isSaving = false;
    }
  }

  togglePause() {
    const paused = !this.draft.paused;
    return this.applyNow(() => ({ paused }));
  }

  /** Turn on a space, until one is next scheduled to begin or end. */
  setSpace(id: string) {
    // One that is not saved yet means nothing to the rest of Betterlink, so the two are saved together.
    const isIn = (config: Config | null) => config?.spaces.some((s) => s.id === id) ?? false;
    const now = new Date();
    if (isIn(this.draft) && !isIn(this.#saved)) return this.patch(picking(this.draft, id, now));
    return this.applyNow((config) => picking(config, id, now));
  }

  /** Change settings of the space that is on, and of that one only. */
  setOwn(change: Partial<Own>) {
    this.draft = withOwn(this.draft, this.space.id, change);
  }

  /** Like other edits, this waits until it is saved. */
  deleteSpace(id: string) {
    const [heir] = this.draft.spaces;
    if (id === HOME && heir) this.#heirs = [...this.#heirs, heir.id];
    this.draft = removeSpace(this.draft, id, new Date());
  }

  /** Add a rule at once, unless it needs something that is not saved yet. */
  async addRule(rule: Rule, isLast = false) {
    const change = ({ rules }: Config) => ({ rules: isLast ? [...rules, rule] : [rule, ...rules] });
    // In the file the first space is still the one that is being deleted.
    const isWaiting = this.#heirs.length > 0 || (this.#saved !== null && needsUnsaved(rule, this.draft, this.#saved));
    if (isWaiting) {
      this.patch(change(this.draft));
      this.notify(t('This rule needs your other changes. Save to turn it on.'));
    } else if (await this.applyNow(change)) this.notify(t('Rule added'));
  }

  /**
   * A change that takes effect at once and leaves other unsaved edits alone. It is
   * made to what is on screen and to what is in the file, so it has to fit both.
   */
  applyNow(change: (config: Config) => Partial<Config>): Promise<boolean> {
    const before = this.#saved;
    // Shown before it is written. If that fails, it is left as an unsaved edit.
    this.patch(change(this.draft));
    if (before) this.#saved = { ...before, ...change(before) };
    this.#waiting += 1;
    const turn = this.#last.then(async () => {
      let isWritten = false;
      const isOk = await this.attempt(async () => (isWritten = await this.#write(change)));
      this.#waiting -= 1;
      if (!isOk) this.#saved = before;
      return isWritten;
    });
    this.#last = turn;
    return turn;
  }

  /** Returns whether the change is in the file. */
  async #write(change: (config: Config) => Partial<Config>): Promise<boolean> {
    const current = await api.loadState();
    if (this.#wasDamaged(current)) return false;
    const wasCurrent = current.stamp === this.#stamp;
    const result = await api.saveConfig({ ...current.config, ...change(current.config) }, current.stamp);
    if (this.#waiting > 1) {
      // The file lacks the changes after this one, which are on screen already.
      if (wasCurrent) this.#stamp = result.stamp;
      return true;
    }
    const isDirty = this.isDirty;
    if (isDirty && !wasCurrent) return true;
    this.#accept(result.config, result.stamp);
    if (!isDirty) this.draft = result.config;
    return true;
  }

  /** Every text changes, so the window starts afresh. */
  async setLanguage(language: string) {
    if (this.isDirty) return this.notify(t('Save or cancel your changes first.'), true);
    if (await this.applyNow(() => ({ language }))) location.reload();
  }

  /** Unlike the other settings, this one is not in the file and applies at once. */
  async setAutostart(enabled: boolean) {
    if ((await this.attempt(() => api.setAutostart(enabled))) && this.info) {
      this.info = { ...this.info, autostart: enabled };
    }
  }

  async checkUpdate() {
    if (this.updating) return;
    this.updating = 'checking';
    this.toast = null;
    await this.attempt(async () => {
      const update = await api.checkUpdate();
      if (this.info) this.info = { ...this.info, update };
      if (!update.version) this.notify(t('You have the newest version'));
    });
    this.updating = '';
  }

  /** The window closes when this succeeds. */
  async installUpdate() {
    if (this.updating) return;
    this.updating = 'downloading';
    this.toast = null;
    await this.attempt(async () => {
      await api.downloadUpdate();
      // Something may have been edited meanwhile. Closing would lose it.
      if (this.isDirty || this.isSaving || document.querySelector('dialog[open]')) {
        this.notify(t('The update is ready. Finish your changes, then choose Update now again.'));
      } else await api.installUpdate();
    });
    this.updating = '';
  }

  /** Register if needed and open the page where the user picks the default. */
  async connect() {
    if (!this.info?.registered && !(await this.attempt(api.register))) return;
    await this.attempt(api.openDefaultApps);
    await this.refresh();
  }

  /**
   * If the file broke while the window was open, what is on screen is the only
   * good copy. Keep it as an unsaved edit instead of taking over the defaults.
   */
  #wasDamaged(info: AppState): boolean {
    if (!info.recovered) return false;
    this.#accept(info.config, info.stamp);
    this.notify(
      t('Your settings file was damaged and is kept as {0}. Save to restore what you see here.', info.recovered),
      true,
    );
    return true;
  }

  #accept(config: Config, stamp: string) {
    this.#saved = config;
    this.#stamp = stamp;
    this.hasConflict = false;
  }
}

export const store = new Store();
