/**
 * Backend de demonstração para quando o frontend roda no navegador (`bun run dev`),
 * sem Tauri. Mantém o app inteiramente navegável — útil para design e para o smoke test.
 */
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

const MINUTE = 60_000;
const iso = (minutesAgo: number) => new Date(Date.now() - minutesAgo * MINUTE).toISOString();

function demoSkills(text: string): string[] {
  const lines = text.split(/\r?\n/);
  const heading = /^(skills|technical skills|compet[eê]ncias|habilidades|tecnologias|stack|tools)\b/i;
  const stop = /^(experience|education|projects|languages|summary|experi[eê]ncia|educa[cç][aã]o|projetos|idiomas|resumo)\b/i;
  const out: string[] = [];
  let inSection = false;
  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    if (!inSection) {
      if (heading.test(trimmed)) inSection = true;
      continue;
    }
    if (stop.test(trimmed)) break;
    const items = trimmed
      .replace(/^[-*•·]\s*/, '')
      .split(/[,;|/]/)
      .map((item) => item.trim())
      .filter(Boolean);
    for (const item of items) {
      if (item.length < 2 || item.length > 48 || item.split(/\s+/).length > 5) continue;
      if (!out.some((known) => known.toLowerCase() === item.toLowerCase())) out.push(item);
    }
    if (out.length >= 60) break;
  }
  return out;
}

function job(partial: Partial<Job> & Pick<Job, 'id' | 'company' | 'title' | 'score'>): Job {
  return {
    source: 'ashby',
    origin: null,
    agent: null,
    external_id: partial.id,
    location: 'Remote',
    remote: true,
    salary: null,
    url: 'https://example.com',
    description: '',
    posted_at: iso(120),
    first_seen_at: iso(120),
    last_seen_at: iso(30),
    match_data: null,
    status: 'new',
    filter_reason: null,
    filter_reasons: [],
    applied_at: null,
    notes: null,
    ...partial,
  } as Job;
}

export interface Demo {
  jobs: Job[];
  logs: LogEntry[];
  settings: Settings;
  profile: Profile | null;
  status: WorkerStatus;
  nextLogId: number;
  lastVisitAt: string;
}

const defaultSettings = (): Settings => ({
  sources: {
    ashby: ['linear', 'ramp'],
    ashby_enabled: true,
    greenhouse: ['gitlab', 'coinbase'],
    greenhouse_enabled: true,
    lever: ['supermove', 'bluecoding'],
    lever_enabled: true,
    workable: ['huggingface'],
    workable_enabled: true,
    wellfound: true,
    gupy: true,
    remoteok: true,
    remotive: true,
    weworkremotely: true,
    jobicy: true,
    programathor: true,
    himalayas: true,
  },
  schedule: { interval_minutes: 120, run_on_start: true, max_jobs_per_source: 250 },
  filters: {
    remote_only: true,
    keywords_required: [],
    keywords_blocked: ['PHP'],
    locations_allowed: [],
    min_score: 5,
    title_blocked: [],
  },
  scoring: {
    weight_role: 2.5,
    weight_seniority: 1.5,
    weight_remote: 1,
    weight_recency: 1,
    stack_curve: 0.85,
    avoid_stacks: [],
    unleveled_mid: true,
  },
  notifications: {
    enabled: false,
    min_score: 7,
    min_coverage_pct: 0,
    max_per_day: 6,
  },
  system: {
    autostart: true,
  },
  mcp: {
    enabled: false,
    allow_writes: true,
    max_upsert: 50,
    notify: true,
  },
  search: {
    enabled: true,
    run_with_worker: false,
    terms: ['rust', 'node', 'typescript', 'backend', 'full stack'],
    locations: ['brazil', 'latam', 'remote'],
    query_domains: ['jobs.lever.co', 'apply.workable.com'],
    advanced_queries: [],
    queries: [],
    domains: ['lever.co', 'workable.com', 'smartrecruiters.com'],
    max_pages_per_cycle: 8,
  },
});

export function createDemo(): Demo {
  const jobs: Job[] = [
    job({
      id: 'demo-linear-fullstack',
      source: 'ashby',
      company: 'Linear',
      title: 'Senior Fullstack Engineer',
      location: 'Europe; North America',
      score: 8.4,
      posted_at: iso(140),
      last_seen_at: iso(30),
      description:
        'We are looking for an experienced engineer to build product surfaces with TypeScript and Rust. Remote across Europe and North America.',
      match_data: {
        total: 8.4,
        fit: 0.92,
        stack: 0.9,
        title: 2.5,
        seniority: 1.5,
        remote: 1,
        recency: 0.85,
        matched_skills: ['Rust', 'TypeScript', 'Vue'],
        missing_skills: ['Tauri', 'SQLite'],
        role_skills: ['React', 'Rust', 'TypeScript', 'Vue'],
        gap_skills: ['React'],
        coverage: 0.75,
        job_total: 4,
        cv_total: 5,
        reasons: ['3 skills in common', 'role match (fullstack)', 'seniority aligned'],
        no_profile: false,
      },
    }),
    job({
      id: 'demo-gitlab-backend',
      source: 'greenhouse',
      company: 'GitLab',
      title: 'Backend Engineer, Rust Tooling',
      location: 'Remote, Brazil',
      score: 6.9,
      posted_at: iso(900),
      last_seen_at: iso(300),
      description: 'Rust, Kubernetes and PostgreSQL. Fully remote in LATAM.',
      match_data: {
        total: 6.9,
        fit: 0.86,
        stack: 0.78,
        title: 1.1,
        seniority: 1.5,
        remote: 1,
        recency: 0.65,
        matched_skills: ['Rust', 'SQLite'],
        missing_skills: ['Vue', 'Tauri', 'TypeScript'],
        role_skills: ['Kubernetes', 'PostgreSQL', 'Rust', 'SQLite'],
        gap_skills: ['Kubernetes', 'PostgreSQL'],
        coverage: 0.5,
        job_total: 4,
        cv_total: 5,
        reasons: ['2 skills in common', 'remote role'],
        no_profile: false,
      },
    }),
    job({
      id: 'demo-ashby-staff-backend',
      source: 'ashby',
      company: 'Northwind',
      title: 'Staff Backend Engineer, Payments',
      location: 'New York, NY',
      remote: false,
      score: 4.5,
      posted_at: iso(40 * 24 * 60),
      last_seen_at: iso(35 * 24 * 60),
      description: 'Payments platform: Go, Kafka and PostgreSQL. Hybrid NYC, 3 days on-site.',
      match_data: {
        total: 4.5,
        fit: 0.68,
        stack: 0.77,
        title: 2.5,
        seniority: 1,
        remote: 0.35,
        recency: 0.25,
        matched_skills: ['PostgreSQL', 'Redis'],
        missing_skills: ['Rust', 'Vue'],
        role_skills: ['Go', 'Kafka', 'PostgreSQL', 'Redis'],
        gap_skills: ['Go', 'Kafka'],
        coverage: 0.5,
        job_total: 4,
        cv_total: 4,
        reasons: ['2 skills in common', 'role match (backend)', 'onsite/hybrid role'],
        no_profile: false,
      },
    }),
    job({
      id: 'demo-remoteok-pm',
      source: 'remoteok',
      company: 'Intermedia',
      title: 'Senior Product Manager',
      location: 'Worldwide',
      salary: '$120000 - $160000',
      score: 2.1,
      posted_at: iso(60),
      last_seen_at: iso(10),
      description: 'Own the AI product roadmap.',
      status: 'filtered_out',
      filter_reason: 'score 2.1 below minimum (5.0)',
      match_data: {
        total: 2.1,
        fit: 0.58,
        stack: 0.3,
        title: 0,
        seniority: 0.7,
        remote: 1,
        recency: 1,
        matched_skills: [],
        missing_skills: ['Rust', 'TypeScript', 'Vue'],
        role_skills: [],
        gap_skills: [],
        coverage: 0,
        job_total: 0,
        cv_total: 3,
        reasons: ['no profile skill mentioned', 'role outside your area (product)'],
        no_profile: false,
      },
    }),
  ];

  return {
    jobs,
    logs: [
      {
        id: 1,
        ts: iso(13),
        level: 'ok',
        scope: 'worker',
        message: 'run #1 finished · 41 fetched · 3 new · 1 filtered · 0 error(s)',
        meta: null,
        run_id: 1,
        error: null,
        updated_at: iso(12),
      },
      {
        id: 2,
        ts: iso(12.8),
        level: 'ok',
        scope: 'ashby:linear',
        message: '22 job(s) read · 2 new · 0 known',
        meta: null,
        run_id: 1,
        error: null,
        updated_at: iso(12.8),
      },
      {
        id: 3,
        ts: iso(12.7),
        level: 'ok',
        scope: 'gupy:desenvolvedor',
        message: '16 job(s) read · 1 new · 4 filtered',
        meta: null,
        run_id: 1,
        error: null,
        updated_at: iso(12.7),
      },
      {
        id: 4,
        ts: iso(12.6),
        level: 'warn',
        scope: 'search:serpapi',
        message: 'discovery failed',
        meta: null,
        run_id: 1,
        error: 'SerpAPI key is not configured (Settings → 04 DISCOVERY)',
        updated_at: iso(12.6),
      },
      {
        id: 5,
        ts: iso(12.5),
        level: 'error',
        scope: 'programathor',
        message: 'source request failed',
        meta: null,
        run_id: 1,
        error: 'HTTP 503 em https://programathor.com.br/jobs?page=2',
        updated_at: iso(12.5),
      },
    ],
    nextLogId: 6,
    lastVisitAt: iso(24 * 60),
    settings: defaultSettings(),
    profile: null,
    status: {
      running: false,
      last_run_at: iso(12),
      last_summary: {
        run_id: 1,
        trigger: 'demo',
        started_at: iso(13),
        finished_at: iso(12),
        status: 'ok',
        fetched: 41,
        inserted: 3,
        updated: 0,
        filtered_out: 1,
        errors: 0,
        sources: [],
      },
      db_path: 'web mode (no SQLite)',
      total_jobs: 3,
      total_logs: 4,
    },
  };
}

// ------------------------------------------------------------------ consultas

export function demoNewSince(demo: Demo, since: string): number {
  return demo.jobs.filter((job) => job.first_seen_at > since).length;
}

export function demoStats(demo: Demo): Stats {
  const jobs = demo.jobs;
  const scores = jobs.map((j) => j.score);
  const filtered = jobs.filter((j) => j.status === 'filtered_out');
  const reasonStarts = (prefix: string) =>
    filtered.filter((j) => (j.filter_reason ?? '').startsWith(prefix)).length;
  return {
    total: jobs.length,
    new: jobs.filter((j) => j.status === 'new').length,
    filtered_out: filtered.length,
    shortlisted: jobs.filter((j) => j.status === 'shortlisted').length,
    applied: jobs.filter((j) => j.status === 'applied').length,
    dismissed: jobs.filter((j) => j.status === 'dismissed').length,
    avg_score: scores.length ? scores.reduce((a, b) => a + b, 0) / scores.length : 0,
    best_score: scores.length ? Math.max(...scores) : 0,
    last_24h: jobs.filter((j) => Date.now() - new Date(j.last_seen_at).getTime() < 86_400_000).length,
    filtered_location: reasonStarts('location not in'),
    filtered_remote: reasonStarts('remote only'),
    filtered_keywords: filtered.filter((j) => {
      const reason = j.filter_reason ?? '';
      return reason.startsWith('blocked keyword') || reason.startsWith('missing a required keyword');
    }).length,
    filtered_title: reasonStarts('blocked title'),
    filtered_score: reasonStarts('score '),
    filtered_other: 0,
  };
}

const DEMO_WEB_BOARDS = new Set(['web', 'lever', 'ashby', 'greenhouse', 'workable']);

export function demoListJobs(demo: Demo, query: JobsQuery): Job[] {
  const search = (query.search ?? '').trim().toLowerCase();
  const minScore = query.min_score ?? 0;
  const status = query.status ?? 'all';
  const sources = query.sources ?? [];
  const days = query.days ?? 0;
  const remoteOnly = query.remote_only === true;
  const offset = query.offset ?? 0;
  const minCoverage = query.min_coverage ?? 0;
  const maxGaps = query.max_gaps ?? null;
  const blocked = (query.blocked_keywords ?? []).map((k) => k.trim().toLowerCase()).filter(Boolean);
  const cutoff = days > 0 ? Date.now() - days * 86_400_000 : null;

  const filtered = demo.jobs.filter((j) => {
    if (status !== 'all' && j.status !== status) return false;
    if (j.score < minScore) return false;
    if (remoteOnly && j.remote !== true) return false;
    if (minCoverage > 0 && (j.match_data?.coverage ?? 0) < minCoverage) return false;
    if (maxGaps !== null && (j.match_data?.gap_skills?.length ?? 99) > maxGaps) return false;
    if (sources.length) {
      const matches = sources.some((source) =>
        source === 'web' ? DEMO_WEB_BOARDS.has(j.source) : j.source === source
      );
      if (!matches) return false;
    }
    if (cutoff !== null) {
      const date = new Date(j.posted_at ?? j.first_seen_at).getTime();
      if (Number.isNaN(date) || date < cutoff) return false;
    }
    if (search) {
      const haystack = `${j.title} ${j.company} ${j.description ?? ''}`.toLowerCase();
      if (!haystack.includes(search)) return false;
    }
    if (blocked.length) {
      const title = j.title.toLowerCase();
      const body = (j.description ?? '').toLowerCase();
      if (blocked.some((keyword) => title.includes(keyword) || body.includes(keyword))) return false;
    }
    return true;
  });
  const sorted = [...filtered];
  const postedAt = (job: Job) => new Date(job.posted_at ?? job.first_seen_at).getTime();
  switch (query.sort) {
    case 'newest':
      sorted.sort((a, b) => postedAt(b) - postedAt(a) || a.id.localeCompare(b.id));
      break;
    case 'oldest':
      sorted.sort((a, b) => postedAt(a) - postedAt(b) || a.id.localeCompare(b.id));
      break;
    case 'score_asc':
      sorted.sort((a, b) => a.score - b.score || b.last_seen_at.localeCompare(a.last_seen_at));
      break;
    case 'coverage':
      sorted.sort(
        (a, b) =>
          (b.match_data?.coverage ?? 0) - (a.match_data?.coverage ?? 0) ||
          (a.match_data?.gap_skills?.length ?? 0) - (b.match_data?.gap_skills?.length ?? 0)
      );
      break;
    default:
      sorted.sort((a, b) => b.score - a.score || b.last_seen_at.localeCompare(a.last_seen_at));
  }
  return sorted.slice(offset, offset + (query.limit ?? 50));
}

// ------------------------------------------------------------------- perfil

export function demoParseProfile(text: string, filename?: string): Profile {
  const lower = text.toLowerCase();
  const skills = demoSkills(text);
  const seniority = /principal|staff/.test(lower)
    ? 'staff'
    : /tech lead|team lead|\blead\b/.test(lower)
      ? 'lead'
      : /senior|sênior|\bsr\.?\b/.test(lower)
        ? 'senior'
        : /pleno|mid-level|mid level/.test(lower)
          ? 'mid'
          : /junior|\bjr\.?\b|estagi/.test(lower)
            ? 'junior'
            : null;
  const yearsMatch = /(\d{1,2})\s*\+?\s*(?:anos|years)/i.exec(text);
  const languages = [
    /portugu/i.test(text) ? 'Portuguese' : null,
    /ingl[eê]s|english/i.test(text) ? 'English' : null,
    /espanhol|spanish/i.test(text) ? 'Spanish' : null,
  ].filter((l): l is string => Boolean(l));
  const email = /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/.exec(text)?.[0] ?? null;
  const firstLine = text.split('\n').map((l) => l.trim()).find((l) => l.length > 2 && !l.includes('@'));

  return {
    source_filename: filename ?? null,
    full_name: firstLine ?? null,
    email,
    phone: null,
    links: [],
    skills,
    seniority,
    years_experience: yearsMatch ? Number(yearsMatch[1]) : null,
    languages,
    raw_text: text,
    updated_at: new Date().toISOString(),
  };
}

// -------------------------------------------------------------------- ciclo

export function demoRunCycle(demo: Demo): RunSummary {
  const now = new Date().toISOString();
  const summary: RunSummary = {
    run_id: (demo.status.last_summary?.run_id ?? 0) + 1,
    trigger: 'manual',
    started_at: now,
    finished_at: now,
    status: 'ok',
    fetched: demo.jobs.length + 38,
    inserted: 0,
    updated: demo.jobs.length,
    filtered_out: demo.jobs.filter((j) => j.status === 'filtered_out').length,
    errors: 0,
    sources: [
      { source: 'ashby:linear', ok: true, fetched: 22, error: null },
      { source: 'greenhouse:gitlab', ok: true, fetched: 215, error: null },
      { source: 'remoteok', ok: true, fetched: 100, error: null },
    ],
  };
  return summary;
}

export function pushDemoLog(
  demo: Demo,
  level: string,
  scope: string,
  message: string,
  runId: number | null = null,
  error: string | null = null
): LogEntry {
  const entry: LogEntry = {
    id: demo.nextLogId++,
    ts: new Date().toISOString(),
    level,
    scope,
    message,
    meta: null,
    run_id: runId,
    error,
    updated_at: new Date().toISOString(),
  };
  demo.logs.push(entry);
  if (demo.logs.length > 900) demo.logs.splice(0, demo.logs.length - 900);
  return entry;
}

export function demoWorkerStatus(demo: Demo): WorkerStatus {
  return {
    ...demo.status,
    total_jobs: demo.jobs.length,
    total_logs: demo.logs.length,
  };
}

// ------------------------------------------------------------- persistência

const STORAGE_KEY = 'project-apply-demo-v2';

/** Mantém settings/perfil/status das vagas entre reloads no modo web. */
export function restoreDemo(demo: Demo) {
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (!raw) return false;
    const saved = JSON.parse(raw) as {
      settings?: Settings;
      profile?: Profile | null;
      statuses?: Record<string, { status: string; filter_reason: string | null }>;
      lastVisitAt?: string;
    };
    if (saved.settings) demo.settings = saved.settings;
    if (saved.profile) demo.profile = saved.profile;
    if (saved.lastVisitAt) demo.lastVisitAt = saved.lastVisitAt;
    if (saved.statuses) {
      for (const job of demo.jobs) {
        const entry = saved.statuses[job.id];
        if (entry) {
          job.status = entry.status as Job['status'];
          job.filter_reason = entry.filter_reason;
        }
      }
    }
    return true;
  } catch {
    /* storage indisponível: segue com os dados de fábrica */
    return false;
  }
}

export function persistDemo(demo: Demo) {
  try {
    const statuses: Record<string, { status: string; filter_reason: string | null }> = {};
    for (const job of demo.jobs) {
      statuses[job.id] = { status: job.status, filter_reason: job.filter_reason };
    }
    globalThis.localStorage?.setItem(
      STORAGE_KEY,
      JSON.stringify({
        settings: demo.settings,
        profile: demo.profile,
        statuses,
        lastVisitAt: demo.lastVisitAt,
      })
    );
  } catch {
    /* ignore */
  }
}
