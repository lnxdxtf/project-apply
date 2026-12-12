import { invoke } from '@tauri-apps/api/core';
import type { AtsSource } from './boardPresets';
import type {
  DetectedBoard,
  Job,
  JobsQuery,
  LogEntry,
  Profile,
  RunSummary,
  SerpApiStatus,
  Settings,
  SourceTermsPreview,
  Stats,
  WorkerStatus,
} from './types';

export const IS_TAURI =
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!IS_TAURI) {
    throw new Error('Comandos nativos só funcionam no app Tauri (npm run app:dev).');
  }
  return invoke<T>(cmd, args);
}

export const api = {
  getJobs: (query?: JobsQuery) => call<Job[]>('get_jobs', { query }),
  countJobs: (query?: JobsQuery) => call<number>('count_jobs', { query }),
  takeLastVisit: () => call<string | null>('take_last_visit'),
  markVisitSeen: () => call<void>('mark_visit_seen'),
  getJob: (id: string) => call<Job | null>('get_job', { id }),
  openJobUrl: (url: string) => call<void>('open_job_url', { url }),
  setJobStatus: (id: string, status: string) =>
    call<void>('set_job_status', { id, status }),
  getStats: () => call<Stats>('get_stats'),
  getSettings: () => call<Settings>('get_settings'),
  updateSettings: (settings: Settings) =>
    call<Settings>('update_settings', { settings }),
  activateBoardPresets: (presets: { source: AtsSource; slug: string }[]) =>
    call<Settings | null>('activate_board_presets', { presets }),
  resetSettings: (presets: { source: AtsSource; slug: string }[]) =>
    call<{ settings: Settings; rescored: number }>('reset_settings', { presets }),
  getProfile: () => call<Profile | null>('get_profile'),
  clearProfile: () => call<void>('clear_profile'),
  pickAndImportCv: () => call<Profile | null>('pick_and_import_cv'),
  setCvText: (text: string, filename?: string) =>
    call<Profile>('set_cv_text', { text, filename }),
  updateProfile: (profile: Profile) =>
    call<Profile>('update_profile', { profile }),
  runCycleNow: () => call<void>('run_cycle_now'),
  runDiscoveryNow: () => call<void>('run_discovery_now'),
  testNotification: () => call<void>('test_notification'),
  detectCompany: (name: string) => call<DetectedBoard | null>('detect_company', { name }),
  serpapiKeyStatus: () => call<boolean>('serpapi_key_status'),
  setSerpapiKey: (key: string) => call<void>('set_serpapi_key', { key }),
  clearSerpapiKey: () => call<void>('clear_serpapi_key'),
  testSerpapiKey: () => call<SerpApiStatus>('test_serpapi_key'),
  previewSourceTerms: (terms: string[]) =>
    call<SourceTermsPreview>('preview_source_terms', { terms }),
  getStatus: () => call<WorkerStatus>('get_status'),
  getRuns: (limit = 20) => call<RunSummary[]>('get_runs', { limit }),
  rescoreAll: () => call<number>('rescore_all'),
  getLogs: (limit = 400) => call<LogEntry[]>('get_logs', { limit }),
  clearJobs: () => call<number>('clear_jobs'),
  purgeOutsideTerms: () => call<number>('purge_outside_terms'),
  clearLogs: () => call<void>('clear_logs'),
};
