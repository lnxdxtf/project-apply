use std::collections::HashSet;

use chrono::{DateTime, Utc};

use crate::models::{NormalizedJob, ScoreBreakdown};
use crate::profile::Profile;
use crate::settings::{Filters, Scoring};
use crate::text::{contains_phrase, contains_phrase_in, truncate};

pub fn is_remote(job: &NormalizedJob) -> bool {
    if job.remote == Some(true) {
        return true;
    }
    let haystack = format!(
        "{} {}",
        job.location.clone().unwrap_or_default(),
        job.description.clone().unwrap_or_default()
    );
    [
        "remote",
        "remoto",
        "remota",
        "anywhere",
        "work from home",
        "home office",
        "distributed",
    ]
    .iter()
    .any(|needle| contains_phrase(&haystack, needle))
}

/// Every saved rule that rejects the job, in evaluation order.
pub fn apply_filters(
    job: &NormalizedJob,
    filters: &Filters,
    search_terms: &[String],
) -> Vec<String> {
    let mut reasons: Vec<String> = Vec::new();

    if filters.remote_only && !is_remote(job) {
        reasons.push("remote only (on-site or hybrid role)".into());
    }

    for blocked in &filters.title_blocked {
        if contains_phrase(&job.title, blocked) {
            reasons.push(format!("blocked title: {blocked}"));
        }
    }

    let description = job.description.clone().unwrap_or_default();
    let body = truncate(&description, 20_000);

    if !search_terms.is_empty() {
        let variants = crate::worker::terms::for_filter(search_terms);
        if !variants.is_empty()
            && !variants
                .iter()
                .any(|term| contains_phrase(&body, term) || contains_phrase(&job.title, term))
        {
            reasons.push("outside search terms".into());
        }
    }

    for blocked in &filters.keywords_blocked {
        if contains_phrase(&body, blocked) || contains_phrase(&job.title, blocked) {
            reasons.push(format!("blocked keyword: {blocked}"));
        }
    }

    if !filters.keywords_required.is_empty()
        && !filters
            .keywords_required
            .iter()
            .any(|kw| contains_phrase(&body, kw) || contains_phrase(&job.title, kw))
    {
        reasons.push(format!(
            "missing a required keyword: {}",
            filters.keywords_required.join(", ")
        ));
    }

    if !filters.locations_allowed.is_empty() {
        let location = job
            .location
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "no location listed".to_string());
        if !filters
            .locations_allowed
            .iter()
            .any(|loc| contains_phrase(&location, loc) || contains_phrase(&job.title, loc))
        {
            reasons.push(format!("location not in the allowed list ({location})"));
        }
    }

    reasons
}

// ------------------------------------------------------------------- cargos

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Presales,
    Engineering,
    Frontend,
    Backend,
    Fullstack,
    Mobile,
    Web3,
    Devops,
    Data,
    Ai,
    Security,
    Qa,
    Design,
    Product,
    Sales,
    Marketing,
    Support,
    Finance,
    Legal,
    Recruiting,
}

impl Family {
    fn is_tech(self) -> bool {
        matches!(
            self,
            Family::Engineering
                | Family::Frontend
                | Family::Backend
                | Family::Fullstack
                | Family::Mobile
                | Family::Web3
                | Family::Devops
                | Family::Data
                | Family::Ai
                | Family::Security
                | Family::Qa
        )
    }

    fn label(self) -> &'static str {
        match self {
            Family::Engineering => "engineering",
            Family::Frontend => "frontend",
            Family::Backend => "backend",
            Family::Fullstack => "fullstack",
            Family::Mobile => "mobile",
            Family::Web3 => "web3",
            Family::Devops => "devops/infra",
            Family::Data => "data",
            Family::Ai => "AI/ML",
            Family::Security => "security",
            Family::Qa => "QA",
            Family::Design => "design",
            Family::Product => "product",
            Family::Sales => "sales",
            Family::Marketing => "marketing",
            Family::Support => "support",
            Family::Finance => "finance",
            Family::Legal => "legal",
            Family::Recruiting => "recruiting",
            Family::Presales => "pre-sales",
        }
    }
}

/// Ordered: specific families are checked before the generic "engineer" bucket.
const FAMILY_KEYWORDS: &[(&[&str], Family)] = &[
    (
        &[
            "solutions architect",
            "solution architect",
            "solutions engineer",
            "solution engineer",
            "sales engineer",
            "pre-sales",
            "presales",
            "technical account",
            "customer engineer",
        ],
        Family::Presales,
    ),
    (
        &["full stack", "fullstack", "full-stack"],
        Family::Fullstack,
    ),
    (
        &[
            "frontend",
            "front-end",
            "front end",
            "ui engineer",
            "ui developer",
        ],
        Family::Frontend,
    ),
    (
        &[
            "backend",
            "back-end",
            "back end",
            "api engineer",
            "server engineer",
        ],
        Family::Backend,
    ),
    (
        &[
            "mobile engineer",
            "mobile developer",
            "android",
            "ios engineer",
            "flutter",
            "react native",
        ],
        Family::Mobile,
    ),
    (
        &[
            "blockchain",
            "web3",
            "smart contract",
            "solidity",
            "defi",
            "crypto engineer",
        ],
        Family::Web3,
    ),
    (
        &[
            "devops",
            "sre",
            "site reliability",
            "infrastructure engineer",
            "platform engineer",
            "cloud engineer",
        ],
        Family::Devops,
    ),
    (
        &[
            "machine learning",
            "ml engineer",
            "ai engineer",
            "llm",
            "nlp engineer",
            "research engineer",
            "applied ai",
        ],
        Family::Ai,
    ),
    (
        &[
            "data engineer",
            "data scientist",
            "analytics engineer",
            "data analyst",
            "database administrator",
        ],
        Family::Data,
    ),
    (
        &[
            "security engineer",
            "appsec",
            "infosec",
            "pentest",
            "security analyst",
        ],
        Family::Security,
    ),
    (
        &[
            "qa engineer",
            "quality assurance",
            "test engineer",
            "sdet",
            "automation engineer",
        ],
        Family::Qa,
    ),
    (
        &["designer", "ux", "ui/ux", "product design"],
        Family::Design,
    ),
    (
        &["product manager", "product owner", "product lead"],
        Family::Product,
    ),
    (
        &["recruiter", "talent", "people operations", "sourcer"],
        Family::Recruiting,
    ),
    (
        &[
            "sales",
            "account executive",
            "business development",
            "partnership",
            "revenue",
        ],
        Family::Sales,
    ),
    (
        &[
            "marketing",
            "growth",
            "content",
            "seo",
            "brand",
            "community manager",
        ],
        Family::Marketing,
    ),
    (
        &[
            "customer success",
            "support engineer",
            "support specialist",
            "success manager",
        ],
        Family::Support,
    ),
    (
        &["finance", "accountant", "billing", "payroll", "controller"],
        Family::Finance,
    ),
    (
        &["legal", "counsel", "attorney", "compliance"],
        Family::Legal,
    ),
    (
        &[
            "engineer",
            "developer",
            "programmer",
            "software",
            "architect",
            "tech lead",
        ],
        Family::Engineering,
    ),
];

fn detect_family(title: &str) -> Option<Family> {
    FAMILY_KEYWORDS
        .iter()
        .find(|(needles, _)| needles.iter().any(|needle| contains_phrase(title, needle)))
        .map(|(_, family)| *family)
}

/// Which job families a CV is a good fit for, inferred from its text and skills.
fn profile_families(profile: &Profile) -> Vec<Family> {
    let mut text = profile.raw_text.clone();
    text.push(' ');
    text.push_str(&profile.skills.join(" "));
    FAMILY_KEYWORDS
        .iter()
        .filter(|(needles, _)| needles.iter().any(|needle| contains_phrase(&text, needle)))
        .map(|(_, family)| *family)
        .collect()
}

fn role_score(profile: &Profile, job: &NormalizedJob) -> (f32, Option<Family>) {
    let Some(family) = detect_family(&job.title) else {
        return (0.6, None);
    };
    let families = profile_families(profile);
    let has_tech = families.iter().any(|f| f.is_tech());

    let score = if family.is_tech() {
        let direct = families.contains(&family);
        let fullstack_bridge = family == Family::Fullstack
            && (families.contains(&Family::Frontend) || families.contains(&Family::Backend));
        let generic_engineering = family == Family::Engineering && has_tech;
        if direct || fullstack_bridge || generic_engineering {
            2.5
        } else {
            // Unknown skill family should not tank a tech role for a generic CV.
            1.8
        }
    } else if families.contains(&family) {
        2.5
    } else {
        0.5
    };

    (score, Some(family))
}

fn seniority_rank(label: &str) -> Option<i32> {
    let lower = label.to_lowercase();
    if lower.contains("principal") {
        Some(5)
    } else if lower.contains("staff") || lower.contains("lead") || lower.contains("head") {
        Some(4)
    } else if lower.contains("senior") || lower.contains("sênior") || lower.contains(" sr") {
        Some(3)
    } else if lower.contains("mid") || lower.contains("pleno") {
        Some(2)
    } else if lower.contains("junior") || lower.contains("júnior") || lower.contains("jr") {
        Some(1)
    } else {
        None
    }
}

const SENIORITY_KEYWORDS: &[(&str, i32)] = &[
    ("principal", 5),
    ("staff", 4),
    ("tech lead", 4),
    ("lead", 4),
    ("senior", 3),
    ("sênior", 3),
    ("mid-level", 2),
    ("mid level", 2),
    ("pleno", 2),
    ("junior", 1),
    ("júnior", 1),
    ("intern", 1),
    ("estagiário", 1),
];

/// "Senior / Staff Engineer" accepts a senior candidate, so use the lowest level
/// mentioned in the title as the requirement.
fn seniority_from_text(text: &str) -> Option<i32> {
    SENIORITY_KEYWORDS
        .iter()
        .filter(|(needle, _)| contains_phrase(text, needle))
        .map(|(_, rank)| *rank)
        .min()
}

fn job_seniority(job: &NormalizedJob) -> Option<i32> {
    if let Some(rank) = seniority_from_text(&job.title) {
        return Some(rank);
    }
    let head = truncate(job.description.as_deref().unwrap_or_default(), 2500);
    for needle in [
        "senior engineer",
        "staff engineer",
        "principal engineer",
        "junior engineer",
    ] {
        if contains_phrase(&head, needle) {
            return seniority_from_text(needle);
        }
    }
    None
}

fn recency_score(posted_at: Option<&str>) -> f32 {
    let Some(raw) = posted_at else {
        return 0.4;
    };
    let Ok(parsed) = DateTime::parse_from_rfc3339(raw) else {
        return 0.4;
    };
    let days = (Utc::now() - parsed.with_timezone(&Utc)).num_days();
    match days {
        d if d <= 3 => 1.0,
        d if d <= 7 => 0.85,
        d if d <= 14 => 0.65,
        d if d <= 30 => 0.45,
        _ => 0.25,
    }
}

/// Skills worth matching: drops 1-letter typos and short fragments that are just
/// prefixes of a longer skill in the same CV (e.g. "Re"/"Rus" for "React"/"Rust").
fn usable_skills(profile: &Profile) -> Vec<String> {
    let all = &profile.skills;
    all.iter()
        .filter(|skill| {
            let name = skill.trim();
            let len = name.chars().count();
            if len < 2 {
                return false;
            }
            if len >= 4 {
                return true;
            }
            let lower = name.to_lowercase();
            !all.iter().any(|other| {
                let other = other.trim();
                other.len() > name.len() && other.to_lowercase().starts_with(&lower)
            })
        })
        .cloned()
        .collect()
}

pub fn score_job(
    profile: Option<&Profile>,
    job: &NormalizedJob,
    scoring: &Scoring,
) -> ScoreBreakdown {
    let mut out = ScoreBreakdown::default();
    out.recency = recency_score(job.posted_at.as_deref());
    out.remote = if is_remote(job) { 1.0 } else { 0.35 };

    let Some(profile) = profile.filter(|p| !p.skills.is_empty()) else {
        out.no_profile = true;
        out.seniority = 0.7;
        out.total = 5.0;
        out.reasons
            .push("sem perfil: pontuação neutra (importe seu CV)".into());
        return out;
    };

    let cv_skills = usable_skills(profile);
    let description = truncate(job.description.as_deref().unwrap_or_default(), 30_000);
    let lower_title = job.title.to_lowercase();
    let lower_body = description.to_lowercase();
    let lower_all = format!("{lower_title} {lower_body}");

    let mut matched: Vec<String> = Vec::new();
    let mut other: Vec<String> = Vec::new();
    for skill in &cv_skills {
        if contains_phrase_in(&lower_all, skill) {
            matched.push(skill.clone());
        } else {
            other.push(skill.clone());
        }
    }
    let title_matched = cv_skills
        .iter()
        .filter(|skill| contains_phrase_in(&lower_title, skill))
        .count();
    let cv_total = cv_skills.len().max(1);
    let coverage = matched.len() as f32 / cv_total as f32;
    let title_bonus = if title_matched > 0 { 1.0 } else { 0.0 };
    let mut stack = coverage * (0.85 + 0.15 * title_bonus);

    // Deal-breakers: an avoided stack that the CV does not have sinks the score.
    if !scoring.avoid_stacks.is_empty() {
        let owned: HashSet<String> = cv_skills
            .iter()
            .map(|skill| skill.trim().to_lowercase())
            .collect();
        let avoided: Vec<String> = scoring
            .avoid_stacks
            .iter()
            .map(|skill| skill.trim().to_lowercase())
            .filter(|skill| !skill.is_empty())
            .collect();
        let owns = avoided.iter().any(|skill| owned.contains(skill));
        if !owns {
            if avoided
                .iter()
                .any(|skill| contains_phrase(&job.title, skill))
            {
                stack = 0.0;
            } else if avoided
                .iter()
                .any(|skill| contains_phrase(&description, skill))
            {
                stack *= 0.7;
            }
        }
    }

    let role_skills = crate::profile::job_skills(&description);
    let gap_skills: Vec<String> = role_skills
        .iter()
        .filter(|skill| !contains_phrase(&profile.raw_text, skill))
        .cloned()
        .collect();
    out.coverage = coverage;
    out.gap_skills = gap_skills;
    out.role_skills = role_skills;
    out.matched_skills = matched.clone();
    out.missing_skills = other.iter().take(15).cloned().collect();

    let (role, family) = role_score(profile, job);
    out.title = role;

    let job_rank = job_seniority(job);
    let profile_rank = profile.seniority.as_deref().and_then(seniority_rank);
    out.seniority = match (job_rank, profile_rank) {
        (Some(a), Some(b)) => match (a - b).abs() {
            0 => 1.5,
            1 => 1.0,
            2 => 0.4,
            _ => 0.0,
        },
        (None, _) if scoring.unleveled_mid => 1.0,
        _ => 0.7,
    };

    // fit = weighted alignment of role/seniority/remote/recency, 0..1.
    let w_role = scoring.weight_role.max(0.0);
    let w_seniority = scoring.weight_seniority.max(0.0);
    let w_remote = scoring.weight_remote.max(0.0);
    let w_recency = scoring.weight_recency.max(0.0);
    let weight_sum = w_role + w_seniority + w_remote + w_recency;
    let fit = if weight_sum <= 0.0 {
        0.0
    } else {
        (w_role * (role / 2.5)
            + w_seniority * (out.seniority / 1.5)
            + w_remote * out.remote
            + w_recency * out.recency)
            / weight_sum
    };

    let curve = scoring.stack_curve.clamp(0.5, 1.2);
    out.fit = fit.clamp(0.0, 1.0);
    out.stack = stack.clamp(0.0, 1.0);
    out.total = (10.0 * out.fit * out.stack.powf(curve)).clamp(0.0, 10.0);
    out.total = (out.total * 10.0).round() / 10.0;

    if !matched.is_empty() {
        out.reasons.push(format!(
            "{} CV skill(s) mentioned: {}",
            matched.len(),
            matched
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    } else {
        out.reasons.push("no profile skill mentioned".into());
    }
    match family {
        Some(f) if f.is_tech() => out.reasons.push(format!("role match ({})", f.label())),
        Some(f) => out
            .reasons
            .push(format!("role outside your area ({})", f.label())),
        None => out.reasons.push("role not identified".into()),
    }
    if out.seniority >= 1.4 {
        out.reasons.push("seniority aligned".into());
    }
    if out.remote >= 1.0 {
        out.reasons.push("remote role".into());
    }
    if out.recency >= 0.85 {
        out.reasons.push("posted recently".into());
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> NormalizedJob {
        NormalizedJob {
            source: "test".into(),
            external_id: "1".into(),
            company: "Acme".into(),
            title: "Senior Frontend Engineer (Vue)".into(),
            location: Some("Remote".into()),
            remote: Some(true),
            salary: None,
            url: "https://example.com".into(),
            description: Some("We use Vue, TypeScript, Rust and Tauri. Remote anywhere.".into()),
            posted_at: Some(Utc::now().to_rfc3339()),
            collected_from: None,
        }
    }

    fn profile() -> Profile {
        Profile {
            skills: vec![
                "Vue".into(),
                "TypeScript".into(),
                "Rust".into(),
                "Tauri".into(),
            ],
            seniority: Some("senior".into()),
            ..Default::default()
        }
    }

    #[test]
    fn search_terms_filter_every_source() {
        let j = job();
        let filters = Filters::default();
        let rejected = apply_filters(&j, &filters, &["sales".into()]);
        assert!(
            rejected
                .iter()
                .any(|reason| reason == "outside search terms"),
            "{rejected:?}"
        );
        let accepted = apply_filters(&j, &filters, &["vue".into()]);
        assert!(
            !accepted
                .iter()
                .any(|reason| reason == "outside search terms"),
            "{accepted:?}"
        );
    }

    #[test]
    fn neutral_without_profile() {
        let s = score_job(None, &job(), &Scoring::default());
        assert_eq!(s.total, 5.0);
        assert!(s.no_profile);
    }

    #[test]
    fn strong_match_scores_high() {
        let s = score_job(Some(&profile()), &job(), &Scoring::default());
        assert!(s.total >= 8.5, "total={} {:?}", s.total, s);
    }

    #[test]
    fn role_skills_report_gaps_and_coverage() {
        let mut filtered = job();
        filtered.description =
            Some("Requirements\n- Vue\n- Rust\n- Go\nResponsibilities\nBuild things".into());
        let mut partial = profile();
        partial.skills = vec!["Vue".into(), "TypeScript".into()];
        let s = score_job(Some(&partial), &filtered, &Scoring::default());
        assert_eq!(s.coverage, 0.5, "{s:?}");
        assert!(
            s.gap_skills.contains(&"Rust".to_string()),
            "{:?}",
            s.gap_skills
        );
        assert!(
            s.gap_skills.contains(&"Go".to_string()),
            "{:?}",
            s.gap_skills
        );
        assert!(s.missing_skills.contains(&"TypeScript".to_string()));
    }

    #[test]
    fn stack_coverage_drives_the_score() {
        let mut j = job();
        j.title = "Software Engineer".into();
        j.description = Some("Vue. Remote.".into());
        let s = score_job(Some(&profile()), &j, &Scoring::default());
        assert!(
            s.total < 4.0,
            "total={} stack={} fit={}",
            s.total,
            s.stack,
            s.fit
        );
        assert!(s.coverage < 0.35, "coverage={}", s.coverage);
    }

    #[test]
    fn wrong_stack_title_tanks_the_score() {
        let mut j = job();
        j.title = "PHP / Laravel Developer".into();
        j.description = Some("PHP, Laravel, MySQL. Remote.".into());
        let s = score_job(Some(&profile()), &j, &Scoring::default());
        assert!(s.total < 3.0, "total={} stack={}", s.total, s.stack);
    }

    #[test]
    fn avoid_list_zeroes_the_stack() {
        let mut j = job();
        j.title = "PHP / Laravel Developer".into();
        j.description = Some("PHP, Laravel, MySQL. Remote.".into());
        let mut scoring = Scoring::default();
        scoring.avoid_stacks = vec!["PHP".into()];
        let s = score_job(Some(&profile()), &j, &scoring);
        assert_eq!(s.stack, 0.0);
        assert_eq!(s.total, 0.0);
    }

    #[test]
    fn unleveled_roles_can_stay_neutral() {
        let mut j = job();
        j.title = "Software Engineer".into();
        let mut scoring = Scoring::default();
        scoring.unleveled_mid = false;
        let s = score_job(Some(&profile()), &j, &scoring);
        assert!(
            (s.seniority - 0.7).abs() < 0.01,
            "seniority={}",
            s.seniority
        );
    }

    #[test]
    fn off_area_job_scores_low() {
        let mut j = job();
        j.title = "Account Executive, Mid-Market".into();
        j.description = Some("Sell our product. Quota carrying role.".into());
        let s = score_job(Some(&profile()), &j, &Scoring::default());
        assert!(s.total < 4.0, "total={} {:?}", s.total, s);
    }

    #[test]
    fn senior_slash_staff_accepts_senior() {
        let mut j = job();
        j.title = "Senior / Staff Fullstack Engineer".into();
        let s = score_job(Some(&profile()), &j, &Scoring::default());
        assert!(s.seniority >= 1.4, "seniority={} {:?}", s.seniority, s);
    }

    #[test]
    fn remote_filter_rejects_onsite() {
        let mut j = job();
        j.remote = Some(false);
        j.location = Some("Berlin, Germany".into());
        j.description = Some("On-site role".into());
        let filters = Filters {
            remote_only: true,
            ..Default::default()
        };
        assert!(!apply_filters(&j, &filters, &[]).is_empty());
    }
}
