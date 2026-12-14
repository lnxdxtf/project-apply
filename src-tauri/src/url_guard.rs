use crate::error::{AppError, AppResult};

/// Only web links may be handed to the OS opener. A job feed is untrusted
/// input, so `file:`, `javascript:`, data URLs and URLs with embedded
/// credentials are rejected.
pub fn validate_job_url(raw: &str) -> AppResult<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError("empty job URL".into()));
    }
    let url = reqwest::Url::parse(raw).map_err(|_| AppError("invalid job URL".into()))?;
    match url.scheme() {
        "http" | "https" => {}
        _ => {
            return Err(AppError(format!(
                "refusing to open a non-http job URL ({})",
                url.scheme()
            )));
        }
    }
    if url.host_str().is_none() {
        return Err(AppError("job URL has no host".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError(
            "refusing to open a job URL with embedded credentials".into(),
        ));
    }
    Ok(url.to_string())
}

/// Best-effort label for where a posting was found (linkedin, gupy, greenhouse,
/// company name...). Used as a fallback when an agent does not send `origin`.
pub fn infer_origin(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    const KNOWN: &[(&str, &str)] = &[
        ("linkedin.com", "linkedin"),
        ("greenhouse.io", "greenhouse"),
        ("lever.co", "lever"),
        ("ashbyhq.com", "ashby"),
        ("workable.com", "workable"),
        ("gupy.io", "gupy"),
        ("programathor.com.br", "programathor"),
        ("wellfound.com", "wellfound"),
        ("remoteok.com", "remoteok"),
        ("remotive.com", "remotive"),
        ("weworkremotely.com", "weworkremotely"),
        ("jobicy.com", "jobicy"),
        ("himalayas.app", "himalayas"),
        ("smartrecruiters.com", "smartrecruiters"),
    ];
    for (domain, label) in KNOWN {
        if host == *domain || host.ends_with(&format!(".{domain}")) {
            return Some((*label).to_string());
        }
    }

    let parts: Vec<&str> = host.split('.').filter(|part| !part.is_empty()).collect();
    let label = match parts.len() {
        0 | 1 => parts.first().copied(),
        _ => {
            let second = parts[parts.len() - 2];
            if second == "co" && parts.len() >= 3 {
                Some(parts[parts.len() - 3])
            } else {
                Some(second)
            }
        }
    }?;
    let cleaned: String = label
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .take(40)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https() {
        assert!(validate_job_url("https://jobs.example.com/role/1").is_ok());
        assert!(validate_job_url("http://example.com").is_ok());
    }

    #[test]
    fn rejects_dangerous_schemes_and_credentials() {
        for raw in [
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "https://user:pass@example.com/job",
            "",
        ] {
            assert!(validate_job_url(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn infers_the_origin_from_known_hosts_and_company_domains() {
        assert_eq!(
            infer_origin("https://www.linkedin.com/jobs/view/123").as_deref(),
            Some("linkedin")
        );
        assert_eq!(
            infer_origin("https://br.linkedin.com/jobs/view/123").as_deref(),
            Some("linkedin")
        );
        assert_eq!(
            infer_origin("https://jobs.lever.co/acme/123").as_deref(),
            Some("lever")
        );
        assert_eq!(
            infer_origin("https://boards.greenhouse.io/acme/jobs/1").as_deref(),
            Some("greenhouse")
        );
        assert_eq!(
            infer_origin("https://careers.acme.com/jobs/1").as_deref(),
            Some("acme")
        );
        assert_eq!(
            infer_origin("https://lnxdxtf.dev/jobs").as_deref(),
            Some("lnxdxtf")
        );
        assert_eq!(infer_origin("not a url"), None);
    }
}
