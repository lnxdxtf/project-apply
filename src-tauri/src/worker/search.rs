//! Discovery layer: boolean queries through DuckDuckGo's HTML endpoint
//! (free, no signup) restricted to ATS domains whose job pages expose
//! `schema.org/JobPosting` structured data.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use chrono::Utc;
use regex::Regex;
use reqwest::Client;
use tokio::time::sleep;

use crate::error::{AppError, AppResult};
use crate::worker::sources::percent_decode;

/// DuckDuckGo blocks automated traffic for a while after a burst. When that
/// happens we park the provider for this long instead of hammering it.
const COOLDOWN_SECONDS: i64 = 30 * 60;
static COOLDOWN_UNTIL: AtomicI64 = AtomicI64::new(0);

pub fn cooling_down() -> Option<String> {
    let until = COOLDOWN_UNTIL.load(Ordering::Relaxed);
    let now = Utc::now().timestamp();
    if until > now {
        let minutes = ((until - now) + 59) / 60;
        return Some(format!(
            "DuckDuckGo is cooling down after a bot check ({minutes} min left)"
        ));
    }
    None
}

pub fn cooldown_until() -> i64 {
    COOLDOWN_UNTIL.load(Ordering::Relaxed)
}

pub fn restore_cooldown(until: i64) {
    COOLDOWN_UNTIL.store(until, Ordering::Relaxed);
}

fn start_cooldown() {
    COOLDOWN_UNTIL.store(Utc::now().timestamp() + COOLDOWN_SECONDS, Ordering::Relaxed);
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub url: String,
}

fn unwrap_redirect(href: &str) -> Option<String> {
    // DuckDuckGo wraps results as //duckduckgo.com/l/?uddg=<encoded target>
    if let Some(index) = href.find("uddg=") {
        let rest = &href[index + 5..];
        let encoded = rest.split('&').next().unwrap_or(rest);
        let target = percent_decode(encoded);
        if target.starts_with("http") {
            return Some(target);
        }
    }
    if href.starts_with("http") {
        return Some(href.to_string());
    }
    None
}

/// Runs one query against the DuckDuckGo HTML endpoint.
/// Ads (`duckduckgo.com/y.js`) and non-http links are dropped here.
pub async fn duckduckgo(client: &Client, query: &str) -> AppResult<Vec<SearchHit>> {
    if let Some(reason) = cooling_down() {
        return Err(AppError(reason));
    }

    let url = format!(
        "https://html.duckduckgo.com/html/?q={}",
        crate::worker::sources::percent_encode(query)
    );
    let res = client
        .get(&url)
        .header("Accept", "text/html")
        .header("Accept-Language", "pt-BR,pt;q=0.9,en;q=0.8")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/120.0 Safari/537.36",
        )
        .send()
        .await?;

    let status = res.status();
    if !status.is_success() {
        start_cooldown();
        return Err(AppError(format!(
            "DuckDuckGo returned HTTP {status} — provider blocked for {} min",
            COOLDOWN_SECONDS / 60
        )));
    }
    let html = res.text().await?;
    if html.contains("anomaly-modal") || html.contains("challenge-form") || html.len() < 20_000 {
        start_cooldown();
        return Err(AppError(format!(
            "DuckDuckGo blocked automated requests (bot check) — provider on cooldown for {} min",
            COOLDOWN_SECONDS / 60
        )));
    }

    let Ok(re) = Regex::new(r#"(?s)<a[^>]+class="result__a"[^>]+href="([^"]+)"[^>]*>(.*?)</a>"#)
    else {
        return Ok(Vec::new());
    };

    let mut hits: Vec<SearchHit> = Vec::new();
    for capture in re.captures_iter(&html) {
        let Some(target) = unwrap_redirect(&capture[1]) else {
            continue;
        };
        if target.contains("duckduckgo.com/y.js") {
            continue; // sponsored result
        }
        if hits.iter().any(|hit| hit.url == target) {
            continue;
        }
        hits.push(SearchHit { url: target });
    }
    Ok(hits)
}

/// Keeps only URLs whose host belongs to the configured ATS allowlist.
pub fn filter_by_domain(hits: Vec<SearchHit>, domains: &[String]) -> Vec<SearchHit> {
    if domains.is_empty() {
        return hits;
    }
    hits.into_iter()
        .filter(|hit| {
            let Ok(parsed) = reqwest::Url::parse(&hit.url) else {
                return false;
            };
            let Some(host) = parsed.host_str() else {
                return false;
            };
            let host = host.trim_start_matches("www.").to_lowercase();
            domains.iter().any(|domain| {
                let domain = domain.trim().trim_start_matches("www.").to_lowercase();
                !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
            })
        })
        .collect()
}

/// Runs every configured query, keeps only allowlisted ATS hits and reads the
/// `JobPosting` JSON-LD from each page. Rate-limited on purpose.
pub async fn discover(
    client: &Client,
    config: &crate::settings::Search,
) -> AppResult<Vec<crate::models::NormalizedJob>> {
    use crate::models::NormalizedJob;

    let mut jobs: Vec<NormalizedJob> = Vec::new();
    let mut pages = 0u32;

    for query in config
        .queries
        .iter()
        .map(|query| query.trim())
        .filter(|q| !q.is_empty())
    {
        if pages >= config.max_pages_per_cycle {
            break;
        }
        let hits = duckduckgo(client, query).await?;
        for hit in filter_by_domain(hits, &config.domains) {
            if pages >= config.max_pages_per_cycle {
                break;
            }
            pages += 1;
            let Ok(html) = crate::worker::sources::fetch_text(client, &hit.url).await else {
                continue;
            };
            for posting in crate::worker::jsonld::extract(&html) {
                let url = posting.url.clone().unwrap_or_else(|| hit.url.clone());
                jobs.push(NormalizedJob {
                    source: "web".into(),
                    external_id: url.clone(),
                    company: posting.company,
                    title: posting.title,
                    location: posting.location,
                    remote: posting.remote,
                    salary: None,
                    url,
                    description: posting.description,
                    posted_at: posting.posted_at,
                    collected_from: None,
                });
            }
            sleep(Duration::from_millis(300)).await;
        }
        sleep(Duration::from_millis(1200)).await;
    }

    Ok(jobs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_duckduckgo_redirect() {
        let href = "//duckduckgo.com/l/?uddg=https%3A%2F%2Fjobs.lever.co%2Facme%2F123&rut=abc";
        assert_eq!(
            unwrap_redirect(href).as_deref(),
            Some("https://jobs.lever.co/acme/123")
        );
        assert!(unwrap_redirect("//duckduckgo.com/y.js?ad_domain=x").is_none());
    }

    #[test]
    fn filters_by_domain_suffix() {
        let hits = vec![
            SearchHit {
                url: "https://jobs.lever.co/acme/1".into(),
            },
            SearchHit {
                url: "https://apply.workable.com/acme/j/2".into(),
            },
            SearchHit {
                url: "https://br.linkedin.com/jobs/3".into(),
            },
        ];
        let domains = vec!["lever.co".to_string(), "workable.com".to_string()];
        let filtered = filter_by_domain(hits, &domains);
        assert_eq!(filtered.len(), 2);
        assert!(filtered.iter().all(|hit| !hit.url.contains("linkedin")));
    }
}
