use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::text::contains_phrase;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Profile {
    pub source_filename: Option<String>,
    pub full_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub links: Vec<String>,
    pub skills: Vec<String>,
    pub seniority: Option<String>,
    pub years_experience: Option<f32>,
    pub languages: Vec<String>,
    pub raw_text: String,
    pub updated_at: Option<String>,
}

const SKILL_HEADINGS: &[&str] = &[
    "skills",
    "technical skills",
    "core skills",
    "core competencies",
    "competencies",
    "habilidades",
    "competencias",
    "competências",
    "tecnologias",
    "stack",
    "technologies",
    "tools",
];

const JOB_SKILL_HEADINGS: &[&str] = &[
    "requirements",
    "qualifications",
    "skills",
    "must have",
    "nice to have",
    "what you'll need",
    "what we're looking for",
    "about you",
    "requisitos",
    "qualificações",
    "qualificacoes",
    "habilidades",
    "competencias",
    "competências",
    "necessário",
    "necessario",
    "desejável",
    "desejavel",
    "o que buscamos",
];

const SECTION_STOP_HEADINGS: &[&str] = &[
    "responsibilities",
    "benefits",
    "about us",
    "about the role",
    "experience",
    "education",
    "projects",
    "languages",
    "certifications",
    "summary",
    "responsabilidades",
    "benefícios",
    "beneficios",
    "sobre",
    "experiência",
    "experiencia",
    "educação",
    "educacao",
    "projetos",
    "idiomas",
    "certificações",
    "certificacoes",
    "resumo",
];

fn heading_key(line: &str) -> Option<String> {
    let mut value = line.trim().trim_start_matches(['#', '*', '-']).trim();
    if value.len() > 60 {
        return None;
    }
    value = value.trim_end_matches([':', '.']).trim();
    let key = value
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!key.is_empty()).then_some(key)
}

fn is_heading(key: &str, headings: &[&str]) -> bool {
    headings
        .iter()
        .any(|heading| key == *heading || key.starts_with(&format!("{heading} ")))
}

fn split_items(line: &str) -> Vec<String> {
    let cleaned = line
        .trim()
        .trim_start_matches(['-', '*', '•', '·', '▪', '◦']);
    let cleaned = cleaned
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches(['.', ')', ':'])
        .trim();
    cleaned
        .split([';', '|', ',', '/'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn clean_item(value: &str) -> Option<String> {
    let mut item = value.trim().to_string();
    if let Some(open) = item.find('(') {
        item = item[..open].trim().to_string();
    }
    if let Ok(re) = Regex::new(
        r"(?i)^\d+\+?\s*(?:years?|anos)(?:\s+of)?(?:\s+experience)?(?:\s+(?:with|in|com|em))?\s+",
    ) {
        item = re.replace(&item, "").to_string();
    }
    let lower = item.to_lowercase();
    for prefix in [
        "experience with ",
        "experience in ",
        "knowledge of ",
        "proficiency in ",
        "proficient in ",
        "familiarity with ",
        "ability to ",
        "hands-on ",
        "strong ",
        "solid ",
        "experiência com ",
        "experiencia com ",
        "conhecimento em ",
        "proficiência em ",
        "proficiencia em ",
        "habilidade em ",
    ] {
        if lower.starts_with(prefix) {
            item = item[prefix.len()..].trim().to_string();
            break;
        }
    }
    item = item
        .trim_matches(['.', ',', ';', ':', '-', '–', '—', '*'])
        .trim()
        .to_string();
    let words = item.split_whitespace().count();
    if item.len() < 2 || item.len() > 48 || words == 0 || words > 5 {
        return None;
    }
    let lower = item.to_lowercase();
    if matches!(
        lower.as_str(),
        "experience"
            | "knowledge"
            | "skills"
            | "ability"
            | "team"
            | "work"
            | "years"
            | "etc"
            | "plus"
            | "others"
            | "requirements"
            | "qualifications"
    ) {
        return None;
    }
    Some(item)
}

fn push_unique(out: &mut Vec<String>, value: String) {
    let key = value.to_lowercase();
    if out.iter().any(|item| item.to_lowercase() == key) {
        return;
    }
    out.push(value);
}

fn skills_from_section(text: &str, headings: &[&str], limit: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if !in_section {
            // Headings can carry the list on the same line: "Skills: Rust, SQL".
            let (head, rest) = trimmed.split_once(':').unwrap_or((trimmed, ""));
            let Some(key) = heading_key(head) else {
                continue;
            };
            if is_heading(&key, headings) {
                in_section = true;
                for item in split_items(rest) {
                    if let Some(item) = clean_item(&item) {
                        push_unique(&mut out, item);
                        if out.len() >= limit {
                            return out;
                        }
                    }
                }
            }
            continue;
        }

        // Stop only on a short heading line; long requirement/skill lines are content.
        let (head, _) = trimmed.split_once(':').unwrap_or((trimmed, ""));
        if let Some(key) = heading_key(head) {
            if is_heading(&key, SECTION_STOP_HEADINGS) {
                break;
            }
        }
        for item in split_items(trimmed) {
            if let Some(item) = clean_item(&item) {
                push_unique(&mut out, item);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

/// Skills are read from the CV's own skills section; there is no catalog.
pub fn detect_skills(raw_text: &str) -> Vec<String> {
    skills_from_section(raw_text, SKILL_HEADINGS, 60)
}

/// Skills the posting asks for, read from its requirements/qualifications
/// section. Used to show gaps against the CV.
pub fn job_skills(description: &str) -> Vec<String> {
    skills_from_section(description, JOB_SKILL_HEADINGS, 40)
}

fn detect_seniority(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let count = |needles: &[&str]| -> usize {
        needles
            .iter()
            .map(|n| lower.matches(n).count())
            .sum::<usize>()
    };

    let staff = count(&[
        "staff engineer",
        "principal engineer",
        "principal",
        "staff ",
    ]);
    let lead = count(&["tech lead", "team lead", "lead engineer", "leadership"]);
    let senior = count(&["senior", "sênior", "sr.", "sr "]);
    let mid = count(&["pleno", "mid-level", "mid level", "intermediate"]);
    let junior = count(&[
        "junior",
        "júnior",
        "jr.",
        "estagiário",
        "estagiario",
        "internship",
    ]);

    let ranked = [
        ("staff", staff),
        ("lead", lead),
        ("senior", senior),
        ("mid", mid),
        ("junior", junior),
    ];
    ranked
        .iter()
        .filter(|(_, c)| *c > 0)
        .max_by_key(|(_, c)| *c)
        .map(|(name, _)| (*name).to_string())
}

fn detect_years(text: &str) -> Option<f32> {
    let re = Regex::new(r"(?i)(\d{1,2})\s*\+?\s*(?:anos|years)").ok()?;
    re.captures_iter(text)
        .filter_map(|c| c.get(1)?.as_str().parse::<f32>().ok())
        .filter(|y| *y > 0.0 && *y <= 50.0)
        .fold(None, |acc: Option<f32>, y| {
            Some(acc.map_or(y, |a| a.max(y)))
        })
}

fn detect_languages(text: &str) -> Vec<String> {
    let map: &[(&str, &str)] = &[
        ("Portuguese", "portugu"),
        ("English", "english"),
        ("English", "inglês"),
        ("Spanish", "espanhol"),
        ("Spanish", "spanish"),
        ("Spanish", "español"),
        ("French", "francês"),
        ("French", "french"),
        ("German", "alemão"),
        ("German", "german"),
    ];
    let mut out: Vec<String> = Vec::new();
    for (label, needle) in map {
        if contains_phrase(text, needle) && !out.iter().any(|l| l == label) {
            out.push((*label).to_string());
        }
    }
    out
}

fn detect_name(text: &str) -> Option<String> {
    for line in text.lines().take(10) {
        let line = line.trim();
        if line.len() < 3 || line.len() > 60 {
            continue;
        }
        if line.contains('@') || line.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        if line.starts_with("http") || line.contains("currículo") || line.contains("resume") {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if (2..=4).contains(&words.len())
            && words
                .iter()
                .all(|w| w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false))
        {
            return Some(line.to_string());
        }
    }
    None
}

fn detect_links(text: &str) -> Vec<String> {
    let Ok(re) = Regex::new(
        r"(?i)(?:https?://)?(?:www\.)?(github|linkedin|gitlab|bitbucket)\.com/[A-Za-z0-9_\-./?=&%]+",
    ) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for m in re.find_iter(text) {
        let mut link = m
            .as_str()
            .trim_end_matches(['.', ',', ')', ';'])
            .to_string();
        if !link.to_lowercase().starts_with("http") {
            link = format!("https://{link}");
        }
        if !out.iter().any(|l| l.eq_ignore_ascii_case(&link)) {
            out.push(link);
        }
        if out.len() >= 6 {
            break;
        }
    }
    out
}

pub fn parse_text(raw_text: &str, source_filename: Option<String>) -> Profile {
    let text = crate::text::normalize_ws(raw_text);
    let email = Regex::new(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}")
        .ok()
        .and_then(|re| re.find(&text).map(|m| m.as_str().to_string()));
    let phone = Regex::new(r"\+?\d[\d\s().\-]{8,}\d").ok().and_then(|re| {
        re.find_iter(&text)
            .map(|m| m.as_str().trim().to_string())
            .find(|cand| cand.chars().filter(|c| c.is_ascii_digit()).count() >= 9)
    });

    Profile {
        source_filename,
        full_name: detect_name(&text),
        email,
        phone,
        links: detect_links(&text),
        skills: detect_skills(&text),
        seniority: detect_seniority(&text),
        years_experience: detect_years(&text),
        languages: detect_languages(&text),
        raw_text: text,
        updated_at: Some(Utc::now().to_rfc3339()),
    }
}

pub fn extract_pdf_text(path: &str) -> Result<String, crate::error::AppError> {
    let text = pdf_extract::extract_text(path)
        .map_err(|e| crate::error::AppError(format!("could not read the PDF: {e}")))?;
    if text.trim().is_empty() {
        return Err(crate::error::AppError(
            "the PDF has no extractable text (maybe it is a scanned image)".into(),
        ));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(hits: &[String], skill: &str) -> bool {
        hits.iter().any(|hit| hit == skill)
    }

    #[test]
    fn long_skill_lines_are_not_skipped() {
        let cv = "Gabriel Michaliszen\nFullstack Software Engineer\n\nSkills\n\nJavaScript, TypeScript, Node, Jest, NestJS, Hono, drizzle, BullMQ, Rust, cargo test, Tokio, Axum,\nsea-orm, MySQL, ClickHouse, Redis, Vue, Tailwind, Tauri, Docker, AWS, Github Actions, git, TDD,\nDesign Patterns.\n\nExperience\nFullstack Software Engineer at Pharol Tech";
        let hits = detect_skills(cv);
        for skill in [
            "JavaScript",
            "TypeScript",
            "Node",
            "Rust",
            "Docker",
            "AWS",
            "Design Patterns",
        ] {
            assert!(has(&hits, skill), "missing {skill} in {hits:?}");
        }
        assert!(hits.len() >= 20, "only {} skills: {hits:?}", hits.len());
    }

    #[test]
    fn long_requirement_lines_are_not_skipped() {
        let job = "Requirements\n- Experience with JavaScript, TypeScript, Node, Rust, Docker, AWS, Redis, SQL and testing\nResponsibilities\nShip code";
        let hits = job_skills(job);
        for skill in [
            "JavaScript",
            "TypeScript",
            "Node",
            "Rust",
            "Docker",
            "AWS",
            "Redis",
        ] {
            assert!(has(&hits, skill), "missing {skill} in {hits:?}");
        }
    }

    #[test]
    fn cv_skills_come_from_the_skills_section() {
        let cv = "Jane Doe\nSKILLS\nSales, Negotiation, CRM, Pipeline management\nEXPERIENCE\nAccount Executive at Acme";
        let hits = detect_skills(cv);
        assert!(has(&hits, "Sales"), "{hits:?}");
        assert!(has(&hits, "Negotiation"), "{hits:?}");
        assert!(has(&hits, "CRM"), "{hits:?}");
        assert!(has(&hits, "Pipeline management"), "{hits:?}");
        assert!(!has(&hits, "EXPERIENCE"), "{hits:?}");
    }

    #[test]
    fn cv_skills_do_not_use_a_fixed_catalog() {
        let cv = "Jane Doe\nSKILLS\nRust, TypeScript, Docker\nEXPERIENCE\nEngineer";
        let hits = detect_skills(cv);
        assert_eq!(hits, vec!["Rust", "TypeScript", "Docker"]);
        assert!(!has(&hits, "Python"), "{hits:?}");
    }

    #[test]
    fn job_skills_read_the_requirements_section() {
        let job = "About the role\nBuild things.\nRequirements\n- 3+ years of experience with Python\n- Knowledge of SQL and AWS\n- Strong communication skills\nResponsibilities\nShip code";
        let hits = job_skills(job);
        assert!(has(&hits, "Python"), "{hits:?}");
        assert!(has(&hits, "SQL and AWS"), "{hits:?}");
        assert!(has(&hits, "communication skills"), "{hits:?}");
        assert!(!has(&hits, "Responsibilities"), "{hits:?}");
    }

    #[test]
    fn job_skills_work_for_sales_roles() {
        let job = "What we're looking for\n- B2B sales experience\n- CRM and pipeline management\n- Negotiation skills\nBenefits\nHealth plan";
        let hits = job_skills(job);
        assert!(has(&hits, "B2B sales experience"), "{hits:?}");
        assert!(has(&hits, "CRM and pipeline management"), "{hits:?}");
        assert!(has(&hits, "Negotiation skills"), "{hits:?}");
    }
}
