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
}
