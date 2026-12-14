use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Settings {
    pub sources: Sources,
    pub schedule: Schedule,
    pub filters: Filters,
    pub search: Search,
    pub scoring: Scoring,
    pub notifications: Notifications,
    pub system: SystemSettings,
    pub mcp: McpSettings,
}

/// Local MCP server access for external agents (`project-apply mcp`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct McpSettings {
    /// Master switch for the stdio MCP server. Off by default.
    pub enabled: bool,
    /// Allow write tools (job ingestion, statuses, notes). Reads stay available when false.
    pub allow_writes: bool,
    /// Maximum number of jobs accepted in one `upsert_jobs` call.
    pub max_upsert: u32,
    /// Show a toast + play the notification sound when agents insert jobs.
    pub notify: bool,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            allow_writes: true,
            max_upsert: 50,
            notify: true,
        }
    }
}

/// Boolean discovery through SerpAPI, restricted to ATS domains whose
/// job pages publish `schema.org/JobPosting` structured data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    pub enabled: bool,
    /// Include discovery in scheduled worker cycles.
    pub run_with_worker: bool,
    /// One term list, translated per source (see `worker::terms`).
    pub terms: Vec<String>,
    /// Locations OR-ed into every generated query.
    pub locations: Vec<String>,
    /// ATS domains that get their own generated query.
    pub query_domains: Vec<String>,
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
            terms: vec![
                "developer".into(),
                "software engineer".into(),
                "fullstack".into(),
                "backend".into(),
                "frontend".into(),
            ],
            locations: vec!["brazil".into(), "latam".into(), "remote".into()],
            query_domains: vec![
                "jobs.lever.co".into(),
                "apply.workable.com".into(),
                "jobs.smartrecruiters.com".into(),
            ],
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

/// Desktop notifications for new roles above a threshold.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    pub enabled: bool,
    pub min_score: f32,
    /// 0 disables the coverage gate. Percentage (0..100).
    pub min_coverage_pct: f32,
    /// Maximum notifications per calendar day. 0 disables the cap.
    pub max_per_day: u32,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            enabled: false,
            min_score: 7.0,
            min_coverage_pct: 0.0,
            max_per_day: 6,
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
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
            stack_curve: 0.7,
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
    pub ashby_enabled: bool,
    /// Greenhouse board tokens, e.g. "gitlab"
    pub greenhouse: Vec<String>,
    pub greenhouse_enabled: bool,
    /// Lever board slugs, e.g. "supermove" -> https://jobs.lever.co/supermove
    pub lever: Vec<String>,
    pub lever_enabled: bool,
    /// Workable account slugs, e.g. "huggingface"
    pub workable: Vec<String>,
    pub workable_enabled: bool,
    pub remoteok: bool,
    /// Keyless remote-job feeds.
    pub remotive: bool,
    pub weworkremotely: bool,
    pub jobicy: bool,
    /// Search-driven sources (terms are translated per source).
    pub gupy: bool,
    pub wellfound: bool,
    pub programathor: bool,
    pub himalayas: bool,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            ashby: vec![
                "linear".into(),
                "supabase".into(),
                "nubank".into(),
                "thoughtworks".into(),
            ],
            ashby_enabled: true,
            greenhouse: vec![
                "gitlab".into(),
                "quintoandar".into(),
                "ebanx".into(),
                "vtex".into(),
            ],
            greenhouse_enabled: true,
            lever: vec![
                "jobgether".into(),
                "ciandt".into(),
                "toptal".into(),
                "neon".into(),
            ],
            lever_enabled: true,
            workable: vec!["huggingface".into(), "1password".into()],
            workable_enabled: true,
            remoteok: true,
            remotive: true,
            weworkremotely: true,
            jobicy: true,
            gupy: true,
            wellfound: true,
            programathor: true,
            himalayas: true,
        }
    }
}

impl Sources {
    /// Adds one board to the matching ATS list. Returns true when it was new.
    /// Slugs are compared case-insensitively because Lever preserves casing.
    pub fn add_board(&mut self, source: &str, slug: &str) -> bool {
        let slug = slug.trim();
        if !valid_board_slug(slug) {
            return false;
        }
        let list = match source {
            "ashby" => &mut self.ashby,
            "greenhouse" => &mut self.greenhouse,
            "lever" => &mut self.lever,
            "workable" => &mut self.workable,
            _ => return false,
        };
        if list.iter().any(|entry| entry.eq_ignore_ascii_case(slug)) {
            return false;
        }
        list.push(slug.to_string());
        true
    }
}

/// Board slugs are interpolated into provider URLs, so never allow path,
/// query, fragment, percent encoding or whitespace injection.
pub fn valid_board_slug(slug: &str) -> bool {
    let slug = slug.trim();
    if slug.is_empty() || slug.len() > 120 || slug == "." || slug == ".." {
        return false;
    }
    let mut chars = slug.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
            min_score: 5.0,
            title_blocked: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Sources;

    #[test]
    fn add_board_dedupes_case_insensitively_and_checks_the_source() {
        let mut sources = Sources::default();
        let ashby = sources.ashby.len();
        let lever = sources.lever.len();

        assert!(sources.add_board("ashby", "Example"));
        assert!(!sources.add_board("ashby", "example"));
        assert_eq!(sources.ashby.len(), ashby + 1);

        assert!(sources.add_board("lever", "Ubiminds"));
        assert!(!sources.add_board("lever", "ubiminds"));
        assert_eq!(sources.lever.len(), lever + 1);

        assert!(!sources.add_board("lever", "  "));
        assert!(!sources.add_board("unknown", "example"));
    }

    #[test]
    fn board_slugs_reject_url_injection() {
        for slug in ["1password", "Ubiminds", "data-visior_jobs", "a.b"] {
            assert!(super::valid_board_slug(slug), "{slug}");
        }
        for slug in [
            "",
            " ",
            ".",
            "..",
            "../etc/passwd",
            "foo/bar",
            "foo?x=1",
            "foo#bar",
            "foo%2e%2e",
            "foo bar",
            "-leading",
        ] {
            assert!(!super::valid_board_slug(slug), "{slug}");
        }
    }
}
