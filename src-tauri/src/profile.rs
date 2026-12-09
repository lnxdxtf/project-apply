use std::sync::OnceLock;

use aho_corasick::AhoCorasick;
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

/// (canonical name, [aliases]) — order is preserved in the UI.
const SKILLS: &[(&str, &[&str])] = &[
    ("Rust", &["rust", "rustlang"]),
    ("TypeScript", &["typescript", "ts"]),
    ("JavaScript", &["javascript", "js", "ecmascript"]),
    ("Python", &["python"]),
    ("Go", &["golang"]),
    ("Java", &["java"]),
    ("Kotlin", &["kotlin"]),
    ("Swift", &["swift"]),
    ("C++", &["c++", "cpp"]),
    ("C#", &["c#", "csharp", ".net core", "dotnet"]),
    ("PHP", &["php"]),
    ("Ruby", &["ruby"]),
    ("Elixir", &["elixir"]),
    ("Dart", &["dart"]),
    ("Scala", &["scala"]),
    ("Solidity", &["solidity"]),
    ("Vyper", &["vyper"]),
    ("SQL", &["sql"]),
    ("Bash", &["bash", "shell script"]),
    ("Vue", &["vue", "vue.js", "vuejs", "vue 3"]),
    ("Nuxt", &["nuxt", "nuxt.js"]),
    ("React", &["react", "react.js", "reactjs"]),
    ("Next.js", &["next.js", "nextjs"]),
    ("Svelte", &["svelte", "sveltekit"]),
    ("Angular", &["angular"]),
    ("Tailwind CSS", &["tailwind", "tailwindcss"]),
    ("Sass", &["sass", "scss"]),
    ("HTML", &["html", "html5"]),
    ("CSS", &["css", "css3"]),
    ("Vite", &["vite"]),
    ("Webpack", &["webpack"]),
    ("Farm", &["farm", "farmfe"]),
    ("Redux", &["redux"]),
    ("Pinia", &["pinia"]),
    ("Storybook", &["storybook"]),
    ("Three.js", &["three.js", "threejs"]),
    ("D3.js", &["d3.js", "d3js"]),
    ("GSAP", &["gsap"]),
    ("WebGL", &["webgl"]),
    ("Accessibility", &["accessibility", "a11y", "wcag"]),
    ("Node.js", &["node.js", "nodejs", "node"]),
    ("Bun", &["bun"]),
    ("Deno", &["deno"]),
    ("Express", &["express", "express.js", "expressjs"]),
    ("Fastify", &["fastify"]),
    ("NestJS", &["nestjs", "nest.js"]),
    ("Hono", &["hono"]),
    ("Axum", &["axum"]),
    ("Actix", &["actix", "actix-web"]),
    ("Tokio", &["tokio"]),
    ("Django", &["django"]),
    ("Flask", &["flask"]),
    ("FastAPI", &["fastapi"]),
    ("Spring Boot", &["spring boot", "spring"]),
    ("Laravel", &["laravel"]),
    ("Rails", &["rails", "ruby on rails"]),
    ("gRPC", &["grpc"]),
    ("GraphQL", &["graphql"]),
    ("REST", &["rest api", "restful"]),
    ("WebSockets", &["websocket", "websockets"]),
    ("RabbitMQ", &["rabbitmq"]),
    ("Kafka", &["kafka"]),
    ("Redis", &["redis"]),
    ("PostgreSQL", &["postgresql", "postgres"]),
    ("MySQL", &["mysql"]),
    ("SQLite", &["sqlite"]),
    ("MongoDB", &["mongodb", "mongo"]),
    ("ClickHouse", &["clickhouse"]),
    ("Elasticsearch", &["elasticsearch", "elastic search"]),
    ("Prisma", &["prisma"]),
    ("Drizzle", &["drizzle"]),
    ("SQLx", &["sqlx"]),
    ("Diesel", &["diesel"]),
    ("Docker", &["docker"]),
    ("Kubernetes", &["kubernetes", "k8s"]),
    ("Terraform", &["terraform"]),
    ("AWS", &["aws", "amazon web services"]),
    ("GCP", &["gcp", "google cloud"]),
    ("Azure", &["azure"]),
    ("Cloudflare", &["cloudflare", "workers"]),
    ("Nginx", &["nginx"]),
    ("Linux", &["linux"]),
    (
        "CI/CD",
        &["ci/cd", "continuous integration", "continuous delivery"],
    ),
    ("GitHub Actions", &["github actions"]),
    ("GitLab CI", &["gitlab ci"]),
    ("Observability", &["observability", "monitoring"]),
    ("Prometheus", &["prometheus"]),
    ("Grafana", &["grafana"]),
    ("OpenTelemetry", &["opentelemetry", "otel"]),
    ("Sentry", &["sentry"]),
    ("Ethereum", &["ethereum"]),
    ("EVM", &["evm", "ethereum virtual machine"]),
    ("Foundry", &["foundry"]),
    ("Hardhat", &["hardhat"]),
    ("ethers.js", &["ethers.js", "ethers"]),
    ("viem", &["viem"]),
    ("wagmi", &["wagmi"]),
    ("web3.js", &["web3.js", "web3js"]),
    ("IPFS", &["ipfs"]),
    ("The Graph", &["the graph", "subgraph"]),
    ("Chainlink", &["chainlink"]),
    ("DeFi", &["defi", "decentralized finance"]),
    ("NFT", &["nft", "nfts"]),
    ("Layer 2", &["layer 2", "l2", "rollup"]),
    ("Arbitrum", &["arbitrum"]),
    ("Optimism", &["optimism"]),
    ("Base", &["base chain"]),
    ("Polygon", &["polygon"]),
    ("Solana", &["solana"]),
    ("Anchor", &["anchor framework"]),
    ("Cosmos", &["cosmos", "cosmos sdk"]),
    ("Substrate", &["substrate", "polkadot"]),
    ("Bitcoin", &["bitcoin"]),
    (
        "Lightning Network",
        &["lightning network", "lightning labs"],
    ),
    (
        "Zero-knowledge",
        &["zero-knowledge", "zero knowledge", "zk", "zkp"],
    ),
    ("zkSync", &["zksync"]),
    ("StarkNet", &["starknet", "cairo"]),
    ("WalletConnect", &["walletconnect"]),
    ("MetaMask", &["metamask"]),
    ("Smart Contracts", &["smart contract", "smart contracts"]),
    ("Account Abstraction", &["account abstraction", "erc-4337"]),
    ("PyTorch", &["pytorch"]),
    ("TensorFlow", &["tensorflow"]),
    ("LangChain", &["langchain"]),
    ("OpenAI", &["openai", "gpt-4", "gpt4", "chatgpt"]),
    ("Anthropic", &["anthropic", "claude"]),
    ("Hugging Face", &["hugging face", "huggingface"]),
    ("RAG", &["rag", "retrieval augmented generation"]),
    (
        "Vector Databases",
        &[
            "vector database",
            "pgvector",
            "pinecone",
            "qdrant",
            "weaviate",
        ],
    ),
    ("Pandas", &["pandas"]),
    ("NumPy", &["numpy"]),
    ("Airflow", &["airflow"]),
    ("Spark", &["spark", "pyspark"]),
    ("dbt", &["dbt"]),
    ("MLflow", &["mlflow"]),
    ("Jest", &["jest"]),
    ("Vitest", &["vitest"]),
    ("Playwright", &["playwright"]),
    ("Cypress", &["cypress"]),
    ("Pytest", &["pytest"]),
    ("Tauri", &["tauri"]),
    ("Electron", &["electron"]),
    ("React Native", &["react native"]),
    ("Flutter", &["flutter"]),
    ("Unity", &["unity"]),
    ("Figma", &["figma"]),
    ("Design Systems", &["design system", "design systems"]),
    ("i18n", &["i18n", "internationalization", "localization"]),
    ("Microservices", &["microservice", "microservices"]),
    ("Monorepo", &["monorepo"]),
    ("Turborepo", &["turborepo"]),
    ("Nx", &["nx"]),
    ("Git", &["git"]),
];

pub fn detect_skills(raw_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (canonical, aliases) in SKILLS {
        let hit = std::iter::once(canonical)
            .chain(aliases.iter())
            .any(|alias| contains_phrase(raw_text, alias));
        if hit {
            out.push((*canonical).to_string());
        }
    }
    out
}

pub fn canonical_skills() -> Vec<&'static str> {
    SKILLS.iter().map(|(name, _)| *name).collect()
}

/// One Aho-Corasick automaton for the whole catalog: scanning a posting is a
/// single pass instead of ~150 `contains_phrase` calls.
struct RoleScanner {
    acc: AhoCorasick,
    /// Pattern index -> index in `SKILLS`.
    canonical: Vec<usize>,
    names: Vec<&'static str>,
    /// Terms made only of word characters need boundary checks; punctuation
    /// terms ("C++", "C#") match as plain substrings, like `text::contains_phrase`.
    whole_word: Vec<bool>,
}

fn build_scanner(with_aliases: bool) -> RoleScanner {
    let names: Vec<&'static str> = SKILLS.iter().map(|(name, _)| *name).collect();
    let mut patterns: Vec<String> = Vec::new();
    let mut canonical: Vec<usize> = Vec::new();

    for (index, (name, aliases)) in SKILLS.iter().enumerate() {
        patterns.push(name.to_lowercase());
        canonical.push(index);
        if with_aliases {
            for alias in aliases.iter() {
                patterns.push(alias.to_lowercase());
                canonical.push(index);
            }
        }
    }

    let whole_word = patterns
        .iter()
        .map(|pattern| {
            pattern
                .chars()
                .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
        })
        .collect();
    let acc = AhoCorasick::new(&patterns).expect("skill scanner");

    RoleScanner {
        acc,
        canonical,
        names,
        whole_word,
    }
}

fn role_scanner(with_aliases: bool) -> &'static RoleScanner {
    static CANONICAL: OnceLock<RoleScanner> = OnceLock::new();
    static ALIASED: OnceLock<RoleScanner> = OnceLock::new();
    if with_aliases {
        ALIASED.get_or_init(|| build_scanner(true))
    } else {
        CANONICAL.get_or_init(|| build_scanner(false))
    }
}

fn is_boundary(char: Option<char>) -> bool {
    char.map(|c| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(true)
}

fn scan_skills(scanner: &RoleScanner, text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut hits = vec![false; scanner.names.len()];

    for m in scanner.acc.find_overlapping_iter(&lower) {
        let pattern = m.pattern().as_usize();
        if scanner.whole_word[pattern] {
            let before = lower[..m.start()].chars().next_back();
            let after = lower[m.end()..].chars().next();
            if !is_boundary(before) || !is_boundary(after) {
                continue;
            }
        }
        hits[scanner.canonical[pattern]] = true;
    }

    scanner
        .names
        .iter()
        .zip(hits)
        .filter(|(_, hit)| *hit)
        .map(|(name, _)| (*name).to_string())
        .collect()
}

/// Catalog skills mentioned by a posting, in catalog order. Case-insensitive
/// and boundary aware, so "algorithms"/"governance" never read as "Go".
/// Canonical names only — use `role_skills_aliased` for titles, where aliases
/// like "Node" or "ReactJS" are unambiguous.
pub fn role_skills(text: &str) -> Vec<String> {
    scan_skills(role_scanner(false), text)
}

/// Same scan, but also matching the catalog aliases. Used on job titles.
pub fn role_skills_aliased(text: &str) -> Vec<String> {
    scan_skills(role_scanner(true), text)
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
    fn role_skills_need_word_boundaries() {
        let hits = role_skills("algorithms, governance and trustworthy systems");
        assert!(!has(&hits, "Go"), "{hits:?}");
        assert!(!has(&hits, "Rust"), "{hits:?}");
    }

    #[test]
    fn role_skills_do_not_split_longer_names() {
        let hits = role_skills("We write JavaScript every day");
        assert!(has(&hits, "JavaScript"), "{hits:?}");
        assert!(!has(&hits, "Java"), "{hits:?}");

        let sql = role_skills("MySQL and PostgreSQL");
        assert!(!has(&sql, "SQL"), "{sql:?}");
        assert!(has(&sql, "MySQL") && has(&sql, "PostgreSQL"), "{sql:?}");
    }

    #[test]
    fn role_skills_match_punctuation_terms() {
        let hits = role_skills("C++ services with C# on .NET");
        assert!(has(&hits, "C++"), "{hits:?}");
        assert!(has(&hits, "C#"), "{hits:?}");
    }

    #[test]
    fn role_skills_use_canonical_names_only() {
        let hits = role_skills("golang microservices on k8s");
        assert!(!has(&hits, "Go"), "{hits:?}");
        assert!(!has(&hits, "Kubernetes"), "{hits:?}");
    }

    #[test]
    fn role_skills_find_known_stack() {
        let hits = role_skills("Senior role: TypeScript, React, PostgreSQL and Docker");
        for skill in ["TypeScript", "React", "PostgreSQL", "Docker"] {
            assert!(has(&hits, skill), "missing {skill} in {hits:?}");
        }
        assert!(!has(&hits, "Rust"), "{hits:?}");
    }
}
