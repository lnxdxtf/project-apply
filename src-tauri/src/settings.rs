use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sources: Sources,
    pub schedule: Schedule,
    pub filters: Filters,
    pub search: Search,
    pub scoring: Scoring,
    pub notifications: Notifications,
    pub system: SystemSettings,
}

/// Boolean discovery through DuckDuckGo/SerpAPI, restricted to ATS domains whose
/// job pages publish `schema.org/JobPosting` structured data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    pub enabled: bool,
    /// Include discovery in scheduled worker cycles.
    pub run_with_worker: bool,
    /// `duckduckgo` (free) or `serpapi` (key, 250 free searches/month).
    pub provider: String,
    /// Global role terms used by the query builder, Gupy and Wellfound.
    pub terms: Vec<String>,
    /// Locations OR-ed into every generated query.
    pub locations: Vec<String>,
    /// ATS domains that get their own generated query.
    pub query_domains: Vec<String>,
    /// Optional per-search terms override (used when `use_global_terms` is false).
    pub terms_override: Vec<String>,
    pub use_global_terms: bool,
    /// When non-empty, these queries replace the generated ones.
    pub advanced_queries: Vec<String>,
    /// Legacy manual queries; migrated into `advanced_queries` on boot.
    pub queries: Vec<String>,
    /// Allowlist for pages opened by the search providers.
    pub domains: Vec<String>,
    pub max_pages_per_cycle: u32,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            enabled: true,
            run_with_worker: false,
            provider: "duckduckgo".into(),
            terms: vec![
                "rust".into(),
                "node".into(),
                "typescript".into(),
                "backend".into(),
                "full stack".into(),
                "software engineer".into(),
            ],
            locations: vec!["brazil".into(), "latam".into(), "remote".into()],
            query_domains: vec![
                "jobs.lever.co".into(),
                "apply.workable.com".into(),
                "jobs.smartrecruiters.com".into(),
            ],
            terms_override: Vec::new(),
            use_global_terms: true,
            advanced_queries: Vec::new(),
            queries: Vec::new(),
            domains: vec![
                "lever.co".into(),
                "workable.com".into(),
                "smartrecruiters.com".into(),
                "recruitee.com".into(),
                "teamtailor.com".into(),
                "breezy.hr".into(),
                "jobvite.com".into(),
                "bamboohr.com".into(),
                "personio.com".into(),
                "pinpointhq.com".into(),
            ],
            max_pages_per_cycle: 8,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sources: Sources::default(),
            schedule: Schedule::default(),
            filters: Filters::default(),
            search: Search::default(),
            scoring: Scoring::default(),
            notifications: Notifications::default(),
            system: SystemSettings::default(),
        }
    }
}

/// Desktop notifications for new roles above a threshold.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    pub enabled: bool,
    pub min_score: f32,
    /// 0 disables the coverage gate. Percentage (0..100).
    pub min_coverage_pct: f32,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            enabled: false,
            min_score: 7.0,
            min_coverage_pct: 0.0,
        }
    }
}

/// OS-level behaviour: launch at login (starts hidden in the tray).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemSettings {
    pub autostart: bool,
}

impl Default for SystemSettings {
    fn default() -> Self {
        Self { autostart: true }
    }
}

/// How the 0-10 match score is built: `10 × fit × stack^curve`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Scoring {
    /// Relative weights of the fit components (normalised at scoring time).
    pub weight_role: f32,
    pub weight_seniority: f32,
    pub weight_remote: f32,
    pub weight_recency: f32,
    /// Stack curve: 0.7 soft, 0.85 balanced, 1.0 strict.
    pub stack_curve: f32,
    /// Stacks that should sink a posting when the CV does not have them.
    pub avoid_stacks: Vec<String>,
    /// Treat titles without a level ("Software Engineer") as mid-level.
    pub unleveled_mid: bool,
}

impl Default for Scoring {
    fn default() -> Self {
        Self {
            weight_role: 2.5,
            weight_seniority: 1.5,
            weight_remote: 1.0,
            weight_recency: 1.0,
            stack_curve: 0.85,
            avoid_stacks: Vec::new(),
            unleveled_mid: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Sources {
    /// Ashby job board slugs, e.g. "linear" -> https://jobs.ashbyhq.com/linear
    pub ashby: Vec<String>,
    /// Greenhouse board tokens, e.g. "gitlab"
    pub greenhouse: Vec<String>,
    /// Lever board slugs, e.g. "supermove" -> https://jobs.lever.co/supermove
    pub lever: Vec<String>,
    /// Workable account slugs, e.g. "huggingface"
    pub workable: Vec<String>,
    pub remoteok: bool,
    /// Keyless remote-job feeds.
    pub remotive: bool,
    pub weworkremotely: bool,
    pub jobicy: bool,
    /// Search terms used against the public Gupy portal (Brazil's largest ATS).
    /// Empty disables the source. Ignored when `gupy_use_global` is true.
    pub gupy_terms: Vec<String>,
    /// Use the global search terms instead of `gupy_terms`.
    pub gupy_use_global: bool,
    /// Wellfound role pages (listing + JSON-LD detail).
    pub wellfound: bool,
    pub wellfound_terms: Vec<String>,
    /// Use the global search terms instead of `wellfound_terms`.
    pub wellfound_use_global: bool,
    pub programathor: bool,
    pub himalayas: bool,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            ashby: vec!["linear".into(), "ramp".into()],
            greenhouse: vec!["gitlab".into(), "coinbase".into()],
            lever: vec![
                "supermove".into(),
                "nava".into(),
                "bluecoding".into(),
                "traackr".into(),
                "voltus".into(),
            ],
            workable: vec![
                "huggingface".into(),
                "datavisor-jobs".into(),
                "performyard".into(),
            ],
            remoteok: true,
            remotive: true,
            weworkremotely: true,
            jobicy: true,
            gupy_terms: vec![
                "desenvolvedor".into(),
                "engenheiro de software".into(),
                "backend".into(),
                "frontend".into(),
                "full stack".into(),
                "dados".into(),
            ],
            gupy_use_global: false,
            wellfound: true,
            wellfound_terms: vec![
                "software-engineer".into(),
                "backend-engineer".into(),
                "full-stack-engineer".into(),
                "frontend-engineer".into(),
                "devops-engineer".into(),
                "data-engineer".into(),
            ],
            wellfound_use_global: false,
            programathor: true,
            himalayas: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    /// Minutes between automatic runs. 0 disables the scheduler.
    pub interval_minutes: u64,
    pub run_on_start: bool,
    /// Safety cap of jobs processed per source and cycle.
    pub max_jobs_per_source: u32,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            interval_minutes: 120,
            run_on_start: true,
            max_jobs_per_source: 250,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub remote_only: bool,
    /// At least one of these must appear in title/description (empty = no requirement).
    pub keywords_required: Vec<String>,
    /// Any of these disqualifies the job.
    pub keywords_blocked: Vec<String>,
    /// At least one of these must match location/title (empty = any location).
    pub locations_allowed: Vec<String>,
    /// Jobs scoring below this are marked filtered_out.
    pub min_score: f32,
    /// Hide jobs whose title contains these (applies to filtering, not scoring).
    pub title_blocked: Vec<String>,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            remote_only: true,
            keywords_required: Vec::new(),
            keywords_blocked: Vec::new(),
            locations_allowed: Vec::new(),
            min_score: 0.0,
            title_blocked: Vec::new(),
        }
    }
}
