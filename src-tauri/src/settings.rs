use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sources: Sources,
    pub schedule: Schedule,
    pub filters: Filters,
    pub search: Search,
}

/// Boolean discovery through DuckDuckGo, restricted to ATS domains whose job
/// pages publish `schema.org/JobPosting` structured data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    pub enabled: bool,
    /// Include discovery in scheduled worker cycles.
    pub run_with_worker: bool,
    pub queries: Vec<String>,
    pub domains: Vec<String>,
    pub max_pages_per_cycle: u32,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            enabled: true,
            run_with_worker: false,
            queries: vec![
                r#"site:jobs.lever.co ("brazil" OR "latam" OR "remote")"#.into(),
                r#"site:apply.workable.com ("brazil" OR "latam" OR "remote")"#.into(),
                r#"site:jobs.smartrecruiters.com ("brazil" OR "remote")"#.into(),
            ],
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
    pub remoteok: bool,
    /// Search terms used against the public Gupy portal (Brazil's largest ATS).
    /// Empty disables the source.
    pub gupy_terms: Vec<String>,
    pub programathor: bool,
    pub himalayas: bool,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            ashby: vec!["linear".into(), "ramp".into()],
            greenhouse: vec!["gitlab".into(), "coinbase".into()],
            remoteok: true,
            gupy_terms: vec![
                "desenvolvedor".into(),
                "engenheiro de software".into(),
                "backend".into(),
                "frontend".into(),
                "full stack".into(),
                "dados".into(),
            ],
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
