//! Extracts `schema.org/JobPosting` structured data from HTML pages.
//! Most ATS job pages (Lever, Workable, SmartRecruiters, Teamtailor…) publish it,
//! which lets the discovery layer read postings without a parser per site.

use regex::Regex;
use serde_json::Value;

use crate::text::{html_to_text, truncate};

const MAX_DESCRIPTION_CHARS: usize = 40_000;

#[derive(Debug, Clone, Default)]
pub struct StructuredJob {
    pub title: String,
    pub company: String,
    pub location: Option<String>,
    pub remote: Option<bool>,
    pub description: Option<String>,
    pub posted_at: Option<String>,
    pub url: Option<String>,
}

fn script_blocks(html: &str) -> Vec<String> {
    let Ok(re) =
        Regex::new(r#"(?is)<script[^>]*type=["']application/ld\+json["'][^>]*>(.*?)</script>"#)
    else {
        return Vec::new();
    };
    re.captures_iter(html)
        .map(|capture| capture[1].trim().to_string())
        .collect()
}

fn collect_nodes(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_nodes(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(graph) = map.get("@graph") {
                collect_nodes(graph, out);
            }
            out.push(value.clone());
        }
        _ => {}
    }
}

fn type_is_job_posting(value: &Value) -> bool {
    match value.get("@type") {
        Some(Value::String(kind)) => kind.eq_ignore_ascii_case("JobPosting"),
        Some(Value::Array(kinds)) => kinds
            .iter()
            .filter_map(|kind| kind.as_str())
            .any(|kind| kind.eq_ignore_ascii_case("JobPosting")),
        _ => false,
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(value)) => Some(value.clone()),
        Some(Value::Object(map)) => map
            .get("name")
            .and_then(|name| name.as_str())
            .map(str::to_string),
        _ => None,
    }
}

fn address_text(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.to_string());
    }
    let address = value.get("address").unwrap_or(value);
    let parts: Vec<String> = ["addressLocality", "addressRegion", "addressCountry"]
        .iter()
        .filter_map(|key| text(address.get(*key)))
        .filter(|part| !part.trim().is_empty())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(", "))
    }
}

fn locations(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(address_text)
            .collect::<Vec<_>>()
            .into_iter()
            .reduce(|acc, item| format!("{acc}; {item}")),
        Some(single) => address_text(single),
        None => None,
    }
}

fn build(node: &Value) -> Option<StructuredJob> {
    let title = node.get("title").and_then(|value| value.as_str())?;
    if title.trim().is_empty() {
        return None;
    }
    let company = node
        .get("hiringOrganization")
        .and_then(|value| text(Some(value)))
        .unwrap_or_default();

    let location = locations(node.get("jobLocation"));
    let location_type = node
        .get("jobLocationType")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    let remote = if location_type.eq_ignore_ascii_case("TELECOMMUTE") {
        Some(true)
    } else if let Some(text) = location.as_deref() {
        let lower = text.to_lowercase();
        if lower.contains("remote") || lower.contains("remoto") || lower.contains("anywhere") {
            Some(true)
        } else {
            None
        }
    } else {
        None
    };

    let description = node
        .get("description")
        .and_then(|value| value.as_str())
        .map(html_to_text)
        .filter(|text| !text.trim().is_empty())
        .map(|text| truncate(&text, MAX_DESCRIPTION_CHARS));

    Some(StructuredJob {
        title: title.trim().to_string(),
        company: if company.trim().is_empty() {
            "Unknown".into()
        } else {
            company
        },
        location,
        remote,
        description,
        posted_at: node
            .get("datePosted")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        url: node
            .get("url")
            .and_then(|value| value.as_str())
            .or_else(|| node.get("applicationUrl").and_then(|value| value.as_str()))
            .map(str::to_string),
    })
}

/// Returns every JobPosting found in the page (usually one).
pub fn extract(html: &str) -> Vec<StructuredJob> {
    let mut out = Vec::new();
    for block in script_blocks(html) {
        let Ok(parsed) = serde_json::from_str::<Value>(&block) else {
            continue;
        };
        let mut nodes = Vec::new();
        collect_nodes(&parsed, &mut nodes);
        for node in nodes.iter().filter(|node| type_is_job_posting(node)) {
            if let Some(job) = build(node) {
                out.push(job);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lever_style_posting() {
        let html = r#"<html><head><script type="application/ld+json">
        {
          "@context": "http://schema.org",
          "@type": "JobPosting",
          "title": "Senior Backend Engineer",
          "datePosted": "2026-11-20",
          "description": "<p>Rust, PostgreSQL and Kubernetes.</p>",
          "hiringOrganization": { "@type": "Organization", "name": "Acme" },
          "jobLocationType": "TELECOMMUTE",
          "jobLocation": { "@type": "Place", "address": { "addressLocality": "São Paulo", "addressCountry": "BR" } },
          "url": "https://jobs.lever.co/acme/123"
        }
        </script></head><body></body></html>"#;

        let jobs = extract(html);
        assert_eq!(jobs.len(), 1);
        let job = &jobs[0];
        assert_eq!(job.title, "Senior Backend Engineer");
        assert_eq!(job.company, "Acme");
        assert_eq!(job.remote, Some(true));
        assert!(job.description.as_deref().unwrap().contains("Rust"));
        assert_eq!(job.location.as_deref(), Some("São Paulo, BR"));
        assert_eq!(job.url.as_deref(), Some("https://jobs.lever.co/acme/123"));
    }

    #[test]
    fn reads_graph_and_arrays() {
        let html = r#"<script type="application/ld+json">
        {"@context":"https://schema.org","@graph":[
          {"@type":["JobPosting"],"title":"Dev","hiringOrganization":{"name":"Beta"}}
        ]}
        </script>"#;
        let jobs = extract(html);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].company, "Beta");
    }

    #[test]
    fn ignores_non_job_script_blocks() {
        let html =
            r#"<script type="application/ld+json">{"@type":"Organization","name":"Acme"}</script>"#;
        assert!(extract(html).is_empty());
    }
}
