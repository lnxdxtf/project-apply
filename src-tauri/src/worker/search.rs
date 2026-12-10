//! Discovery layer: boolean queries through DuckDuckGo's HTML endpoint
//! (free, no signup) restricted to ATS domains whose job pages expose
//! `schema.org/JobPosting` structured data.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use chrono::Utc;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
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

/// Builds the boolean queries from the single term list, one per domain.
/// One representative per concept keeps the query short; advanced queries
/// (when present) replace the generated ones.
pub fn build_queries(config: &crate::settings::Search) -> Vec<String> {
    if !config.advanced_queries.is_empty() {
        return config
            .advanced_queries
            .iter()
            .map(|query| query.trim().to_string())
            .filter(|query| !query.is_empty())
            .collect();
    }

    let terms: Vec<String> = crate::worker::terms::for_search(&config.terms)
        .iter()
        .map(|term| format!("\"{}\"", term.replace('"', "")))
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let locations: Vec<String> = config
        .locations
        .iter()
        .map(|location| location.trim())
        .filter(|location| !location.is_empty())
        .map(|location| format!("\"{}\"", location.replace('"', "")))
        .collect();

    let mut queries = Vec::new();
    for domain in &config.query_domains {
        let domain = domain.trim();
        if domain.is_empty() {
            continue;
        }
        let mut query = format!("site:{domain} ({})", terms.join(" OR "));
        if !locations.is_empty() {
            query.push_str(&format!(" ({})", locations.join(" OR ")));
        }
        queries.push(query);
    }
    queries
}

/// SerpAPI (Google results) for one boolean query. `gl=us`/`hl=en` on purpose:
/// google.com.br returns zero results for English ATS pages even when the
/// query is valid.
pub async fn serpapi(client: &Client, key: &str, query: &str) -> AppResult<Vec<SearchHit>> {
    if key.trim().is_empty() {
        return Err(AppError(
            "SerpAPI key is not configured (Settings → 04 DISCOVERY)".into(),
        ));
    }
    let url = reqwest::Url::parse_with_params(
        "https://serpapi.com/search.json",
        &[
            ("engine", "google"),
            ("q", query),
            ("num", "20"),
            ("gl", "us"),
            ("hl", "en"),
            ("api_key", key),
        ],
    )
    .map_err(|err| AppError(err.to_string()))?;
    let res = client.get(url).send().await?;
    let status = res.status();
    let json: Value = res.json().await.unwrap_or_default();
    if !status.is_success() {
        let message = json
            .get("error")
            .and_then(|value| value.as_str())
            .unwrap_or("request failed");
        return Err(AppError(format!(
            "SerpAPI HTTP {status}: {message} (query: {query})"
        )));
    }
    if let Some(message) = json.get("error").and_then(|value| value.as_str()) {
        // SerpAPI reports "no results" as an error; that is not a failure.
        if is_empty_result_error(message) {
            return Ok(Vec::new());
        }
        return Err(AppError(format!("SerpAPI: {message} (query: {query})")));
    }
    Ok(parse_serpapi_results(&json))
}

fn is_empty_result_error(message: &str) -> bool {
    message.contains("hasn't returned any results")
        || message.contains("didn't return any results")
        || message.contains("has not returned any results")
}

/// Reads the account plan/quota from SerpAPI (free endpoint, not a search).
pub async fn serpapi_account(
    client: &Client,
    key: &str,
) -> AppResult<(Option<i64>, Option<String>)> {
    let url = reqwest::Url::parse_with_params("https://serpapi.com/account", &[("api_key", key)])
        .map_err(|err| AppError(err.to_string()))?;
    let res = client.get(url).send().await?;
    let status = res.status();
    let json: Value = res.json().await.unwrap_or_default();
    if !status.is_success() {
        let message = json
            .get("error")
            .and_then(|value| value.as_str())
            .unwrap_or("request failed");
        return Err(AppError(format!("SerpAPI HTTP {status}: {message}")));
    }
    if let Some(message) = json.get("error").and_then(|value| value.as_str()) {
        return Err(AppError(format!("SerpAPI: {message}")));
    }
    Ok((
        json.get("plan_searches_left")
            .or_else(|| json.get("total_searches_left"))
            .and_then(|value| value.as_i64()),
        json.get("plan_name")
            .and_then(|value| value.as_str())
            .map(|value| value.to_string()),
    ))
}

fn parse_serpapi_results(json: &Value) -> Vec<SearchHit> {
    json.get("organic_results")
        .and_then(|value| value.as_array())
        .into_iter()
        .flatten()
        .filter_map(|result| {
            result
                .get("link")
                .and_then(|value| value.as_str())
                .filter(|url| url.starts_with("http"))
                .map(|url| SearchHit {
                    url: url.to_string(),
                })
        })
        .collect()
}

/// Runs every generated query, keeps only allowlisted ATS hits and reads the
/// `JobPosting` JSON-LD from each page. Rate-limited on purpose.
pub async fn discover(
    client: &Client,
    config: &crate::settings::Search,
) -> AppResult<Vec<crate::models::NormalizedJob>> {
    use crate::models::NormalizedJob;

    let queries = build_queries(config);
    if queries.is_empty() {
        return Ok(Vec::new());
    }
    let provider = config.provider.as_str();
    let key = if provider == "serpapi" {
        crate::keychain::serpapi_key()
    } else {
        None
    };
    if provider == "serpapi" && key.is_none() {
        return Err(AppError(
            "SerpAPI key is not configured (Settings → 04 DISCOVERY)".into(),
        ));
    }

    let mut jobs: Vec<NormalizedJob> = Vec::new();
    let mut pages = 0u32;

    for query in &queries {
        if pages >= config.max_pages_per_cycle {
            break;
        }
        let hits = if provider == "serpapi" {
            serpapi(client, key.as_deref().unwrap_or_default(), query).await?
        } else {
            duckduckgo(client, query).await?
        };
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
    fn builds_one_query_per_domain() {
        let mut config = crate::settings::Search::default();
        config.terms = vec!["rust".into(), "full stack".into()];
        config.locations = vec!["brazil".into(), "remote".into()];
        config.query_domains = vec!["jobs.lever.co".into(), "apply.workable.com".into()];
        config.advanced_queries.clear();
        let queries = build_queries(&config);
        assert_eq!(
            queries,
            vec![
                r#"site:jobs.lever.co ("rust" OR "full stack") ("brazil" OR "remote")"#,
                r#"site:apply.workable.com ("rust" OR "full stack") ("brazil" OR "remote")"#,
            ]
        );
    }

    #[test]
    fn advanced_queries_replace_generated() {
        let mut config = crate::settings::Search::default();
        config.advanced_queries = vec!["site:jobs.lever.co \"rust\"".into()];
        assert_eq!(build_queries(&config), vec![r#"site:jobs.lever.co "rust""#]);
    }

    #[test]
    fn search_dedupes_concepts_in_queries() {
        let mut config = crate::settings::Search::default();
        config.terms = vec![
            "developer".into(),
            "desenvolvedor".into(),
            "backend".into(),
            "back-end".into(),
            "rust".into(),
        ];
        config.locations.clear();
        config.query_domains = vec!["jobs.lever.co".into()];
        let queries = build_queries(&config);
        assert_eq!(
            queries,
            vec![r#"site:jobs.lever.co ("developer" OR "backend" OR "rust")"#]
        );
    }

    #[test]
    fn parses_serpapi_organic_results() {
        let json: Value = serde_json::from_str(
            r#"{
                "organic_results": [
                    {"link": "https://jobs.lever.co/acme/1"},
                    {"link": "https://apply.workable.com/acme/j/2"},
                    {"title": "no link"},
                    {"link": "/relative"}
                ]
            }"#,
        )
        .unwrap();
        let hits = parse_serpapi_results(&json);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].url, "https://jobs.lever.co/acme/1");
    }

    #[test]
    fn recognizes_empty_serpapi_errors() {
        assert!(is_empty_result_error(
            "Google hasn't returned any results for this query."
        ));
        assert!(is_empty_result_error(
            "Google didn't return any results for this query."
        ));
        assert!(!is_empty_result_error("Invalid API key"));
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn debug_serpapi_queries() {
        let Some(key) = crate::keychain::serpapi_key() else {
            println!("no SerpAPI key configured");
            return;
        };
        let client = reqwest::Client::new();
        if let Ok((remaining, plan)) = serpapi_account(&client, &key).await {
            println!("plan {plan:?} · remaining {remaining:?}");
        }
        let queries = [
            r#"site:jobs.lever.co "software engineer""#,
            r#"site:jobs.lever.co ("software engineer" OR "backend") ("brazil" OR "remote")"#,
        ];
        for query in queries {
            match serpapi(&client, &key, query).await {
                Ok(hits) => println!("{query} -> {} hit(s)", hits.len()),
                Err(error) => println!("{query} -> ERR {error}"),
            }
        }
    }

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
