export interface ScoreBreakdown {
  total: number;
  /** 0..1 — role, seniority, remote and recency alignment. */
  fit?: number;
  /** 0..1 — share of the posting's stack covered by the resume. */
  stack?: number;
  title: number;
  seniority: number;
  remote: number;
  recency: number;
  matched_skills: string[];
  missing_skills: string[];
  /** Skills the posting mentions, when scored by the current backend. */
  role_skills?: string[];
  /** Subset of `role_skills` that is not on the resume. */
  gap_skills?: string[];
  /** Raw share of `role_skills` covered by the resume (0..1). */
  coverage?: number;
  /** Number of skills the posting asks for. */
  job_total?: number;
  /** Number of skills on the resume. */
  cv_total?: number;
  reasons: string[];
  no_profile: boolean;
}

export type JobStatus = 'new' | 'filtered_out' | 'shortlisted' | 'applied' | 'dismissed';

export interface Job {
  id: string;
  source: string;
  /** Where the posting was found when source is `agent` (e.g. linkedin). */
  origin: string | null;
  /** MCP client that inserted the posting (opencode, claude, gemini...). */
  agent: string | null;
  external_id: string;
  company: string;
  title: string;
  location: string | null;
  remote: boolean | null;
  salary: string | null;
  url: string;
  description: string | null;
  posted_at: string | null;
  first_seen_at: string;
  last_seen_at: string;
  score: number;
  match_data: ScoreBreakdown | null;
  status: JobStatus;
  filter_reason: string | null;
  /** Every saved rule that rejected the job; first entry matches `filter_reason`. */
  filter_reasons?: string[];
  applied_at: string | null;
  notes: string | null;
}

export interface LogEntry {
  id: number;
  ts: string;
  /** running | ok | warn | error (legacy rows may hold info/success/job). */
  level: 'running' | 'ok' | 'warn' | 'error' | string;
  scope: string;
  message: string;
  meta: Record<string, unknown> | null;
  run_id: number | null;
  error: string | null;
  updated_at: string | null;
}

export interface SourceSummary {
  source: string;
  ok: boolean;
  fetched: number;
  error: string | null;
}

export interface RunSummary {
  run_id: number;
  trigger: string;
  started_at: string;
  finished_at: string | null;
  status: string;
  fetched: number;
  inserted: number;
  updated: number;
  filtered_out: number;
  errors: number;
  sources: SourceSummary[];
}

export interface Stats {
  total: number;
  new: number;
  filtered_out: number;
  shortlisted: number;
  applied: number;
  dismissed: number;
  avg_score: number;
  best_score: number;
  last_24h: number;
  filtered_location: number;
  filtered_remote: number;
  filtered_keywords: number;
  filtered_title: number;
  filtered_score: number;
  filtered_other: number;
}

export interface WorkerStatus {
  running: boolean;
  last_run_at: string | null;
  last_summary: RunSummary | null;
  db_path: string;
  total_jobs: number;
  total_logs: number;
}

export interface SourceLogEntry {
  source: string;
  fetched: number;
  inserted: number;
  updated: number;
  filtered: number;
  ok: boolean;
  error: string | null;
  at: string;
}

export interface SourcesSettings {
  ashby: string[];
  ashby_enabled: boolean;
  greenhouse: string[];
  greenhouse_enabled: boolean;
  lever: string[];
  lever_enabled: boolean;
  workable: string[];
  workable_enabled: boolean;
  wellfound: boolean;
  gupy: boolean;
  remoteok: boolean;
  remotive: boolean;
  weworkremotely: boolean;
  jobicy: boolean;
  programathor: boolean;
  himalayas: boolean;
}

export interface DetectedBoard {
  source: 'ashby' | 'greenhouse' | 'lever' | 'workable';
  slug: string;
}

export interface SerpApiStatus {
  remaining: number | null;
  plan: string | null;
}

export interface SourceTermsPreview {
  search: string[];
  gupy: string[];
  wellfound: string[];
  remoteok: string[];
}

export interface ScheduleSettings {
  interval_minutes: number;
  run_on_start: boolean;
  max_jobs_per_source: number;
}

export interface FilterSettings {
  remote_only: boolean;
  keywords_required: string[];
  keywords_blocked: string[];
  locations_allowed: string[];
  min_score: number;
  title_blocked: string[];
}

export interface SearchSettings {
  enabled: boolean;
  run_with_worker: boolean;
  /** Single term list, translated per source (search/Gupy/Wellfound/RemoteOK). */
  terms: string[];
  locations: string[];
  query_domains: string[];
  advanced_queries: string[];
  /** Legacy manual queries, kept for migration only. */
  queries?: string[];
  domains: string[];
  max_pages_per_cycle: number;
}

export interface ScoringSettings {
  weight_role: number;
  weight_seniority: number;
  weight_remote: number;
  weight_recency: number;
  /** 0.7 soft, 0.85 balanced, 1.0 strict. */
  stack_curve: number;
  avoid_stacks: string[];
  unleveled_mid: boolean;
}

export interface NotificationsSettings {
  enabled: boolean;
  min_score: number;
  /** 0 disables the coverage gate; percentage 0..100. */
  min_coverage_pct: number;
  /** 0 disables the daily cap. */
  max_per_day: number;
}

export interface SystemSettings {
  /** Launch at login; starts hidden in the tray. */
  autostart: boolean;
}

export interface McpSettings {
  /** Master switch for the local stdio MCP server. */
  enabled: boolean;
  /** Allow write tools (job ingestion, statuses, notes). */
  allow_writes: boolean;
  /** Maximum jobs accepted in one upsert_jobs call. */
  max_upsert: number;
  /** Show a toast + notification sound when agents insert jobs. */
  notify: boolean;
}

export interface Settings {
  sources: SourcesSettings;
  schedule: ScheduleSettings;
  filters: FilterSettings;
  search: SearchSettings;
  scoring: ScoringSettings;
  notifications: NotificationsSettings;
  system: SystemSettings;
  mcp: McpSettings;
}

export interface Profile {
  source_filename: string | null;
  full_name: string | null;
  email: string | null;
  phone: string | null;
  links: string[];
  skills: string[];
  seniority: string | null;
  years_experience: number | null;
  languages: string[];
  raw_text: string;
  updated_at: string | null;
}

export interface JobsQuery {
  status?: string;
  min_score?: number;
  search?: string;
  sort?: string;
  limit?: number;
  sources?: string[];
  days?: number | null;
  /** View filter: only remote jobs; stored statuses are untouched. */
  remote_only?: boolean;
  /** View filter: hide jobs whose title or description contains these. */
  blocked_keywords?: string[];
  /** Pagination offset for infinite scroll. */
  offset?: number;
  /** Minimum stack coverage (0..1). */
  min_coverage?: number;
  /** Maximum number of missing role skills. */
  max_gaps?: number;
  /** Only jobs first seen after this RFC3339 timestamp. */
  new_since?: string;
}
