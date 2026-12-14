use chrono::{DateTime, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;

use crate::db::Db;
use crate::models::{Job, NormalizedJob, RunSummary, Stats};
use crate::profile::Profile;
use crate::settings::Settings;
use crate::url_guard::validate_job_url;
use crate::worker::{self, IngestOutcome};

use super::MAX_BATCH_LIMIT;

fn err_string<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

fn round2(value: f32) -> f64 {
    ((value as f64) * 100.0).round() / 100.0
}

pub fn normalize_status(raw: &str) -> Result<String, String> {
    let value = raw.trim().to_lowercase();
    match value.as_str() {
        "all" | "active" | "new" | "shortlisted" | "applied" | "dismissed" | "filtered_out" => {
            Ok(value)
        }
        _ => Err(format!(
            "unknown status {raw:?}; expected all, active, new, shortlisted, applied, dismissed or filtered_out"
        )),
    }
}

// ------------------------------------------------------------------ inputs

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default)]
pub struct SearchJobsInput {
    /// Text matched against title, company and description.
    pub search: Option<String>,
    /// all | active | new | shortlisted | applied | dismissed | filtered_out (default active).
    pub status: Option<String>,
    pub min_score: Option<f32>,
    /// Minimum share (0..1) of requested skills found on the CV.
    pub min_coverage: Option<f32>,
    pub max_gaps: Option<i64>,
    pub sources: Option<Vec<String>>,
    /// Only jobs seen/posted within the last N days.
    pub days: Option<i64>,
    pub remote_only: Option<bool>,
    /// score | newest | oldest | score_asc | coverage.
    pub sort: Option<String>,
    /// 1..100, default 20.
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct JobIdInput {
    pub id: String,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct JobInput {
    pub title: String,
    pub company: String,
    pub url: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub remote: Option<bool>,
    #[serde(default)]
    pub salary: Option<String>,
    /// RFC3339 timestamp or YYYY-MM-DD date.
    #[serde(default)]
    pub posted_at: Option<String>,
    /// Stable id from the original source; derived from the URL when omitted.
    #[serde(default)]
    pub external_id: Option<String>,
    /// Where the posting was found (linkedin, gupy, a company domain).
    /// Inferred from the URL when the batch `origin` and this field are omitted.
    #[serde(default)]
    pub origin: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpsertJobsInput {
    pub jobs: Vec<JobInput>,
    /// Default origin for jobs that do not send their own (e.g. "linkedin").
    #[serde(default)]
    pub origin: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetJobStatusInput {
    pub id: String,
    pub status: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddNoteInput {
    pub id: String,
    pub note: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoveJobInput {
    pub id: String,
}

// ----------------------------------------------------------------- outputs

#[derive(Debug, Serialize, JsonSchema)]
pub struct JobCard {
    pub id: String,
    pub title: String,
    pub company: String,
    pub url: String,
    pub source: String,
    /// Where the posting was found when `source` is `agent`.
    pub origin: Option<String>,
    pub location: Option<String>,
    pub remote: Option<bool>,
    pub salary: Option<String>,
    pub score: f64,
    pub status: String,
    pub coverage: Option<f64>,
    pub stack: Option<f64>,
    pub matched_skills: Vec<String>,
    pub gap_skills: Vec<String>,
    pub posted_at: Option<String>,
    pub first_seen_at: String,
    pub filter_reason: Option<String>,
}

impl From<&Job> for JobCard {
    fn from(job: &Job) -> Self {
        let (coverage, stack, matched, gaps) = match job.match_data.as_ref() {
            Some(breakdown) => (
                Some(round2(breakdown.coverage)),
                Some(round2(breakdown.stack)),
                breakdown.matched_skills.clone(),
                breakdown.gap_skills.clone(),
            ),
            None => (None, None, Vec::new(), Vec::new()),
        };
        Self {
            id: job.id.clone(),
            title: job.title.clone(),
            company: job.company.clone(),
            url: job.url.clone(),
            source: job.source.clone(),
            origin: job.origin.clone(),
            location: job.location.clone(),
            remote: job.remote,
            salary: job.salary.clone(),
            score: round2(job.score),
            status: job.status.clone(),
            coverage,
            stack,
            matched_skills: matched,
            gap_skills: gaps,
            posted_at: job.posted_at.clone(),
            first_seen_at: job.first_seen_at.clone(),
            filter_reason: job.filter_reason.clone(),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchJobsOutput {
    pub total: i64,
    pub count: usize,
    pub offset: u32,
    pub next_offset: Option<u32>,
    pub jobs: Vec<JobCard>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProfileSummary {
    pub has_profile: bool,
    pub skills: Vec<String>,
    pub skill_count: usize,
    pub seniority: Option<String>,
    pub years_experience: Option<f32>,
    pub languages: Vec<String>,
    pub updated_at: Option<String>,
}

impl From<Option<Profile>> for ProfileSummary {
    fn from(profile: Option<Profile>) -> Self {
        match profile {
            Some(profile) => Self {
                has_profile: true,
                skill_count: profile.skills.len(),
                skills: profile.skills,
                seniority: profile.seniority,
                years_experience: profile.years_experience,
                languages: profile.languages,
                updated_at: profile.updated_at,
            },
            None => Self {
                has_profile: false,
                skills: Vec::new(),
                skill_count: 0,
                seniority: None,
                years_experience: None,
                languages: Vec::new(),
                updated_at: None,
            },
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SourceCount {
    pub source: String,
    pub jobs: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StatsOutput {
    pub total: i64,
    pub new: i64,
    pub filtered_out: i64,
    pub shortlisted: i64,
    pub applied: i64,
    pub dismissed: i64,
    pub avg_score: f64,
    pub best_score: f64,
    pub last_24h: i64,
    pub filtered_location: i64,
    pub filtered_remote: i64,
    pub filtered_keywords: i64,
    pub filtered_title: i64,
    pub filtered_score: i64,
    pub filtered_other: i64,
}

impl From<Stats> for StatsOutput {
    fn from(stats: Stats) -> Self {
        Self {
            total: stats.total,
            new: stats.new,
            filtered_out: stats.filtered_out,
            shortlisted: stats.shortlisted,
            applied: stats.applied,
            dismissed: stats.dismissed,
            avg_score: round2(stats.avg_score),
            best_score: round2(stats.best_score),
            last_24h: stats.last_24h,
            filtered_location: stats.filtered_location,
            filtered_remote: stats.filtered_remote,
            filtered_keywords: stats.filtered_keywords,
            filtered_title: stats.filtered_title,
            filtered_score: stats.filtered_score,
            filtered_other: stats.filtered_other,
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SourcesOutput {
    pub counts: Vec<SourceCount>,
    pub last_run: Option<RunSummary>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UpsertResultItem {
    pub index: usize,
    /// inserted | updated | duplicate | rejected
    pub status: String,
    pub id: Option<String>,
    pub score: Option<f64>,
    pub coverage: Option<f64>,
    pub gap_skills: Vec<String>,
    pub filtered: bool,
    pub filter_reasons: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UpsertJobsOutput {
    pub accepted: usize,
    pub inserted: usize,
    pub updated: usize,
    pub duplicates: usize,
    pub rejected: usize,
    /// Unique origins seen in this batch (linkedin, gupy, ...).
    pub origins: Vec<String>,
    pub results: Vec<UpsertResultItem>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SetJobStatusOutput {
    pub id: String,
    pub previous_status: String,
    pub status: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AddNoteOutput {
    pub id: String,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RemoveJobOutput {
    pub id: String,
    pub removed: bool,
}

// -------------------------------------------------------------- validation

fn clean_required(raw: &str, field: &str, max_chars: usize) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(format!("{field} is required"));
    }
    if value.chars().count() > max_chars {
        return Err(format!("{field} is too long (max {max_chars} characters)"));
    }
    if value.chars().any(|ch| ch.is_control()) {
        return Err(format!("{field} contains control characters"));
    }
    Ok(value.to_string())
}

fn clean_optional(
    raw: Option<String>,
    field: &str,
    max_chars: usize,
) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let value = raw.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.chars().count() > max_chars {
        return Err(format!("{field} is too long (max {max_chars} characters)"));
    }
    Ok(Some(value.to_string()))
}

fn normalize_posted_at(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let value = raw.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(value) {
        return Ok(Some(parsed.with_timezone(&Utc).to_rfc3339()));
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(Some(format!("{date}T00:00:00+00:00")));
    }
    Err(format!(
        "posted_at must be RFC3339 or YYYY-MM-DD, got {value:?}"
    ))
}

fn validate_job_input(
    input: JobInput,
    default_origin: Option<&str>,
) -> Result<NormalizedJob, String> {
    let title = clean_required(&input.title, "title", 300)?;
    let company = clean_required(&input.company, "company", 200)?;
    if input.url.chars().count() > 2000 {
        return Err("url is too long (max 2000 characters)".into());
    }
    let url = validate_job_url(&input.url).map_err(err_string)?;
    let location = clean_optional(input.location, "location", 300)?;
    let salary = clean_optional(input.salary, "salary", 120)?;
    let description = clean_optional(input.description, "description", 200_000)?;
    let posted_at = normalize_posted_at(input.posted_at)?;
    let external_id =
        clean_optional(input.external_id, "external_id", 500)?.unwrap_or_else(|| url.clone());
    let origin = clean_optional(input.origin, "origin", 80)?
        .or_else(|| default_origin.map(str::to_string))
        .or_else(|| crate::url_guard::infer_origin(&url));
    Ok(NormalizedJob {
        source: "agent".into(),
        external_id,
        company,
        title,
        location,
        remote: input.remote,
        salary,
        url,
        description,
        posted_at,
        collected_from: origin,
    })
}

// -------------------------------------------------------------------- tool

pub(super) fn upsert_jobs(
    db: &Db,
    settings: &Settings,
    input: UpsertJobsInput,
    agent: Option<&str>,
    audit: impl Fn(&str, &str, serde_json::Value),
) -> Result<UpsertJobsOutput, String> {
    let max_batch = settings.mcp.max_upsert.clamp(1, MAX_BATCH_LIMIT) as usize;
    if input.jobs.is_empty() {
        return Err("jobs must contain at least one item".into());
    }
    if input.jobs.len() > max_batch {
        return Err(format!(
            "too many jobs in one call ({}); the configured limit is {max_batch}",
            input.jobs.len()
        ));
    }
    let default_origin = clean_optional(input.origin, "origin", 120)?;
    let profile = db.get_profile().map_err(err_string)?;

    let mut results = Vec::with_capacity(input.jobs.len());
    let mut origins: BTreeSet<String> = BTreeSet::new();
    let mut inserted = 0usize;
    let mut updated = 0usize;
    let mut duplicates = 0usize;
    let mut rejected = 0usize;

    for (index, raw) in input.jobs.into_iter().enumerate() {
        let normalized = match validate_job_input(raw, default_origin.as_deref()) {
            Ok(job) => job,
            Err(error) => {
                rejected += 1;
                results.push(UpsertResultItem {
                    index,
                    status: "rejected".into(),
                    id: None,
                    score: None,
                    coverage: None,
                    gap_skills: Vec::new(),
                    filtered: false,
                    filter_reasons: Vec::new(),
                    error: Some(error),
                });
                continue;
            }
        };
        if let Some(origin) = normalized.collected_from.clone() {
            origins.insert(origin);
        }

        match worker::ingest_job(db, normalized, profile.as_ref(), settings) {
            Ok(IngestOutcome::Inserted(job)) => {
                if let Some(agent) = agent {
                    let _ = db.set_job_agent_if_missing(&job.id, agent);
                }
                inserted += 1;
                results.push(item_from_job(index, "inserted", &job));
            }
            Ok(IngestOutcome::Updated(job)) => {
                if let Some(agent) = agent {
                    let _ = db.set_job_agent_if_missing(&job.id, agent);
                }
                updated += 1;
                results.push(item_from_job(index, "updated", &job));
            }
            Ok(IngestOutcome::Duplicate { id }) => {
                if let (Some(id), Some(agent)) = (id.as_deref(), agent) {
                    let _ = db.set_job_agent_if_missing(id, agent);
                }
                duplicates += 1;
                results.push(item_from_duplicate(index, id.as_deref(), db));
            }
            Err(error) => {
                rejected += 1;
                results.push(UpsertResultItem {
                    index,
                    status: "rejected".into(),
                    id: None,
                    score: None,
                    coverage: None,
                    gap_skills: Vec::new(),
                    filtered: false,
                    filter_reasons: Vec::new(),
                    error: Some(error.to_string()),
                });
            }
        }
    }

    let summary = UpsertJobsOutput {
        accepted: inserted + updated + duplicates,
        inserted,
        updated,
        duplicates,
        rejected,
        origins: origins.into_iter().collect(),
        results,
    };
    let level = if summary.rejected > 0 { "warn" } else { "ok" };
    let origin_label = if summary.origins.is_empty() {
        "unknown".to_string()
    } else {
        summary.origins.join(", ")
    };
    audit(
        level,
        &format!(
            "upsert_jobs ({origin_label}): {} inserted, {} updated, {} duplicate, {} rejected",
            summary.inserted, summary.updated, summary.duplicates, summary.rejected
        ),
        json!({
            "origins": &summary.origins,
            "inserted": summary.inserted,
            "updated": summary.updated,
            "duplicates": summary.duplicates,
            "rejected": summary.rejected,
        }),
    );
    Ok(summary)
}

fn item_from_job(index: usize, status: &str, job: &Job) -> UpsertResultItem {
    let (coverage, gaps) = match job.match_data.as_ref() {
        Some(breakdown) => (
            Some(round2(breakdown.coverage)),
            breakdown.gap_skills.clone(),
        ),
        None => (None, Vec::new()),
    };
    UpsertResultItem {
        index,
        status: status.into(),
        id: Some(job.id.clone()),
        score: Some(round2(job.score)),
        coverage,
        gap_skills: gaps,
        filtered: job.status == "filtered_out",
        filter_reasons: job.filter_reasons.clone(),
        error: None,
    }
}

fn item_from_duplicate(index: usize, id: Option<&str>, db: &Db) -> UpsertResultItem {
    let existing = id.and_then(|id| db.get_job(id).ok().flatten());
    let Some(job) = existing else {
        return UpsertResultItem {
            index,
            status: "duplicate".into(),
            id: id.map(str::to_string),
            score: None,
            coverage: None,
            gap_skills: Vec::new(),
            filtered: false,
            filter_reasons: Vec::new(),
            error: None,
        };
    };
    let (coverage, gaps) = match job.match_data.as_ref() {
        Some(breakdown) => (
            Some(round2(breakdown.coverage)),
            breakdown.gap_skills.clone(),
        ),
        None => (None, Vec::new()),
    };
    UpsertResultItem {
        index,
        status: "duplicate".into(),
        id: Some(job.id),
        score: Some(round2(job.score)),
        coverage,
        gap_skills: gaps,
        filtered: job.status == "filtered_out",
        filter_reasons: job.filter_reasons,
        error: None,
    }
}
