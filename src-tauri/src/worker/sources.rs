use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use tokio::time::sleep;

use crate::error::{AppError, AppResult};
use crate::models::NormalizedJob;
use crate::text::{html_to_text, truncate};

const MAX_DESCRIPTION_CHARS: usize = 40_000;

pub fn http_client() -> AppResult<Client> {
    Client::builder()
        .user_agent("ProjectApply/0.1 (+local job discovery)")
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(AppError::from)
}

async fn fetch_json(client: &Client, url: &str) -> AppResult<Value> {
    let res = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await?;
    let status = res.status();
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        return Err(AppError(format!(
            "HTTP {status} em {url}: {}",
            truncate(body.trim(), 200)
        )));
    }
    Ok(res.json::<Value>().await?)
}

fn humanize_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chars = p.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn as_text(value: Option<&Value>) -> Option<String> {
    value.and_then(|v| {
        v.as_str()
            .map(|s| s.to_string())
            .or_else(|| v.as_i64().map(|n| n.to_string()))
    })
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.trim().is_empty())
}

pub async fn fetch_ashby(client: &Client, slug: &str, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let url = format!("https://api.ashbyhq.com/posting-api/job-board/{slug}");
    let json = fetch_json(client, &url).await?;
    let company = humanize_slug(slug);
    let jobs = json
        .get("jobs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for item in jobs.iter().take(limit as usize) {
        let Some(id) = as_text(item.get("id")) else {
            continue;
        };
        let Some(title) = as_text(item.get("title")) else {
            continue;
        };
        let url = as_text(item.get("jobUrl"))
            .or_else(|| as_text(item.get("applyUrl")))
            .unwrap_or_else(|| format!("https://jobs.ashbyhq.com/{slug}/{id}"));
        let description = item
            .get("descriptionHtml")
            .and_then(|v| v.as_str())
            .map(html_to_text)
            .map(|d| truncate(&d, MAX_DESCRIPTION_CHARS));
        let remote = item.get("isRemote").and_then(|v| v.as_bool()).or_else(|| {
            item.get("workplaceType")
                .and_then(|v| v.as_str())
                .map(|w| w.eq_ignore_ascii_case("remote"))
        });

        out.push(NormalizedJob {
            source: "ashby".into(),
            external_id: id,
            company: company.clone(),
            title,
            location: non_empty(as_text(item.get("location"))),
            remote,
            salary: None,
            url,
            description,
            posted_at: non_empty(as_text(item.get("publishedAt"))),
            collected_from: None,
        });
    }
    Ok(out)
}

pub async fn fetch_greenhouse(
    client: &Client,
    token: &str,
    limit: u32,
) -> AppResult<Vec<NormalizedJob>> {
    let url = format!("https://boards-api.greenhouse.io/v1/boards/{token}/jobs?content=true");
    let json = fetch_json(client, &url).await?;
    let company = humanize_slug(token);
    let jobs = json
        .get("jobs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for item in jobs.iter().take(limit as usize) {
        let Some(id) = as_text(item.get("id")) else {
            continue;
        };
        let Some(title) = as_text(item.get("title")) else {
            continue;
        };
        let location = item
            .get("location")
            .and_then(|l| l.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let url = as_text(item.get("absolute_url"))
            .unwrap_or_else(|| format!("https://job-boards.greenhouse.io/{token}/jobs/{id}"));
        let description = item
            .get("content")
            .and_then(|v| v.as_str())
            .map(html_to_text)
            .map(|d| truncate(&d, MAX_DESCRIPTION_CHARS));
        let posted_at =
            as_text(item.get("first_published")).or_else(|| as_text(item.get("updated_at")));
        let remote = location.as_deref().map(|l| {
            let l = l.to_lowercase();
            l.contains("remote") || l.contains("remoto") || l.contains("anywhere")
        });

        out.push(NormalizedJob {
            source: "greenhouse".into(),
            external_id: id,
            company: non_empty(as_text(item.get("company_name")))
                .unwrap_or_else(|| company.clone()),
            title,
            location: non_empty(location),
            remote,
            salary: None,
            url,
            description,
            posted_at,
            collected_from: None,
        });
    }
    Ok(out)
}

/// RemoteOK supports one tag per request, so the caller passes the resolved
/// tags (concept tags or technology terms). Empty tags = global feed.
pub async fn fetch_remoteok(
    client: &Client,
    tags: &[String],
    limit: u32,
) -> AppResult<Vec<NormalizedJob>> {
    if tags.is_empty() {
        return fetch_remoteok_feed(client, limit).await;
    }

    let mut out = Vec::new();
    for tag in tags.iter().take(crate::worker::terms::MAX_REMOTEOK_TAGS) {
        let url = format!("https://remoteok.com/api?tags={}", percent_encode(tag));
        if let Ok(json) = fetch_json(client, &url).await {
            if let Ok(mut jobs) = parse_remoteok(&json, limit) {
                out.append(&mut jobs);
            }
        }
        sleep(Duration::from_millis(250)).await;
    }

    // Tags can miss untagged roles; fall back to the global feed when nothing
    // matched so a narrow tag list never zeroes the source.
    if out.is_empty() {
        return fetch_remoteok_feed(client, limit).await;
    }
    Ok(out)
}

async fn fetch_remoteok_feed(client: &Client, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let json = fetch_json(client, "https://remoteok.com/api").await?;
    parse_remoteok(&json, limit)
}

fn parse_remoteok(json: &Value, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let items = json
        .as_array()
        .ok_or_else(|| AppError("resposta inesperada da RemoteOK".into()))?;

    let mut out = Vec::new();
    for item in items.iter() {
        if out.len() >= limit as usize {
            break;
        }
        let Some(id) = as_text(item.get("id")) else {
            continue; // the first element is a legal notice, not a job
        };
        let Some(title) = as_text(item.get("position")) else {
            continue;
        };
        let company = non_empty(as_text(item.get("company"))).unwrap_or_else(|| "RemoteOK".into());
        let url = as_text(item.get("url"))
            .or_else(|| as_text(item.get("apply_url")))
            .unwrap_or_default();
        if url.is_empty() {
            continue;
        }
        let salary = match (
            item.get("salary_min").and_then(|v| v.as_i64()),
            item.get("salary_max").and_then(|v| v.as_i64()),
        ) {
            (Some(min), Some(max)) if min > 0 && max > 0 => Some(format!("${min} - ${max}")),
            (Some(min), _) if min > 0 => Some(format!("${min}+")),
            _ => None,
        };
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .map(html_to_text)
            .map(|d| truncate(&d, MAX_DESCRIPTION_CHARS));

        out.push(NormalizedJob {
            source: "remoteok".into(),
            external_id: id,
            company,
            title,
            location: non_empty(as_text(item.get("location"))),
            remote: Some(true),
            salary,
            url,
            description,
            posted_at: non_empty(as_text(item.get("date"))),
            collected_from: None,
        });
    }
    Ok(out)
}

// ------------------------------------------------------------- global feeds

/// Remotive: keyless remote-job API. Every listing is remote.
pub async fn fetch_remotive(client: &Client, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let url = format!("https://remotive.com/api/remote-jobs?limit={limit}");
    let json = fetch_json(client, &url).await?;
    let jobs = json
        .get("jobs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for item in jobs.iter().take(limit as usize) {
        let Some(id) = item.get("id").map(|value| value.to_string()) else {
            continue;
        };
        let Some(title) = as_text(item.get("title")) else {
            continue;
        };
        let Some(company) = as_text(item.get("company_name")) else {
            continue;
        };
        let Some(url) = as_text(item.get("url")) else {
            continue;
        };
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .map(html_to_text)
            .map(|d| truncate(&d, MAX_DESCRIPTION_CHARS));
        out.push(NormalizedJob {
            source: "remotive".into(),
            external_id: id,
            company,
            title,
            location: non_empty(as_text(item.get("candidate_required_location"))),
            remote: Some(true),
            salary: non_empty(as_text(item.get("salary"))),
            url,
            description,
            posted_at: non_empty(as_text(item.get("publication_date"))),
            collected_from: None,
        });
    }
    Ok(out)
}

/// We Work Remotely RSS: keyless, one item per posting.
pub async fn fetch_weworkremotely(client: &Client, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let xml = fetch_text(
        client,
        "https://weworkremotely.com/categories/remote-programming-jobs.rss",
    )
    .await?;
    let item_re = Regex::new(r"(?s)<item>(.*?)</item>").map_err(|e| AppError(e.to_string()))?;
    let mut out = Vec::new();

    for capture in item_re.captures_iter(&xml) {
        if out.len() >= limit as usize {
            break;
        }
        let block = capture.get(1).map(|m| m.as_str()).unwrap_or_default();
        let Some(raw_title) = rss_field(block, "title") else {
            continue;
        };
        let Some(url) = rss_field(block, "link") else {
            continue;
        };
        let (company, title) = match raw_title.split_once(':') {
            Some((company, title)) if !title.trim().is_empty() => {
                (company.trim().to_string(), title.trim().to_string())
            }
            _ => ("We Work Remotely".to_string(), raw_title.clone()),
        };
        let description = rss_field(block, "description")
            .map(|raw| html_to_text(&raw))
            .map(|d| truncate(&d, MAX_DESCRIPTION_CHARS));
        let posted_at = rss_field(block, "pubDate").and_then(|raw| {
            DateTime::parse_from_rfc2822(&raw)
                .ok()
                .map(|date| date.with_timezone(&Utc).to_rfc3339())
        });
        out.push(NormalizedJob {
            source: "weworkremotely".into(),
            external_id: url.clone(),
            company,
            title,
            location: non_empty(rss_field(block, "region")),
            remote: Some(true),
            salary: None,
            url,
            description,
            posted_at,
            collected_from: None,
        });
    }
    Ok(out)
}

fn rss_field(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let rest = &block[start..];
    let end = rest.find(&close)?;
    let raw = rest[..end].trim();
    let raw = raw
        .strip_prefix("<![CDATA[")
        .and_then(|value| value.strip_suffix("]]>"))
        .unwrap_or(raw);
    non_empty(Some(html_to_text(raw)))
}

/// Jobicy: keyless remote-job API.
pub async fn fetch_jobicy(client: &Client, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let url = format!("https://jobicy.com/api/v2/remote-jobs?count={limit}");
    let json = fetch_json(client, &url).await?;
    let jobs = json
        .get("jobs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for item in jobs.iter().take(limit as usize) {
        let Some(id) = item.get("id").map(|value| value.to_string()) else {
            continue;
        };
        let Some(title) = as_text(item.get("jobTitle")) else {
            continue;
        };
        let Some(company) = as_text(item.get("companyName")) else {
            continue;
        };
        let Some(url) = as_text(item.get("url")) else {
            continue;
        };
        let description = item
            .get("jobDescription")
            .and_then(|v| v.as_str())
            .map(html_to_text)
            .map(|d| truncate(&d, MAX_DESCRIPTION_CHARS));
        out.push(NormalizedJob {
            source: "jobicy".into(),
            external_id: id,
            company,
            title,
            location: non_empty(as_text(item.get("jobGeo"))),
            remote: Some(true),
            salary: None,
            url,
            description,
            posted_at: non_empty(as_text(item.get("pubDate"))),
            collected_from: None,
        });
    }
    Ok(out)
}

// -------------------------------------------------------------- direct boards

/// Lever board: `https://api.lever.co/v0/postings/{slug}?mode=json`.
pub async fn fetch_lever(client: &Client, slug: &str, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let url = format!("https://api.lever.co/v0/postings/{slug}?mode=json");
    let json = fetch_json(client, &url).await?;
    let jobs = json
        .as_array()
        .cloned()
        .ok_or_else(|| AppError(format!("resposta inesperada da Lever para {slug}")))?;
    let company = humanize_slug(slug);

    let mut out = Vec::new();
    for item in jobs.iter().take(limit as usize) {
        let Some(id) = as_text(item.get("id")) else {
            continue;
        };
        let Some(title) = as_text(item.get("text")) else {
            continue;
        };
        let location = item
            .get("categories")
            .and_then(|c| c.get("location"))
            .and_then(|v| v.as_str())
            .map(|value| value.to_string());
        let remote = item
            .get("workplaceType")
            .and_then(|v| v.as_str())
            .map(|value| value.eq_ignore_ascii_case("remote"))
            .or_else(|| {
                location.as_deref().map(|value| {
                    let lower = value.to_lowercase();
                    lower.contains("remote") || lower.contains("remoto")
                })
            });
        let description = item
            .get("descriptionPlain")
            .and_then(|v| v.as_str())
            .map(|value| truncate(value, MAX_DESCRIPTION_CHARS));
        let posted_at = item
            .get("createdAt")
            .and_then(|v| v.as_i64())
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .map(|date| date.to_rfc3339());
        let url = as_text(item.get("hostedUrl"))
            .unwrap_or_else(|| format!("https://jobs.lever.co/{slug}/{id}"));
        out.push(NormalizedJob {
            source: "lever".into(),
            external_id: id,
            company: company.clone(),
            title,
            location: non_empty(location),
            remote,
            salary: None,
            url,
            description,
            posted_at,
            collected_from: None,
        });
    }
    Ok(out)
}

/// Workable widget API: `https://apply.workable.com/api/v1/widget/accounts/{slug}?details=true`.
pub async fn fetch_workable(
    client: &Client,
    slug: &str,
    limit: u32,
) -> AppResult<Vec<NormalizedJob>> {
    let url = format!("https://apply.workable.com/api/v1/widget/accounts/{slug}?details=true");
    let json = fetch_json(client, &url).await?;
    let company = non_empty(as_text(json.get("name"))).unwrap_or_else(|| humanize_slug(slug));
    let jobs = json
        .get("jobs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for item in jobs.iter().take(limit as usize) {
        let Some(id) = as_text(item.get("shortcode")) else {
            continue;
        };
        let Some(title) = as_text(item.get("title")) else {
            continue;
        };
        let Some(url) = as_text(item.get("url")) else {
            continue;
        };
        let city = as_text(item.get("city"));
        let country = as_text(item.get("country"));
        let location = match (city, country) {
            (Some(city), Some(country)) => Some(format!("{city}, {country}")),
            (Some(city), None) => Some(city),
            (None, Some(country)) => Some(country),
            _ => None,
        };
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .map(html_to_text)
            .map(|d| truncate(&d, MAX_DESCRIPTION_CHARS));
        let posted_at = as_text(item.get("published_on"))
            .or_else(|| as_text(item.get("created_at")))
            .and_then(|value| {
                chrono::NaiveDate::parse_from_str(&value, "%Y-%m-%d")
                    .ok()
                    .and_then(|date| date.and_hms_opt(12, 0, 0))
                    .map(|date| Utc.from_utc_datetime(&date).to_rfc3339())
            });
        out.push(NormalizedJob {
            source: "workable".into(),
            external_id: id,
            company: company.clone(),
            title,
            location,
            remote: item.get("telecommuting").and_then(|v| v.as_bool()),
            salary: None,
            url,
            description,
            posted_at,
            collected_from: None,
        });
    }
    Ok(out)
}

/// Wellfound role pages are SSR; each job page publishes JSON-LD JobPosting.
/// Bounded by detail count and wall-clock time so a Cloudflare slowdown cannot
/// stall the whole worker cycle.
pub async fn fetch_wellfound(
    client: &Client,
    terms: &[String],
    limit: u32,
) -> AppResult<Vec<NormalizedJob>> {
    const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                      (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
    const DEADLINE: Duration = Duration::from_secs(90);
    let max_details = limit.clamp(1, 30);
    let started = std::time::Instant::now();
    let mut details = 0u32;
    let mut out = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut failed = 0u32;

    let exhausted = |out: &Vec<NormalizedJob>, details: u32| {
        out.len() >= limit as usize || details >= max_details || started.elapsed() > DEADLINE
    };

    for term in terms {
        if exhausted(&out, details) {
            break;
        }
        let term = term.trim();
        if term.is_empty() {
            continue;
        }
        let listing = format!("https://wellfound.com/role/r/{term}");
        let Ok(html) = fetch_text_ua(client, &listing, UA).await else {
            failed += 1;
            continue;
        };
        let links: Vec<String> = wellfound_links(&html)
            .into_iter()
            .filter(|link| seen.insert(link.clone()))
            .collect();
        for link in links {
            if exhausted(&out, details) {
                break;
            }
            details += 1;
            let url = format!("https://wellfound.com{link}");
            let Ok(detail) = fetch_text_ua(client, &url, UA).await else {
                failed += 1;
                continue;
            };
            for posting in crate::worker::jsonld::extract(&detail) {
                let job_url = posting.url.unwrap_or_else(|| url.clone());
                out.push(NormalizedJob {
                    source: "wellfound".into(),
                    external_id: job_url.clone(),
                    company: posting.company,
                    title: posting.title,
                    location: posting.location,
                    remote: posting.remote,
                    salary: None,
                    url: job_url,
                    description: posting.description,
                    posted_at: posting.posted_at,
                    collected_from: None,
                });
            }
            sleep(Duration::from_millis(300)).await;
        }
    }
    if out.is_empty() && failed > 0 {
        return Err(AppError(format!(
            "wellfound: {failed} request(s) failed (Cloudflare/robots?)"
        )));
    }
    Ok(out)
}

fn wellfound_links(html: &str) -> Vec<String> {
    let Ok(re) = Regex::new(r#"href="(/jobs/\d+-[^"]+)""#) else {
        return Vec::new();
    };
    re.captures_iter(html)
        .filter_map(|capture| capture.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

async fn fetch_text_ua(client: &Client, url: &str, user_agent: &str) -> AppResult<String> {
    let res = client
        .get(url)
        .header("Accept", "text/html")
        .header("User-Agent", user_agent)
        .timeout(Duration::from_secs(15))
        .send()
        .await?;
    let status = res.status();
    if !status.is_success() {
        return Err(AppError(format!("HTTP {status} em {url}")));
    }
    Ok(res.text().await?)
}

/// Slug guesses for "add company by name" (Lever/Workable/Ashby/Greenhouse).
pub fn slug_candidates(name: &str) -> Vec<String> {
    let cleaned: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c
            } else if c.is_whitespace() || c == '-' || c == '_' {
                '-'
            } else {
                '\0'
            }
        })
        .filter(|c| *c != '\0')
        .collect();
    let hyphen = cleaned
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let compact: String = hyphen.chars().filter(|c| *c != '-').collect();
    let mut out = vec![hyphen];
    if !compact.is_empty() && !out.contains(&compact) {
        out.push(compact);
    }
    out.retain(|value| !value.is_empty());
    out
}

/// Stable, short identifier so the same posting always maps to the same row.
pub fn job_id(source: &str, external_id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in source
        .as_bytes()
        .iter()
        .chain(b":")
        .chain(external_id.as_bytes())
    {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Same posting found on several sources or regions: direct boards win over aggregators.
fn source_priority(source: &str) -> u8 {
    match source {
        "greenhouse" | "ashby" | "lever" | "workable" => 0,
        "remotive" | "jobicy" | "weworkremotely" | "remoteok" => 2,
        _ => 1,
    }
}

pub fn dedupe_all(mut jobs: Vec<NormalizedJob>) -> Vec<NormalizedJob> {
    jobs.sort_by_key(|job| source_priority(&job.source));
    dedupe(jobs)
}

// --------------------------------------------------------------- helpers

pub(crate) async fn fetch_text(client: &Client, url: &str) -> AppResult<String> {
    let res = client
        .get(url)
        .header("Accept", "text/html,application/json")
        .send()
        .await?;
    let status = res.status();
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        return Err(AppError(format!(
            "HTTP {status} em {url}: {}",
            truncate(body.trim(), 160)
        )));
    }
    Ok(res.text().await?)
}

/// Minimal percent-encoding for query terms (UTF-8 safe, keeps ASCII letters/digits).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Reverts percent-encoding (used to unwrap DuckDuckGo redirect links).
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &input[index + 1..index + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        if bytes[index] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[index]);
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Extracts the JSON payload of `<script id="__NEXT_DATA__">` (Next.js pages).
fn extract_next_data(html: &str) -> Option<Value> {
    let marker = html.find("id=\"__NEXT_DATA__\"")?;
    let start = html[marker..].find('>')? + marker + 1;
    let rest = &html[start..];
    let end = rest.find("</script>")?;
    serde_json::from_str(rest[..end].trim()).ok()
}

fn strip_html_fragment(fragment: &str) -> String {
    let text = html_to_text(fragment);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_between<'a>(haystack: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = haystack.find(open)? + open.len();
    let rest = &haystack[start..];
    let end = rest.find(close)?;
    Some(&rest[..end])
}

// ----------------------------------------------------------------- Gupy

/// Public Gupy portal (Brazil's largest ATS). The search page embeds the first
/// result page as `__NEXT_DATA__`; pagination is `?page=N` (12 per page, 100 max).
pub async fn fetch_gupy(client: &Client, term: &str, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let mut out: Vec<NormalizedJob> = Vec::new();
    let mut page = 1u32;

    while out.len() < limit as usize && page <= 8 {
        let url = format!(
            "https://portal.gupy.io/job-search/term={}?page={page}",
            percent_encode(term)
        );
        let html = fetch_text(client, &url).await?;
        let json = extract_next_data(&html)
            .ok_or_else(|| AppError("Gupy: página sem __NEXT_DATA__".into()))?;
        let items = json
            .pointer("/props/pageProps/initialJobList/data")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
        if items.is_empty() {
            break;
        }
        let page_len = items.len();

        for item in items {
            let Some(id) = item.get("id").and_then(|value| value.as_i64()) else {
                continue;
            };
            let Some(title) = item.get("name").and_then(|value| value.as_str()) else {
                continue;
            };
            let company = item
                .get("careerPageName")
                .and_then(|value| value.as_str())
                .unwrap_or("Gupy")
                .split('|')
                .next()
                .unwrap_or("Gupy")
                .trim()
                .to_string();
            let workplace = item
                .get("workplaceType")
                .and_then(|value| value.as_str())
                .unwrap_or_default();
            let city = item
                .get("city")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let state = item
                .get("state")
                .and_then(|value| value.as_str())
                .unwrap_or("");

            let (location, remote) = match workplace {
                "remote" => ("Remoto - Brazil".to_string(), Some(true)),
                "hybrid" | "on-site" => {
                    let place = match (city.is_empty(), state.is_empty()) {
                        (false, false) => format!("{city}, {state} - Brazil"),
                        (false, true) => format!("{city} - Brazil"),
                        _ => "Brazil".to_string(),
                    };
                    (place, Some(false))
                }
                _ => ("Brazil".to_string(), None),
            };

            let url = item
                .get("jobUrl")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string();
            if url.is_empty() {
                continue;
            }

            out.push(NormalizedJob {
                source: "gupy".into(),
                external_id: id.to_string(),
                company,
                title: title.trim().to_string(),
                location: Some(location),
                remote,
                salary: None,
                url,
                description: item
                    .get("description")
                    .and_then(|value| value.as_str())
                    .map(html_to_text)
                    .map(|text| truncate(&text, MAX_DESCRIPTION_CHARS)),
                posted_at: item
                    .get("publishedDate")
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                collected_from: None,
            });
        }

        if page_len < 12 {
            break;
        }
        page += 1;
    }

    out.truncate(limit as usize);
    Ok(out)
}

// ----------------------------------------------------------- Programathor

fn programathor_cards(html: &str) -> Vec<(String, String, Option<String>, Option<String>)> {
    let mut cards = Vec::new();
    let mut rest = html;

    while let Some(index) = rest.find("<a href=\"/jobs/") {
        rest = &rest[index + "<a href=\"/jobs/".len()..];
        let Some(quote) = rest.find('"') else { break };
        let path = &rest[..quote];
        let segment_len = rest.len().min(6000);
        let segment = &rest[..segment_len];

        let title = segment
            .find("<h3")
            .and_then(|start| segment[start..].find('>').map(|offset| start + offset + 1))
            .and_then(|start| {
                text_between(&segment[start..], "", "</h3>").map(|text| text.to_string())
            })
            .map(|text| strip_html_fragment(&text))
            .unwrap_or_default();

        let company = segment
            .find("fa-briefcase'></i>")
            .and_then(|start| text_between(&segment[start..], "fa-briefcase'></i>", "</span>"))
            .map(strip_html_fragment);
        let location = segment
            .find("fa-map-marker-alt'></i>")
            .and_then(|start| text_between(&segment[start..], "fa-map-marker-alt'></i>", "</span>"))
            .map(strip_html_fragment);

        if !title.is_empty() {
            cards.push((path.to_string(), title, company, location));
        }
        rest = &rest[quote..];
    }

    cards
}

fn programathor_description(html: &str) -> Option<String> {
    let start = html.find("wrapper-content-job-show")?;
    let rest = &html[start..];
    let end = rest
        .find("<script")
        .unwrap_or_else(|| rest.len().min(40_000));
    let body = &rest[..end];
    let text = html_to_text(body);
    if text.trim().is_empty() {
        None
    } else {
        Some(truncate(&text, MAX_DESCRIPTION_CHARS))
    }
}

/// Programathor is a Brazilian board: listing pages carry title/company/location,
/// the posting body lives on the detail page (fetched with a small delay).
pub async fn fetch_programathor(client: &Client, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let mut cards: Vec<(String, String, Option<String>, Option<String>)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for page in 1..=3 {
        let url = if page == 1 {
            "https://programathor.com.br/jobs".to_string()
        } else {
            format!("https://programathor.com.br/jobs?page={page}")
        };
        let html = fetch_text(client, &url).await?;
        for card in programathor_cards(&html) {
            if seen.contains(&card.0) {
                continue;
            }
            seen.push(card.0.clone());
            cards.push(card);
            if cards.len() >= limit as usize {
                break;
            }
        }
        if cards.len() >= limit as usize {
            break;
        }
    }

    let mut out = Vec::new();
    for (path, title, company, location) in cards {
        let detail_url = format!("https://programathor.com.br/jobs/{path}");
        let description = match fetch_text(client, &detail_url).await {
            Ok(html) => programathor_description(&html),
            Err(_) => None,
        };
        let location = location.or_else(|| Some("Remoto - Brazil".into()));
        // Programathor only lists Brazilian roles; make that explicit for the
        // location filter ("BRAZIL" etc).
        let location = location.map(|value| {
            if value.to_lowercase().contains("brasil") || value.to_lowercase().contains("brazil") {
                value
            } else {
                format!("{value} - Brazil")
            }
        });

        out.push(NormalizedJob {
            source: "programathor".into(),
            external_id: path.clone(),
            company: company.unwrap_or_else(|| "Programathor".into()),
            title,
            location,
            remote: None,
            salary: None,
            url: detail_url,
            description,
            posted_at: None,
            collected_from: None,
        });

        sleep(Duration::from_millis(150)).await;
    }

    Ok(out)
}

// --------------------------------------------------------------- Himalayas

fn himalayas_relevant(restrictions: &[String]) -> bool {
    if restrictions.is_empty() {
        return true;
    }
    restrictions.iter().any(|value| {
        let value = value.to_lowercase();
        [
            "brazil",
            "brasil",
            "latin america",
            "south america",
            "worldwide",
            "anywhere",
        ]
        .iter()
        .any(|allowed| value.contains(allowed))
    })
}

/// Himalayas has a public JSON feed; its filters are ignored by the API, so we
/// pull a page and keep only roles open to Brazil / LatAm / worldwide.
pub async fn fetch_himalayas(client: &Client, limit: u32) -> AppResult<Vec<NormalizedJob>> {
    let take = limit.clamp(1, 100);
    let url = format!("https://himalayas.app/jobs/api?limit={take}");
    let json = fetch_json(client, &url).await?;
    let items = json
        .get("jobs")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for item in items {
        let restrictions: Vec<String> = item
            .get("locationRestrictions")
            .and_then(|value| value.as_array())
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if !himalayas_relevant(&restrictions) {
            continue;
        }

        let Some(title) = item.get("title").and_then(|value| value.as_str()) else {
            continue;
        };
        let Some(application_link) = item.get("applicationLink").and_then(|value| value.as_str())
        else {
            continue;
        };
        let external_id = item
            .get("guid")
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| application_link.to_string());

        let salary = {
            let min = item.get("minSalary").and_then(|value| value.as_i64());
            let max = item.get("maxSalary").and_then(|value| value.as_i64());
            let currency = item
                .get("currency")
                .and_then(|value| value.as_str())
                .unwrap_or("USD");
            match (min, max) {
                (Some(min), Some(max)) if min > 0 && max > 0 => {
                    Some(format!("{currency} {min} - {max}"))
                }
                (Some(min), _) if min > 0 => Some(format!("{currency} {min}+")),
                _ => None,
            }
        };

        let location = if restrictions.is_empty() {
            "Worldwide".to_string()
        } else {
            restrictions.join("; ")
        };

        out.push(NormalizedJob {
            source: "himalayas".into(),
            external_id,
            company: item
                .get("companyName")
                .and_then(|value| value.as_str())
                .unwrap_or("Himalayas")
                .to_string(),
            title: title.to_string(),
            location: Some(location),
            remote: Some(true),
            salary,
            url: application_link.to_string(),
            description: item
                .get("description")
                .and_then(|value| value.as_str())
                .map(html_to_text)
                .map(|text| truncate(&text, MAX_DESCRIPTION_CHARS)),
            posted_at: item
                .get("pubDate")
                .and_then(|value| value.as_str())
                .map(str::to_string),
            collected_from: None,
        });
    }

    out.truncate(limit as usize);
    Ok(out)
}

fn normalize_title(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Some boards publish the *same* job once per region (e.g. Ashby: Europe + North America
/// with different ids). Merge those into a single posting, joining the locations.
pub fn dedupe(jobs: Vec<NormalizedJob>) -> Vec<NormalizedJob> {
    use std::collections::BTreeMap;

    let mut map: BTreeMap<(String, String), NormalizedJob> = BTreeMap::new();
    for job in jobs {
        let key = (
            job.company.trim().to_lowercase(),
            normalize_title(&job.title),
        );
        match map.get_mut(&key) {
            Some(existing) => {
                let mut locations: Vec<String> = Vec::new();
                for location in [existing.location.clone(), job.location.clone()]
                    .into_iter()
                    .flatten()
                {
                    for part in location.split(';') {
                        let part = part.trim();
                        if !part.is_empty()
                            && !locations.iter().any(|l| l.eq_ignore_ascii_case(part))
                        {
                            locations.push(part.to_string());
                        }
                    }
                }
                existing.location = if locations.is_empty() {
                    None
                } else {
                    Some(locations.join("; "))
                };
                if existing.description.is_none() {
                    existing.description = job.description;
                }
                if existing.salary.is_none() {
                    existing.salary = job.salary;
                }
                if existing.posted_at.is_none() {
                    existing.posted_at = job.posted_at;
                }
                existing.remote = existing.remote.or(job.remote);
            }
            None => {
                map.insert(key, job);
            }
        }
    }
    map.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_wellfound_job_links() {
        let html = r#"
            <a href="/jobs/5290780-software-engineer-ii">Software Engineer II</a>
            <a href="/jobs/signup?source=seo">Sign Up</a>
            <a href="/jobs/4579450-software-engineer-i">Software Engineer I</a>
            <a href="/jobs/5290780-software-engineer-ii">duplicate</a>
        "#;
        assert_eq!(
            wellfound_links(html),
            vec![
                "/jobs/5290780-software-engineer-ii",
                "/jobs/4579450-software-engineer-i",
                "/jobs/5290780-software-engineer-ii",
            ]
        );
    }

    #[test]
    fn slug_candidates_handle_spaces_and_punctuation() {
        assert_eq!(
            slug_candidates("Hugging Face"),
            vec!["hugging-face", "huggingface"]
        );
        assert_eq!(
            slug_candidates("We Work Remotely, Inc."),
            vec!["we-work-remotely-inc", "weworkremotelyinc"]
        );
    }

    #[test]
    fn percent_encodes_terms() {
        assert_eq!(
            percent_encode("engenheiro de software"),
            "engenheiro%20de%20software"
        );
        assert_eq!(percent_encode("front-end"), "front-end");
        assert_eq!(percent_encode("dados"), "dados");
    }

    #[test]
    fn extracts_next_data_payload() {
        let html = r#"<html><head><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"ok":true}}}</script></head></html>"#;
        let json = extract_next_data(html).expect("payload");
        assert_eq!(
            json.pointer("/props/pageProps/ok").unwrap(),
            &Value::Bool(true)
        );
    }

    #[test]
    fn parses_programathor_listing_card() {
        let html = r#"
            <div class="cell-list">
              <a href="/jobs/33724-desenvolvedor-a-mobile-flutter-senior">
                <div class="row"><div class="col-sm-9"><div class="cell-list-content">
                  <h3 class="text-24 line-height-30">Desenvolvedor(a) Mobile Flutter - Sênior</h3>
                  <div class="cell-list-content-icon">
                    <span><i class='fa fa-briefcase'></i>Ubuntu Future Labs</span>
                    <span><i class='fas fa-map-marker-alt'></i>Remoto</span>
                  </div>
                </div></div></div>
              </a>
              <a href="/jobs/33987-desenvolvedor-full-stack-pleno">
                <div class="row"><div class="col-sm-9"><div class="cell-list-content">
                  <h3>Desenvolvedor Full Stack Pleno</h3>
                  <div class="cell-list-content-icon">
                    <span><i class='fa fa-briefcase'></i>Acme</span>
                    <span><i class='fas fa-map-marker-alt'></i>São Paulo</span>
                  </div>
                </div></div></div>
              </a>
            </div>
        "#;

        let cards = programathor_cards(html);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].1, "Desenvolvedor(a) Mobile Flutter - Sênior");
        assert_eq!(cards[0].2.as_deref(), Some("Ubuntu Future Labs"));
        assert_eq!(cards[0].3.as_deref(), Some("Remoto"));
        assert_eq!(cards[1].1, "Desenvolvedor Full Stack Pleno");
    }

    #[test]
    fn himalayas_keeps_brazil_friendly_roles() {
        assert!(himalayas_relevant(&[]));
        assert!(himalayas_relevant(&["Brazil".into()]));
        assert!(himalayas_relevant(&["Latin America".into()]));
        assert!(himalayas_relevant(&["Worldwide".into()]));
        assert!(!himalayas_relevant(&["United States".into()]));
        assert!(!himalayas_relevant(&["India".into()]));
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn debug_greenhouse_fetch() {
        let client = http_client().expect("client");
        match fetch_greenhouse(&client, "gitlab", 10).await {
            Ok(jobs) => println!("greenhouse ok: {} jobs", jobs.len()),
            Err(error) => println!("greenhouse ERR: {error}"),
        }
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn debug_wellfound_fetch() {
        let client = http_client().expect("client");
        let terms = vec!["software-engineer".to_string()];
        match fetch_wellfound(&client, &terms, 3).await {
            Ok(jobs) => {
                println!("wellfound ok: {} jobs", jobs.len());
                for job in jobs.iter().take(3) {
                    println!("- {} @ {} · {:?}", job.title, job.company, job.location);
                }
            }
            Err(error) => println!("wellfound ERR: {error}"),
        }
    }
}
