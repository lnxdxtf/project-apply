use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A job as returned by a source, before scoring/filtering/persistence.
#[derive(Debug, Clone, Default)]
pub struct NormalizedJob {
    pub source: String,
    pub external_id: String,
    pub company: String,
    pub title: String,
    pub location: Option<String>,
    pub remote: Option<bool>,
    pub salary: Option<String>,
    pub url: String,
    pub description: Option<String>,
    pub posted_at: Option<String>,
    /// Board label that produced this row (e.g. "ashby:linear"), used for reporting.
    pub collected_from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
pub struct ScoreBreakdown {
    pub total: f32,
    /// 0..1 — role, seniority, remote and recency alignment.
    #[serde(default)]
    pub fit: f32,
    /// 0..1 — share of the posting's stack covered by the resume (title-heavy).
    #[serde(default)]
    pub stack: f32,
    pub title: f32,
    pub seniority: f32,
    pub remote: f32,
    pub recency: f32,
    pub matched_skills: Vec<String>,
    pub missing_skills: Vec<String>,
    /// Skills the posting mentions (catalog + profile terms), sorted.
    #[serde(default)]
    pub role_skills: Vec<String>,
    /// Subset of `role_skills` that is not on the resume.
    #[serde(default)]
    pub gap_skills: Vec<String>,
    /// Raw share of `role_skills` covered by the resume (0..1), used by the UI.
    #[serde(default)]
    pub coverage: f32,
    /// Number of skills the posting asks for.
    #[serde(default)]
    pub job_total: usize,
    /// Number of skills on the resume.
    #[serde(default)]
    pub cv_total: usize,
    pub reasons: Vec<String>,
    #[serde(default)]
    pub no_profile: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Job {
    pub id: String,
    pub source: String,
    /// Where the posting was found when the source is `agent` (e.g. "linkedin").
    #[serde(default)]
    pub origin: Option<String>,
    /// MCP client that inserted the posting (opencode, claude, gemini...).
    #[serde(default)]
    pub agent: Option<String>,
    pub external_id: String,
    pub company: String,
    pub title: String,
    pub location: Option<String>,
    pub remote: Option<bool>,
    pub salary: Option<String>,
    pub url: String,
    pub description: Option<String>,
    pub posted_at: Option<String>,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub score: f32,
    pub match_data: Option<ScoreBreakdown>,
    pub status: String,
    pub filter_reason: Option<String>,
    /// Every saved rule that rejected the job (first entry matches `filter_reason`).
    #[serde(default)]
    pub filter_reasons: Vec<String>,
    pub applied_at: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: i64,
    pub ts: String,
    /// running | ok | warn | error (legacy rows may hold info/success/job).
    pub level: String,
    pub scope: String,
    pub message: String,
    pub meta: Option<serde_json::Value>,
    pub run_id: Option<i64>,
    pub error: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
pub struct SourceSummary {
    pub source: String,
    pub ok: bool,
    pub fetched: u32,
    pub error: Option<String>,
}

/// One write performed by the MCP server, drained by the running app.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AgentEvent {
    pub id: i64,
    pub ts: String,
    /// jobs_upserted | job_applied | job_status | job_note | job_removed
    pub kind: String,
    pub origin: Option<String>,
    pub job_id: Option<String>,
    pub inserted: i64,
    pub updated: i64,
    pub duplicates: i64,
    pub rejected: i64,
}

/// One job applied through the MCP `set_job_status` tool.
#[derive(Debug, Clone, Serialize)]
pub struct AppliedJob {
    pub id: String,
    pub title: String,
    pub company: String,
    pub origin: Option<String>,
    pub agent: Option<String>,
}

/// Aggregated agent activity emitted to the frontend and used by notifications.
#[derive(Debug, Clone, Serialize, Default)]
pub struct AgentJobsSummary {
    pub inserted: u32,
    pub updated: u32,
    pub duplicates: u32,
    pub rejected: u32,
    pub origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
pub struct RunSummary {
    pub run_id: i64,
    pub trigger: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: String,
    pub fetched: u32,
    pub inserted: u32,
    pub updated: u32,
    pub filtered_out: u32,
    pub errors: u32,
    pub sources: Vec<SourceSummary>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct JobsQuery {
    pub status: Option<String>,
    pub min_score: Option<f32>,
    pub search: Option<String>,
    pub sort: Option<String>,
    pub limit: Option<u32>,
    /// Empty/None means every source.
    pub sources: Option<Vec<String>>,
    /// Only jobs seen/posted within the last N days.
    pub days: Option<i64>,
    /// View filter: only remote jobs (does not change stored statuses).
    pub remote_only: Option<bool>,
    /// Pagination offset for infinite scroll.
    pub offset: Option<u32>,
    /// Minimum stack coverage (0..1).
    pub min_coverage: Option<f32>,
    /// Maximum number of missing role skills.
    pub max_gaps: Option<i64>,
    /// Only jobs first seen after this RFC3339 timestamp.
    pub new_since: Option<String>,
    /// View filter: hide jobs whose title or description contains any of these.
    pub blocked_keywords: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, JsonSchema, Default)]
pub struct Stats {
    pub total: i64,
    pub new: i64,
    pub filtered_out: i64,
    pub shortlisted: i64,
    pub applied: i64,
    pub dismissed: i64,
    pub avg_score: f32,
    pub best_score: f32,
    pub last_24h: i64,
    /// Breakdown of `filtered_out` by the rule that rejected the job.
    pub filtered_location: i64,
    pub filtered_remote: i64,
    pub filtered_keywords: i64,
    pub filtered_title: i64,
    pub filtered_score: i64,
    pub filtered_other: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct WorkerStatus {
    pub running: bool,
    pub last_run_at: Option<String>,
    pub last_summary: Option<RunSummary>,
    pub db_path: String,
    pub total_jobs: i64,
    pub total_logs: i64,
}

/// One source completion, streamed to the topbar mini log.
#[derive(Debug, Clone, Serialize)]
pub struct SourceLogEntry {
    pub source: String,
    pub fetched: u32,
    pub inserted: u32,
    pub updated: u32,
    pub filtered: u32,
    pub ok: bool,
    pub error: Option<String>,
    pub at: String,
}
