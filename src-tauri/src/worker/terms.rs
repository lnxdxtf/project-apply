//! One user-edited term list, translated into the shape each source expects.
//!
//! - Boolean search (SerpAPI): one representative per concept.
//! - Gupy: Portuguese query variants.
//! - Wellfound: role slugs (English).
//! - RemoteOK: tags.
//!
//! Technologies (`rust`, `node`, `typescript`) are not concepts: they pass
//! through to search/Gupy as-is and become RemoteOK tags, but never Wellfound
//! roles.

use std::collections::HashSet;

/// RemoteOK only accepts one tag per request, so cap the fan-out.
pub const MAX_REMOTEOK_TAGS: usize = 10;

pub struct Concept {
    pub key: &'static str,
    /// Matching aliases (EN + PT). Lookup normalizes case, accents are kept.
    aliases: &'static [&'static str],
    /// Portuguese queries for Gupy.
    gupy: &'static [&'static str],
    wellfound: Option<&'static str>,
    remoteok: Option<&'static str>,
}

pub const CONCEPTS: &[Concept] = &[
    Concept {
        key: "software",
        aliases: &[
            "software engineer",
            "software developer",
            "developer",
            "programmer",
            "engenheiro de software",
            "desenvolvedor",
            "desenvolvedor de software",
            "programador",
        ],
        gupy: &["desenvolvedor", "engenheiro de software"],
        wellfound: Some("software-engineer"),
        remoteok: Some("engineer"),
    },
    Concept {
        key: "backend",
        aliases: &[
            "backend",
            "back end",
            "backend engineer",
            "backend developer",
            "desenvolvedor backend",
            "engenheiro backend",
        ],
        gupy: &["backend"],
        wellfound: Some("backend-engineer"),
        remoteok: Some("backend"),
    },
    Concept {
        key: "frontend",
        aliases: &[
            "frontend",
            "front end",
            "frontend engineer",
            "frontend developer",
            "desenvolvedor frontend",
            "engenheiro frontend",
        ],
        gupy: &["frontend"],
        wellfound: Some("frontend-engineer"),
        remoteok: Some("front-end"),
    },
    Concept {
        key: "fullstack",
        aliases: &[
            "full stack",
            "fullstack",
            "full stack engineer",
            "full stack developer",
            "fullstack engineer",
            "fullstack developer",
            "desenvolvedor full stack",
            "engenheiro full stack",
        ],
        gupy: &["full stack"],
        wellfound: Some("full-stack-engineer"),
        remoteok: Some("full-stack"),
    },
    Concept {
        key: "mobile",
        aliases: &[
            "mobile",
            "mobile engineer",
            "mobile developer",
            "ios",
            "android",
            "desenvolvedor mobile",
            "engenheiro mobile",
        ],
        gupy: &["mobile"],
        wellfound: Some("mobile-engineer"),
        remoteok: Some("mobile"),
    },
    Concept {
        key: "data",
        aliases: &[
            "data",
            "data engineer",
            "data developer",
            "data science",
            "data scientist",
            "dados",
            "engenheiro de dados",
            "cientista de dados",
        ],
        gupy: &["dados"],
        wellfound: Some("data-engineer"),
        remoteok: Some("data"),
    },
    Concept {
        key: "devops",
        aliases: &[
            "devops",
            "dev ops",
            "devops engineer",
            "sre",
            "site reliability engineer",
            "engenheiro devops",
        ],
        gupy: &["devops"],
        wellfound: Some("devops-engineer"),
        remoteok: Some("devops"),
    },
    Concept {
        key: "qa",
        aliases: &[
            "qa",
            "qa engineer",
            "quality assurance",
            "tester",
            "analista de testes",
            "analista qa",
        ],
        gupy: &["qa"],
        wellfound: Some("qa-engineer"),
        remoteok: Some("qa"),
    },
    Concept {
        key: "ml",
        aliases: &[
            "machine learning",
            "ml",
            "ml engineer",
            "ai engineer",
            "machine learning engineer",
            "aprendizado de maquina",
            "engenheiro de machine learning",
        ],
        gupy: &["machine learning"],
        wellfound: Some("machine-learning-engineer"),
        remoteok: Some("ml"),
    },
];

/// Lowercases, drops punctuation and collapses whitespace so `back-end`,
/// `Back End` and `backend` match the same alias.
pub fn normalize(term: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in term.trim().to_lowercase().chars() {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        } else {
            pending_space = true;
        }
    }
    out
}

pub fn concept_for(term: &str) -> Option<&'static Concept> {
    let normalized = normalize(term);
    if normalized.is_empty() {
        return None;
    }
    CONCEPTS.iter().find(|concept| {
        concept
            .aliases
            .iter()
            .any(|alias| normalize(alias) == normalized)
    })
}

fn push_unique(out: &mut Vec<String>, seen: &mut HashSet<String>, value: &str) {
    let normalized = normalize(value);
    if !normalized.is_empty() && seen.insert(normalized) {
        out.push(value.to_string());
    }
}

/// One representative per concept, plus standalone terms (technologies).
pub fn for_search(terms: &[String]) -> Vec<String> {
    dedupe_concepts(terms.to_vec())
}

/// Keeps the first occurrence of each concept and each standalone term. Used by
/// the search preview and by the one-off migration of the old per-source lists.
pub fn dedupe_concepts(terms: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen_concepts: HashSet<&'static str> = HashSet::new();
    let mut seen_terms: HashSet<String> = HashSet::new();
    for term in terms {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            continue;
        }
        match concept_for(trimmed) {
            Some(concept) => {
                if seen_concepts.insert(concept.key) {
                    out.push(trimmed.to_string());
                }
            }
            None => push_unique(&mut out, &mut seen_terms, trimmed),
        }
    }
    out
}

/// Portuguese variants for Gupy; unknown terms are queried as typed.
pub fn for_gupy(terms: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen_concepts: HashSet<&'static str> = HashSet::new();
    let mut seen_terms: HashSet<String> = HashSet::new();
    for term in terms {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            continue;
        }
        match concept_for(trimmed) {
            Some(concept) => {
                if seen_concepts.insert(concept.key) {
                    for variant in concept.gupy {
                        push_unique(&mut out, &mut seen_terms, variant);
                    }
                }
            }
            None => push_unique(&mut out, &mut seen_terms, trimmed),
        }
    }
    out
}

/// Wellfound only has role pages; terms without a role are skipped.
pub fn for_wellfound(terms: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: HashSet<&'static str> = HashSet::new();
    for term in terms {
        if let Some(concept) = concept_for(term) {
            if let Some(role) = concept.wellfound {
                if seen.insert(role) {
                    out.push(role.to_string());
                }
            }
        }
    }
    out
}

/// RemoteOK tags: concepts use their tag, standalone terms are slugified.
pub fn for_remoteok(terms: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for term in terms {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tag = match concept_for(trimmed) {
            Some(concept) => concept.remoteok.map(str::to_string),
            None => Some(normalize(trimmed).replace(' ', "-")),
        };
        if let Some(tag) = tag {
            if !tag.is_empty() && seen.insert(tag.clone()) {
                out.push(tag);
                if out.len() >= MAX_REMOTEOK_TAGS {
                    break;
                }
            }
        }
    }
    out
}

/// All text variants used by the global search-terms filter: the typed terms
/// plus the Portuguese Gupy variants for concepts.
pub fn for_filter(terms: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for term in terms {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            continue;
        }
        let normalized = normalize(trimmed);
        if seen.insert(normalized) {
            out.push(trimmed.to_string());
        }
        if let Some(concept) = concept_for(trimmed) {
            for variant in concept.gupy {
                if seen.insert(normalize(variant)) {
                    out.push((*variant).to_string());
                }
            }
        }
    }
    out
}

/// Union used by the one-off migration of the old per-source lists.
pub fn merge(base: Vec<String>, extra: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = base;
    let mut seen: HashSet<String> = out.iter().map(|term| normalize(term)).collect();
    for term in extra {
        let trimmed = term.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(normalize(&trimmed)) {
            out.push(trimmed);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn normalizes_case_and_separators() {
        assert_eq!(normalize("  Back-End Developer "), "back end developer");
        assert_eq!(normalize("Full_Stack"), "full stack");
        assert_eq!(normalize(""), "");
    }

    #[test]
    fn matches_developer_and_engineer_aliases() {
        assert_eq!(concept_for("developer").unwrap().key, "software");
        assert_eq!(concept_for("Desenvolvedor").unwrap().key, "software");
        assert_eq!(concept_for("backend developer").unwrap().key, "backend");
        assert_eq!(concept_for("full-stack engineer").unwrap().key, "fullstack");
        assert_eq!(concept_for("machine learning").unwrap().key, "ml");
        assert!(concept_for("rust").is_none());
    }

    #[test]
    fn search_keeps_one_representative_per_concept() {
        let terms = list(&["developer", "desenvolvedor", "rust", "backend", "back-end"]);
        assert_eq!(for_search(&terms), list(&["developer", "rust", "backend"]));
    }

    #[test]
    fn gupy_uses_portuguese_variants() {
        let terms = list(&["software engineer", "desenvolvedor", "backend", "rust"]);
        assert_eq!(
            for_gupy(&terms),
            list(&["desenvolvedor", "engenheiro de software", "backend", "rust"])
        );
    }

    #[test]
    fn wellfound_roles_ignore_technologies() {
        let terms = list(&["developer", "backend developer", "rust", "dados"]);
        assert_eq!(
            for_wellfound(&terms),
            list(&["software-engineer", "backend-engineer", "data-engineer"])
        );
    }

    #[test]
    fn remoteok_tags_map_concepts_and_technologies() {
        let terms = list(&["full stack", "rust", "fullstack", "react native"]);
        assert_eq!(
            for_remoteok(&terms),
            list(&["full-stack", "rust", "react-native"])
        );
    }

    #[test]
    fn remoteok_tags_are_capped() {
        let terms = list(&[
            "rust",
            "node",
            "typescript",
            "go",
            "python",
            "react",
            "vue",
            "sql",
            "java",
            "kotlin",
            "swift",
        ]);
        assert_eq!(for_remoteok(&terms).len(), MAX_REMOTEOK_TAGS);
    }

    #[test]
    fn dedupe_keeps_one_per_concept() {
        let terms = list(&[
            "rust",
            "software engineer",
            "developer",
            "desenvolvedor",
            "full stack",
            "full-stack-engineer",
            "frontend",
            "dados",
        ]);
        assert_eq!(
            dedupe_concepts(terms),
            list(&[
                "rust",
                "software engineer",
                "full stack",
                "frontend",
                "dados"
            ])
        );
    }

    #[test]
    fn merge_preserves_order_and_dedupes() {
        let base = list(&["rust", "developer"]);
        let extra = list(&["Rust", "desenvolvedor", "dados", ""]);
        assert_eq!(
            merge(base, extra),
            list(&["rust", "developer", "desenvolvedor", "dados"])
        );
    }
}
