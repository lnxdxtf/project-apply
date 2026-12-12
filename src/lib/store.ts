import { reactive } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getVersion } from '@tauri-apps/api/app';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';

import { api, IS_TAURI } from './api';
import { BOARD_PRESETS, BOARD_SOURCES } from './boardPresets';
import {
  createDemo,
  demoListJobs,
  demoNewSince,
  demoParseProfile,
  demoRunCycle,
  demoStats,
  demoWorkerStatus,
  persistDemo,
  pushDemoLog,
  restoreDemo,
} from './demo';
import type {
  Job,
  JobsQuery,
  LogEntry,
  Profile,
  RunSummary,
  Settings,
  SourceLogEntry,
  SourceTermsPreview,
  Stats,
  WorkerStatus,
} from './types';

export type ViewKey = 'jobs' | 'profile' | 'logs' | 'settings';

interface Toast {
  kind: 'info' | 'success' | 'error';
  text: string;
}

export const state = reactive({
  view: 'jobs' as ViewKey,
  ready: false,
  busy: false,
  jobs: [] as Job[],
  logs: [] as LogEntry[],
  settings: null as Settings | null,
  profile: null as Profile | null,
  stats: null as Stats | null,
  status: null as WorkerStatus | null,
  query: {
    status: 'new',
    min_score: 0,
    search: '',
    sort: 'score_desc',
    limit: 50,
    sources: [],
    days: null,
    remote_only: false,
    offset: 0,
  } as JobsQuery,
  viewCount: 0,
  newSinceAt: null as string | null,
  newSinceCount: 0,
  sourceLog: [] as SourceLogEntry[],
  liveDirty: false,
  appVersion: '0.1.0',
  update: null as { version: string; currentVersion: string; body: string | null } | null,
  updating: false,
  openJobId: null as string | null,
  loadingMore: false,
  loadedAll: false,
  logLevel: 'all',
  logAutoscroll: true,
  toast: null as Toast | null,
});

const demo = reactive(createDemo());
const demoRestored = !IS_TAURI ? restoreDemo(demo) : false;
let toastTimer: ReturnType<typeof setTimeout> | null = null;
const unlisteners: UnlistenFn[] = [];
let initialized = false;

export function notify(kind: Toast['kind'], text: string) {
  state.toast = { kind, text };
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(
    () => {
      state.toast = null;
    },
    kind === 'error' ? 6000 : 3500
  );
}

export function setView(view: ViewKey) {
  state.view = view;
  if (view === 'jobs' && state.liveDirty) {
    state.liveDirty = false;
    void refreshJobs();
  }
}

export function setOpenJob(id: string | null) {
  state.openJobId = id;
}

// ------------------------------------------------------------------ refresh

const PAGE_SIZE = 50;
let jobsVersion = 0;

function keepOpenJob(jobs: Job[]) {
  if (state.openJobId && !jobs.some((job) => job.id === state.openJobId)) {
    state.openJobId = null;
  }
}

export async function refreshJobs() {
  const version = ++jobsVersion;
  state.query.offset = 0;
  state.loadingMore = false;
  state.loadedAll = false;
  state.liveDirty = false;

  if (!IS_TAURI) {
    const all = demoListJobs(demo, { ...state.query, limit: 100_000, offset: 0 });
    const page = demoListJobs(demo, { ...state.query, limit: PAGE_SIZE, offset: 0 });
    state.viewCount = all.length;
    state.jobs = page;
    keepOpenJob(page);
    state.loadedAll = page.length >= state.viewCount;
    return;
  }

  const query = { ...state.query, limit: PAGE_SIZE, offset: 0 };
  const [jobs, count] = await Promise.all([api.getJobs(query), api.countJobs(query)]);
  if (version !== jobsVersion) return;
  state.jobs = jobs;
  keepOpenJob(jobs);
  state.viewCount = count;
  state.loadedAll = jobs.length >= count;
}

/** Appends the next page; the IntersectionObserver in JobsView drives it. */
export async function loadMoreJobs() {
  if (state.loadingMore || state.loadedAll) return;
  const version = jobsVersion;
  state.loadingMore = true;
  try {
    const offset = state.jobs.length;
    const query = { ...state.query, limit: PAGE_SIZE, offset };
    const jobs = IS_TAURI
      ? await api.getJobs(query)
      : demoListJobs(demo, { ...query, limit: PAGE_SIZE, offset });
    if (version !== jobsVersion) return;
    if (jobs.length) state.jobs.push(...jobs);
    state.loadedAll = jobs.length < PAGE_SIZE || state.jobs.length >= state.viewCount;
  } catch (err) {
    if (version === jobsVersion) notify('error', String(err));
  } finally {
    if (version === jobsVersion) state.loadingMore = false;
  }
}

export async function refreshStats() {
  state.stats = IS_TAURI ? await api.getStats() : demoStats(demo);
}

/** Jobs first seen after the previous visit (global, ignores view filters). */
export async function refreshNewSince() {
  if (!state.newSinceAt) {
    state.newSinceCount = 0;
    return;
  }
  try {
    state.newSinceCount = IS_TAURI
      ? await api.countJobs({ new_since: state.newSinceAt })
      : demoNewSince(demo, state.newSinceAt);
  } catch {
    state.newSinceCount = 0;
  }
}

export async function markNewSinceSeen() {
  const now = new Date().toISOString();
  const wasFiltered = Boolean(state.query.new_since);
  if (wasFiltered) {
    restoreQuery(queryBeforeNewSince);
    queryBeforeNewSince = null;
  }
  state.newSinceAt = now;
  state.newSinceCount = 0;
  if (!IS_TAURI) {
    demo.lastVisitAt = now;
    persistDemo(demo);
    if (wasFiltered) await refreshJobs();
    return;
  }
  try {
    await api.markVisitSeen();
  } catch (err) {
    notify('error', String(err));
  }
  if (wasFiltered) await refreshJobs();
}

let queryBeforeNewSince: JobsQuery | null = null;

/** Back to the view that was active before the "discovered" filter. */
function restoreQuery(snapshot: JobsQuery | null) {
  delete state.query.new_since;
  if (!snapshot) return;
  Object.assign(state.query, snapshot);
  delete state.query.new_since;
}

export async function toggleNewSince() {
  if (state.query.new_since) {
    restoreQuery(queryBeforeNewSince);
    queryBeforeNewSince = null;
  } else if (state.newSinceAt) {
    // Isolated view: only the discovered batch, ignoring every other filter.
    queryBeforeNewSince = { ...state.query };
    Object.assign(state.query, {
      status: 'all',
      min_score: 0,
      search: '',
      sort: 'newest',
      sources: [],
      days: null,
      remote_only: false,
      min_coverage: undefined,
      max_gaps: undefined,
      offset: 0,
      new_since: state.newSinceAt,
    });
  }
  await refreshJobs();
}

export async function refreshStatus() {
  state.status = IS_TAURI ? await api.getStatus() : demoWorkerStatus(demo);
}

export async function refreshLogs() {
  state.logs = IS_TAURI ? await api.getLogs(600) : [...demo.logs];
}

export async function refreshSettings() {
  state.settings = IS_TAURI ? await api.getSettings() : demo.settings;
}

/** Green above 7, blue from 5 to 7, red below 5. */
export function scoreTone(score: number) {
  if (score > 7) return 'text-lime';
  if (score >= 5) return 'text-blue';
  return 'text-err';
}

/**
 * Seed the JOBS view gates from the saved FILTER RULES. The bar stays
 * view-only; it is re-seeded on boot and after saving Settings.
 */
export function applySettingsDefaults(settings: Settings | null = state.settings) {
  if (!settings) return;
  state.query.min_score = settings.filters.min_score ?? 0;
  state.query.remote_only = Boolean(settings.filters.remote_only);
}

export async function refreshProfile() {
  state.profile = IS_TAURI ? await api.getProfile() : demo.profile;
}

export async function refreshAll() {
  await Promise.all([
    refreshJobs(),
    refreshStats(),
    refreshStatus(),
    refreshSettings(),
    refreshProfile(),
    refreshNewSince(),
  ]);
}

// ------------------------------------------------------------------ actions

export async function runCycleNow() {
  try {
    if (!IS_TAURI) {
      state.status = { ...demoWorkerStatus(demo), running: true };
      const runId = (demo.status.last_summary?.run_id ?? 0) + 1;
      pushDemoLog(demo, 'running', 'worker', `run #${runId} started · trigger manual`, runId);
      pushDemoLog(demo, 'running', 'gupy:desenvolvedor', 'fetching…', runId);
      pushDemoLog(demo, 'running', 'ashby:linear', 'fetching…', runId);
      setTimeout(() => {
        const summary = demoRunCycle(demo);
        pushDemoLog(demo, 'ok', 'gupy:desenvolvedor', '16 job(s) read · 1 new · 4 filtered', runId);
        pushDemoLog(demo, 'ok', 'ashby:linear', '22 job(s) read · 0 new · 2 filtered', runId);
        pushDemoLog(
          demo,
          'ok',
          'worker',
          `run #${runId} finished · ${summary.fetched} fetched · ${summary.inserted} new · ${summary.filtered_out} filtered · 0 error(s)`,
          runId,
        );
        demo.status = { ...demo.status, running: false, last_run_at: summary.finished_at, last_summary: summary };
        state.status = demoWorkerStatus(demo);
        state.logs = [...demo.logs];
        const now = Date.now();
        state.sourceLog = [
          {
            source: 'gupy:desenvolvedor',
            fetched: 16,
            inserted: 1,
            updated: 0,
            filtered: 4,
            ok: true,
            error: null,
            at: new Date(now).toISOString(),
          },
          {
            source: 'ashby:linear',
            fetched: 22,
            inserted: 0,
            updated: 0,
            filtered: 2,
            ok: true,
            error: null,
            at: new Date(now - 4_000).toISOString(),
          },
          ...state.sourceLog,
        ].slice(0, 3);
        void refreshStats();
        notify('success', 'Demo cycle finished.');
      }, 900);
      return;
    }
    await api.runCycleNow();
    notify('info', 'Cycle started. Check the logs.');
    await refreshStatus();
  } catch (err) {
    notify('error', String(err));
  }
}

export async function updateJobStatus(job: Job, status: string) {
  try {
    if (!IS_TAURI) {
      job.status = status as Job['status'];
      job.applied_at = status === 'applied' ? new Date().toISOString() : job.applied_at;
      persistDemo(demo);
      await Promise.all([refreshStats(), refreshJobs()]);
      return;
    }
    await api.setJobStatus(job.id, status);
    job.status = status as Job['status'];
    await Promise.all([refreshStats(), refreshJobs()]);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function openJob(job: Job) {
  try {
    if (!IS_TAURI) {
      const url = new URL(job.url);
      if (url.protocol !== 'http:' && url.protocol !== 'https:') {
        throw new Error('Only http(s) job links can be opened.');
      }
      window.open(url.toString(), '_blank', 'noopener,noreferrer');
      return;
    }
    await api.openJobUrl(job.url);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function importCvFromDialog() {
  if (!IS_TAURI) {
    notify('info', 'Web mode uses pasted text - PDF import needs the desktop app.');
    return;
  }
  try {
    state.busy = true;
    const profile = await api.pickAndImportCv();
    if (!profile) return;
    state.profile = profile;
    notify('success', `Resume imported: ${profile.skills.length} skills detected.`);
    await Promise.all([refreshStats(), refreshJobs(), refreshLogs()]);
  } catch (err) {
    notify('error', String(err));
  } finally {
    state.busy = false;
  }
}

export async function importCvFromText(text: string, filename?: string) {
  try {
    state.busy = true;
    if (!IS_TAURI) {
      const profile = demoParseProfile(text, filename);
      demo.profile = profile;
      state.profile = profile;
      persistDemo(demo);
      pushDemoLog(
        demo,
        'ok',
        'profile',
        `resume imported (demo): ${profile.skills.length} skills detected`
      );
      state.logs = [...demo.logs];
      notify('success', 'Demo profile created.');
      await Promise.all([refreshStats(), refreshJobs()]);
      return;
    }
    state.profile = await api.setCvText(text, filename);
    notify('success', 'Resume text saved.');
    await Promise.all([refreshStats(), refreshJobs(), refreshLogs()]);
  } catch (err) {
    notify('error', String(err));
  } finally {
    state.busy = false;
  }
}

export async function saveSettings(
  settings: Settings,
  options: { silent?: boolean } = {}
) {
  try {
    if (!IS_TAURI) {
      demo.settings = settings;
      state.settings = settings;
      applyDemoFilters();
      applySettingsDefaults(settings);
      persistDemo(demo);
      if (!options.silent) notify('success', 'Settings saved.');
      await Promise.all([refreshJobs(), refreshStats()]);
      return;
    }
    state.settings = await api.updateSettings(settings);
    applySettingsDefaults(state.settings);
    if (!options.silent) notify('success', 'Settings saved.');
    await Promise.all([refreshJobs(), refreshStats(), refreshStatus()]);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function clearProfile() {
  try {
    if (!IS_TAURI) {
      demo.profile = null;
      state.profile = null;
      for (const job of demo.jobs) {
        job.score = 5;
        job.match_data = null;
      }
      applyDemoFilters();
      persistDemo(demo);
      notify('success', 'Resume cleared.');
      await Promise.all([refreshJobs(), refreshStats()]);
      return;
    }
    await api.clearProfile();
    state.profile = null;
    notify('success', 'Resume cleared.');
    await Promise.all([refreshJobs(), refreshStats(), refreshStatus()]);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function saveProfile(
  profile: Profile,
  options: { silent?: boolean } = {}
) {
  try {
    if (!IS_TAURI) {
      demo.profile = profile;
      state.profile = profile;
      persistDemo(demo);
      if (!options.silent) notify('success', 'Profile updated.');
      await Promise.all([refreshStats(), refreshJobs()]);
      return;
    }
    state.profile = await api.updateProfile(profile);
    if (!options.silent) notify('success', 'Profile updated.');
    await Promise.all([refreshStats(), refreshJobs()]);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function rescoreAll() {
  try {
    state.busy = true;
    if (!IS_TAURI) {
      applyDemoFilters();
      persistDemo(demo);
      notify('success', `${demo.jobs.length} job(s) re-filtered (demo).`);
      await Promise.all([refreshJobs(), refreshStats()]);
      return;
    }
    if (state.status?.running) {
      await api.rescoreAll();
      notify('info', 'Rescore queued until the current cycle finishes.');
      return;
    }
    const changed = await api.rescoreAll();
    notify('success', `${changed} job(s) rescored.`);
    await Promise.all([refreshJobs(), refreshStats()]);
  } catch (err) {
    notify('error', String(err));
  } finally {
    state.busy = false;
  }
}

export async function clearLogs() {
  try {
    if (!IS_TAURI) {
      demo.logs = [];
      state.logs = [];
      state.sourceLog = [];
      await refreshStatus();
      notify('success', 'Logs cleared.');
      return;
    }
    await api.clearLogs();
    state.logs = [];
    state.sourceLog = [];
    notify('success', 'Logs cleared.');
    await refreshStatus();
  } catch (err) {
    notify('error', String(err));
  }
}

export async function purgeOutsideTerms() {
  if (!IS_TAURI) {
    notify('info', 'Purge needs the desktop app.');
    return;
  }
  try {
    const removed = await api.purgeOutsideTerms();
    notify('success', `${removed} outside-term job(s) purged.`);
    await Promise.all([refreshJobs(), refreshStats(), refreshStatus()]);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function clearJobs() {
  try {
    if (!IS_TAURI) {
      demo.jobs = [];
      state.sourceLog = [];
      persistDemo(demo);
      await Promise.all([
        refreshJobs(),
        refreshStats(),
        refreshNewSince(),
        refreshStatus(),
      ]);
      notify('success', 'All demo jobs deleted.');
      return;
    }
    const removed = await api.clearJobs();
    state.sourceLog = [];
    notify('success', `${removed} job(s) deleted.`);
    await Promise.all([
      refreshJobs(),
      refreshStats(),
      refreshLogs(),
      refreshNewSince(),
      refreshStatus(),
    ]);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function runDiscovery() {
  try {
    if (!IS_TAURI) {
      notify('info', 'Discovery needs the desktop app and a reachable search provider.');
      return;
    }
    await api.runDiscoveryNow();
    notify('info', 'Discovery started. Watch the logs.');
    await refreshStatus();
  } catch (err) {
    notify('error', String(err));
  }
}

export async function testNotification() {
  if (!IS_TAURI) {
    notify('info', 'The test notification needs the desktop app.');
    return;
  }
  try {
    await api.testNotification();
    notify('info', 'Test notification sent.');
  } catch (err) {
    notify('error', String(err));
  }
}

export async function detectCompany(name: string) {
  if (!IS_TAURI) {
    notify('info', 'Board detection needs the desktop app.');
    return null;
  }
  try {
    const board = await api.detectCompany(name);
    if (!board) {
      notify('error', `No board found for "${name}".`);
      return null;
    }
    notify('success', `Found ${board.source} board: ${board.slug}`);
    return board;
  } catch (err) {
    notify('error', String(err));
    return null;
  }
}

export async function serpapiKeyStatus() {
  if (!IS_TAURI) return false;
  try {
    return await api.serpapiKeyStatus();
  } catch {
    return false;
  }
}

/** Web/demo mode has no Rust dictionary; the Settings preview says so. */
export async function previewSourceTerms(
  terms: string[]
): Promise<SourceTermsPreview | null> {
  if (!IS_TAURI) return null;
  try {
    return await api.previewSourceTerms(terms);
  } catch {
    return null;
  }
}

export async function saveSerpapiKey(key: string) {
  if (!IS_TAURI) {
    notify('info', 'SerpAPI key storage needs the desktop app.');
    return false;
  }
  try {
    await api.setSerpapiKey(key);
    notify('success', 'SerpAPI key saved in the Windows keychain.');
    return true;
  } catch (err) {
    notify('error', String(err));
    return false;
  }
}

export async function clearSerpapiKey() {
  if (!IS_TAURI) return false;
  try {
    await api.clearSerpapiKey();
    notify('success', 'SerpAPI key removed.');
    return true;
  } catch (err) {
    notify('error', String(err));
    return false;
  }
}

export async function testSerpapiKey() {
  if (!IS_TAURI) {
    notify('info', 'SerpAPI test needs the desktop app.');
    return null;
  }
  try {
    return await api.testSerpapiKey();
  } catch (err) {
    notify('error', String(err));
    return null;
  }
}

/** Applies the configured minimum score / remote gate to the demo jobs. */
function applyDemoFilters() {
  const min = demo.settings.filters.min_score;
  const remoteOnly = demo.settings.filters.remote_only;
  const terms = demo.settings.search.terms
    .map((term) => term.trim().toLowerCase())
    .filter(Boolean);
  for (const job of demo.jobs) {
    if (job.status === 'applied' || job.status === 'dismissed' || job.status === 'shortlisted') continue;
    const reasons: string[] = [];
    if (remoteOnly && job.remote !== true) {
      reasons.push('remote only (on-site or hybrid role)');
    }
    if (terms.length) {
      const haystack = `${job.title} ${job.description ?? ''}`.toLowerCase();
      if (!terms.some((term) => haystack.includes(term))) {
        reasons.push('outside search terms');
      }
    }
    if (job.score < min) {
      reasons.push(`score ${job.score.toFixed(1)} below minimum (${min.toFixed(1)})`);
    }
    job.status = reasons.length ? 'filtered_out' : 'new';
    job.filter_reason = reasons[0] ?? null;
    job.filter_reasons = reasons;
  }
}

// ------------------------------------------------------------------- events

function pushLog(entry: LogEntry) {
  const index = state.logs.findIndex((log) => log.id !== 0 && log.id === entry.id);
  if (index >= 0) {
    // Same row updated in place (run grouping): replace instead of appending.
    state.logs[index] = entry;
    return;
  }
  state.logs.push(entry);
  if (state.logs.length > 900) {
    state.logs.splice(0, state.logs.length - 900);
  }
}

function presetCatalog() {
  return BOARD_SOURCES.flatMap((source) =>
    BOARD_PRESETS[source].map((slug) => ({ source, slug }))
  );
}

async function activateBoardPresets() {
  const presets = presetCatalog();
  try {
    const updated = await api.activateBoardPresets(presets);
    if (updated) state.settings = updated;
  } catch (err) {
    notify('error', `Could not activate preset boards: ${String(err)}`);
  }
}

/** Reset settings to the dev-fullstack default, keep jobs, rescore. */
export async function resetSettings() {
  if (!IS_TAURI) {
    notify('info', 'Reset needs the desktop app.');
    return;
  }
  state.busy = true;
  try {
    const result = await api.resetSettings(presetCatalog());
    state.settings = result.settings;
    state.sourceLog = [];
    applySettingsDefaults(result.settings);
    notify('success', `Settings reset — ${result.rescored} job(s) rescored.`);
    await Promise.all([refreshAll(), refreshLogs()]);
  } catch (err) {
    notify('error', String(err));
  } finally {
    state.busy = false;
  }
}

let liveRefreshTimer: ReturnType<typeof setTimeout> | null = null;
let liveRefreshRunning = false;
let liveRefreshQueued = false;
let pendingUpdate: Update | null = null;

export async function refreshAppVersion() {
  if (!IS_TAURI) return;
  try {
    state.appVersion = await getVersion();
  } catch {
    // keep the fallback version
  }
}

export async function checkForUpdates(silent = false) {
  if (!IS_TAURI) {
    if (!silent) notify('info', 'Updates need the desktop app.');
    return;
  }
  try {
    const update = await check();
    pendingUpdate = update;
    if (!update) {
      state.update = null;
      if (!silent) notify('success', 'You are on the latest version.');
      return;
    }
    state.update = {
      version: update.version,
      currentVersion: update.currentVersion,
      body: update.body ?? null,
    };
    notify('info', `Update ${update.version} is available.`);
  } catch (err) {
    if (!silent) {
      const message = String(err);
      if (/valid release JSON|404|not found/i.test(message)) {
        notify('info', 'No published release yet.');
      } else {
        notify('error', `Update check failed: ${message}`);
      }
    }
  }
}

export async function installUpdate() {
  if (!IS_TAURI) return;
  try {
    state.updating = true;
    const update = pendingUpdate ?? (await check());
    if (!update) {
      notify('info', 'No update available.');
      return;
    }
    pendingUpdate = update;
    await update.downloadAndInstall();
    notify('success', 'Update installed. Restart to apply.');
  } catch (err) {
    notify('error', `Update failed: ${String(err)}`);
  } finally {
    state.updating = false;
  }
}

export async function restartApp() {
  if (IS_TAURI) await relaunch();
}

/** Coalesce the per-source worker events into at most one live refresh. */
function scheduleLiveRefresh() {
  if (liveRefreshRunning) {
    liveRefreshQueued = true;
    return;
  }
  if (liveRefreshTimer) return;
  liveRefreshTimer = setTimeout(runLiveRefresh, 700);
}

async function runLiveRefresh() {
  liveRefreshTimer = null;
  liveRefreshRunning = true;
  try {
    if (state.query.offset === 0) {
      await refreshJobs();
    } else {
      state.liveDirty = true;
    }
    await Promise.all([refreshStats(), refreshNewSince()]);
    if (state.status && state.stats) {
      state.status.total_jobs = state.stats.total;
    }
  } finally {
    liveRefreshRunning = false;
    if (liveRefreshQueued) {
      liveRefreshQueued = false;
      scheduleLiveRefresh();
    }
  }
}

export async function init() {
  if (initialized) return;
  initialized = true;
  if (!IS_TAURI) {
    state.newSinceAt = demo.lastVisitAt;
    // Keep demo statuses consistent with the restored settings (e.g. remote-only default).
    applyDemoFilters();
    // First run keeps the demo view at zero so the sample set shows both states;
    // after a save/reload the saved rules become the view defaults.
    if (demoRestored) applySettingsDefaults(demo.settings);
    await refreshAll();
    await refreshLogs();
    state.ready = true;
    notify('info', 'Web mode: demo data. Run "bun run app:dev" for the desktop app.');
    return;
  }

  try {
    state.newSinceAt = await api.takeLastVisit();
    await refreshSettings();
    await activateBoardPresets();
    applySettingsDefaults();
    await Promise.all([refreshAll(), refreshLogs()]);
  } catch (err) {
    notify('error', String(err));
  } finally {
    state.ready = true;
    void refreshAppVersion();
    setTimeout(() => {
      void checkForUpdates(true);
    }, 10_000);
  }

  unlisteners.push(
    await listen<LogEntry>('worker-log', (event) => pushLog(event.payload)),
    await listen<RunSummary>('worker-progress', (event) => {
      if (state.status) {
        state.status.last_summary = event.payload;
        state.status.running = true;
      } else {
        void refreshStatus();
      }
    }),
    await listen<SourceLogEntry>('worker-source', (event) => {
      state.sourceLog = [event.payload, ...state.sourceLog].slice(0, 3);
    }),
    await listen('jobs-updated', () => {
      scheduleLiveRefresh();
    }),
    await listen('worker-run', async () => {
      if (state.query.offset === 0) {
        await refreshJobs();
      } else {
        state.liveDirty = true;
      }
      await Promise.all([refreshStatus(), refreshStats(), refreshNewSince()]);
    }),
    await listen('worker-status', async () => {
      await refreshStatus();
    }),
    await listen('app-shown', async () => {
      await Promise.all([refreshAll(), refreshLogs()]);
    }),
    await listen<Profile>('profile-updated', (event) => {
      state.profile = event.payload;
    })
  );
}

export async function dispose() {
  while (unlisteners.length) {
    const off = unlisteners.pop();
    if (off) await off();
  }
}

// ------------------------------------------------------------------- helpers

export function timeAgo(iso: string | null | undefined): string {
  if (!iso) return '—';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  const diff = Date.now() - date.getTime();
  const minutes = Math.round(diff / 60000);
  if (minutes < 1) return 'NOW';
  if (minutes < 60) return `${minutes}M`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours}H`;
  const days = Math.round(hours / 24);
  if (days < 30) return `${days}D`;
  const months = Math.round(days / 30);
  return `${months}MO`;
}

export function clock(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleTimeString('en-GB', { hour12: false });
}

/** UTC clock for the topbar, e.g. "14:32 UTC". */
export function utcClock(date = new Date()): string {
  return `${date.toISOString().slice(11, 16)} UTC`;
}

export function fmtNumber(value: number): string {
  return new Intl.NumberFormat('en-US').format(value);
}

/** Highest run id currently present in the loaded logs (the active or latest run). */
export function latestLogRunId(): number | null {
  let latest: number | null = null;
  for (const log of state.logs) {
    if (log.run_id === null) continue;
    if (latest === null || log.run_id > latest) latest = log.run_id;
  }
  return latest;
}

export function scoreBand(score: number): 'high' | 'mid' | 'low' {
  if (score >= 8) return 'high';
  if (score >= 6) return 'mid';
  return 'low';
}

export const statusLabels: Record<string, string> = {
  new: 'NEW',
  filtered_out: 'FILTERED',
  shortlisted: 'SHORTLISTED',
  applied: 'APPLIED',
  dismissed: 'DISMISSED',
};

export function splitList(value: string): string[] {
  return value
    .split(/[\n,]/)
    .map((s) => s.trim())
    .filter(Boolean);
}

export function joinList(values: string[]): string {
  return values.join(', ');
}

export type { RunSummary };
