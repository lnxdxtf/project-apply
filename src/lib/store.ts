import { reactive } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';

import { api, IS_TAURI } from './api';
import {
  createDemo,
  demoListJobs,
  demoParseProfile,
  demoRunCycle,
  demoStats,
  demoWorkerStatus,
  DEMO_CATALOG,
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
  catalog: [] as string[],
  query: {
    status: 'new',
    min_score: 0,
    search: '',
    sort: 'score_desc',
    limit: 300,
    sources: [],
    days: null,
  } as JobsQuery,
  logLevel: 'all',
  logAutoscroll: true,
  toast: null as Toast | null,
});

const demo = reactive(createDemo());
if (!IS_TAURI) restoreDemo(demo);
let toastTimer: ReturnType<typeof setTimeout> | null = null;
const unlisteners: UnlistenFn[] = [];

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
}

// ------------------------------------------------------------------ refresh

export async function refreshJobs() {
  state.jobs = IS_TAURI ? await api.getJobs({ ...state.query }) : demoListJobs(demo, state.query);
}

export async function refreshStats() {
  state.stats = IS_TAURI ? await api.getStats() : demoStats(demo);
}

export async function refreshStatus() {
  state.status = IS_TAURI ? await api.getStatus() : demoWorkerStatus(demo);
}

export async function refreshLogs() {
  state.logs = IS_TAURI ? await api.getLogs(500) : [...demo.logs];
}

export async function refreshSettings() {
  state.settings = IS_TAURI ? await api.getSettings() : demo.settings;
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
  ]);
}

// ------------------------------------------------------------------ actions

export async function runCycleNow() {
  try {
    if (!IS_TAURI) {
      state.status = { ...demoWorkerStatus(demo), running: true };
      pushDemoLog(demo, 'info', 'worker', 'cycle started (demo mode)');
      setTimeout(() => {
        const summary = demoRunCycle(demo);
        pushDemoLog(
          demo,
          'success',
          'worker',
          `cycle #${summary.run_id} done: ${summary.fetched} fetched, ${summary.inserted} new, ${summary.filtered_out} filtered`
        );
        demo.status = { ...demo.status, running: false, last_run_at: summary.finished_at, last_summary: summary };
        state.status = demoWorkerStatus(demo);
        state.logs = [...demo.logs];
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
    await openUrl(job.url);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function importCvFromDialog() {
  if (!IS_TAURI) {
    notify('info', 'Web mode uses pasted text — PDF import needs the desktop app.');
    return;
  }
  try {
    const selected = await open({
      multiple: false,
      title: 'Select your resume PDF',
      filters: [{ name: 'PDF', extensions: ['pdf'] }],
    });
    const path = Array.isArray(selected) ? selected[0] : selected;
    if (!path) return;
    state.busy = true;
    state.profile = await api.importCv(path);
    notify('success', `Resume imported: ${state.profile.skills.length} skills detected.`);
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
        'success',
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

export async function saveSettings(settings: Settings) {
  try {
    if (!IS_TAURI) {
      demo.settings = settings;
      state.settings = settings;
      applyDemoFilters();
      persistDemo(demo);
      notify('success', 'Settings saved.');
      await Promise.all([refreshJobs(), refreshStats()]);
      return;
    }
    state.settings = await api.updateSettings(settings);
    notify('success', 'Settings saved.');
    await Promise.all([refreshJobs(), refreshStats(), refreshStatus()]);
  } catch (err) {
    notify('error', String(err));
  }
}

export async function saveProfile(profile: Profile) {
  try {
    if (!IS_TAURI) {
      demo.profile = profile;
      state.profile = profile;
      persistDemo(demo);
      notify('success', 'Profile updated.');
      await Promise.all([refreshStats(), refreshJobs()]);
      return;
    }
    state.profile = await api.updateProfile(profile);
    notify('success', 'Profile updated.');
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
      notify('success', 'Logs cleared.');
      return;
    }
    await api.clearLogs();
    state.logs = [];
    notify('success', 'Logs limpos.');
  } catch (err) {
    notify('error', String(err));
  }
}

/** Applies the configured minimum score / remote gate to the demo jobs. */
function applyDemoFilters() {
  const min = demo.settings.filters.min_score;
  const remoteOnly = demo.settings.filters.remote_only;
  for (const job of demo.jobs) {
    if (job.status === 'applied' || job.status === 'dismissed' || job.status === 'shortlisted') continue;
    if (remoteOnly && job.remote !== true) {
      job.status = 'filtered_out';
      job.filter_reason = 'remote only';
    } else if (job.score < min) {
      job.status = 'filtered_out';
      job.filter_reason = `score ${job.score.toFixed(1)} below minimum (${min.toFixed(1)})`;
    } else {
      job.status = 'new';
      job.filter_reason = null;
    }
  }
}

// ------------------------------------------------------------------- events

function pushLog(entry: LogEntry) {
  if (state.logs.some((l) => l.id !== 0 && l.id === entry.id)) return;
  state.logs.push(entry);
  if (state.logs.length > 900) {
    state.logs.splice(0, state.logs.length - 900);
  }
}

export async function init() {
  if (!IS_TAURI) {
    state.catalog = DEMO_CATALOG;
    // Keep demo statuses consistent with the restored settings (e.g. remote-only default).
    applyDemoFilters();
    await refreshAll();
    await refreshLogs();
    state.ready = true;
    notify('info', 'Web mode: demo data. Run "bun run app:dev" for the desktop app.');
    return;
  }

  try {
    const [catalog] = await Promise.all([api.getSkillCatalog(), refreshAll(), refreshLogs()]);
    state.catalog = catalog;
  } catch (err) {
    notify('error', String(err));
  } finally {
    state.ready = true;
  }

  unlisteners.push(
    await listen<LogEntry>('worker-log', (event) => pushLog(event.payload)),
    await listen('jobs-updated', async () => {
      await Promise.all([refreshJobs(), refreshStats()]);
    }),
    await listen('worker-run', async () => {
      await Promise.all([refreshStatus(), refreshStats(), refreshJobs()]);
    }),
    await listen('worker-status', async () => {
      await refreshStatus();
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
