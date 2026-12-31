import { api, toFailure } from './api';
import { needsSetup } from './setup';
import { activeSpace, type Own, picking, settingsIn, withOwn } from './spaces';
import type { AppState, Config, Page, Problem, Suggestion } from './types';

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

  #saved = $state.raw<Config | null>(null);
  #stamp = '';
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

  async load() {
    try {
      const info = await api.loadState();
      this.#accept(info.config, info.stamp);
      this.draft = info.config;
      if (!this.info && info.page) this.page = info.page;
      if (!this.info) this.isSettingUp = needsSetup(info) && !localStorage.getItem(SETUP_KEY);
      this.info = info;
      this.loadError = '';
      if (info.recovered) {
        this.notify(`Your settings file could not be read. It was kept as ${info.recovered}`, true);
      }
    } catch (e) {
      const { message } = toFailure(e);
      if (this.info) this.notify(message, true);
      else this.loadError = message;
    }
  }

  /** Pick up outside changes. Those to the config wait if the user is mid-edit. */
  async refresh() {
    if (this.isSaving || !this.info) return;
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

  /** Notice a switch by key or tray while this window is in front. */
  async poll() {
    if (this.isDirty || this.isSaving || !this.info) return;
    // Only a second look: what fails here also fails, and is reported, elsewhere.
    const stamp = await api.loadState().then((i) => i.stamp, () => this.#stamp);
    if (stamp !== this.#stamp) await this.refresh();
  }

  finishSetup() {
    localStorage.setItem(SETUP_KEY, '1');
    this.isSettingUp = false;
  }

  discard() {
    if (this.hasConflict) return this.load();
    if (this.#saved) this.draft = this.#saved;
  }

  async save(shouldOverwrite = false) {
    if (this.isSaving) return;
    this.isSaving = true;
    const sent = this.draft;
    try {
      const stamp = shouldOverwrite ? (await api.loadState()).stamp : this.#stamp;
      const result = await api.saveConfig(sent, stamp);
      this.#accept(result.config, result.stamp);
      // Keep what was typed while saving.
      if (this.draft === sent) this.draft = result.config;
    } catch (e) {
      const failure = toFailure(e);
      if (failure.kind === 'conflict') this.hasConflict = true;
      else this.notify(`Not saved: ${failure.message}`, true);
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
    // One that is not saved yet means nothing to the rest of Gatekeeper, so the two are saved together.
    const isIn = (config: Config | null) => config?.spaces.some((s) => s.id === id) ?? false;
    if (isIn(this.draft) && !isIn(this.#saved)) return this.patch(picking(this.draft, id, new Date()));
    return this.applyNow((config) => picking(config, id, new Date()));
  }

  /** Change settings of the space that is on, and of that one only. */
  setOwn(change: Partial<Own>) {
    this.draft = withOwn(this.draft, this.space.id, change);
  }

  /** A change that takes effect at once and leaves other unsaved edits alone. */
  async applyNow(change: (config: Config) => Partial<Config>) {
    await this.attempt(async () => {
      const current = await api.loadState();
      if (this.#wasDamaged(current)) return;
      const wasCurrent = current.stamp === this.#stamp;
      const result = await api.saveConfig({ ...current.config, ...change(current.config) }, current.stamp);
      if (wasCurrent || !this.isDirty) {
        const isDirty = this.isDirty;
        this.#accept(result.config, result.stamp);
        if (!isDirty) this.draft = result.config;
      }
      this.patch(change(this.draft));
    });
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
      if (!update.version) this.notify('You have the newest version');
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
        this.notify('The update is ready. Finish your changes, then choose Update now again.');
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
      `Your settings file was damaged and is kept as ${info.recovered}. Save to restore what you see here.`,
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
