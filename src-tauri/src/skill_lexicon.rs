//! Tech skill lexicon used to read *job postings*.
//!
//! The CV keeps its own skills section (see `profile::detect_skills`); this
//! catalog exists so a posting can name a skill the CV does not have. That is
//! what makes real gaps possible.

use std::collections::HashMap;
use std::sync::OnceLock;

use aho_corasick::AhoCorasick;

/// (canonical name, [aliases]) — order is preserved in the UI.
pub const JOB_SKILLS: &[(&str, &[&str])] = &[
    ("Rust", &["rust", "rustlang"]),
    ("TypeScript", &["typescript"]),
    ("JavaScript", &["javascript", "ecmascript"]),
    ("Python", &["python"]),
    (
        "Go",
        &[
            "golang",
            "go developer",
            "go engineer",
            "go backend",
            "go services",
            "go microservices",
            "experience with go",
            "experience in go",
            "using go",
            "with go",
        ],
    ),
    ("Java", &["java"]),
    ("Kotlin", &["kotlin"]),
    ("Swift", &["swift"]),
    ("C++", &["c++", "cpp"]),
    ("C#", &["c#", "csharp", ".net core", "dotnet", ".net"]),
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
    ("Nuxt", &["nuxt", "nuxt.js", "nuxtjs"]),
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
    ("Farm", &["farmfe"]),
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
    (
        "REST",
        &[
            "rest api",
            "rest apis",
            "restful",
            "rest endpoint",
            "rest endpoints",
        ],
    ),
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
    ("DynamoDB", &["dynamodb"]),
    ("Cassandra", &["cassandra"]),
    ("Oracle", &["oracle db", "oracle database"]),
    ("SQL Server", &["sql server", "mssql"]),
    ("Prisma", &["prisma"]),
    ("Drizzle", &["drizzle"]),
    ("SQLx", &["sqlx"]),
    ("Diesel", &["diesel"]),
    ("SeaORM", &["sea-orm", "seaorm"]),
    ("Cargo", &["cargo", "cargo test"]),
    ("BullMQ", &["bullmq"]),
    ("Docker", &["docker"]),
    ("Kubernetes", &["kubernetes", "k8s"]),
    ("Terraform", &["terraform"]),
    ("Terragrunt", &["terragrunt"]),
    ("Ansible", &["ansible"]),
    ("Podman", &["podman"]),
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
    ("Jenkins", &["jenkins"]),
    ("Observability", &["observability", "monitoring"]),
    ("Prometheus", &["prometheus"]),
    ("Grafana", &["grafana"]),
    ("OpenTelemetry", &["opentelemetry", "otel"]),
    ("Sentry", &["sentry"]),
    ("Datadog", &["datadog"]),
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
    (
        "RAG",
        &[
            "retrieval augmented generation",
            "rag pipeline",
            "rag system",
        ],
    ),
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
    ("Spark", &["pyspark", "apache spark"]),
    ("dbt", &["dbt"]),
    ("MLflow", &["mlflow"]),
    ("Snowflake", &["snowflake"]),
    ("Databricks", &["databricks"]),
    ("Jest", &["jest"]),
    ("Vitest", &["vitest"]),
    ("Playwright", &["playwright"]),
    ("Cypress", &["cypress"]),
    ("Pytest", &["pytest"]),
    ("TDD", &["tdd", "test driven development"]),
    ("BDD", &["bdd", "behavior driven development"]),
    ("Tauri", &["tauri"]),
    ("Electron", &["electron"]),
    ("React Native", &["react native"]),
    ("Flutter", &["flutter"]),
    ("Capacitor", &["capacitor", "capacitorjs"]),
    ("Android", &["android"]),
    ("iOS", &["ios"]),
    ("Unity", &["unity"]),
    ("Figma", &["figma"]),
    ("Design Systems", &["design system", "design systems"]),
    ("Design Patterns", &["design pattern", "design patterns"]),
    ("Clean Architecture", &["clean architecture"]),
    ("SOLID", &["solid"]),
    ("DDD", &["domain driven design", "ddd"]),
    ("BFF", &["backend for frontend", "bff layer", "bff service"]),
    ("Serverless", &["serverless"]),
    ("Event-driven", &["event-driven", "event driven"]),
    ("i18n", &["i18n", "internationalization", "localization"]),
    ("Microservices", &["microservice", "microservices"]),
    ("Monorepo", &["monorepo"]),
    ("Turborepo", &["turborepo"]),
    ("Nx", &["nx monorepo", "nx workspace", "nrwl nx"]),
    ("Agile", &["agile"]),
    ("Scrum", &["scrum"]),
    ("Kanban", &["kanban"]),
    ("Jira", &["jira"]),
    ("Git", &["git"]),
];

struct Scanner {
    acc: AhoCorasick,
    /// Pattern index -> index in `JOB_SKILLS`.
    canonical: Vec<usize>,
    names: Vec<&'static str>,
    /// Word-like patterns need a boundary check; punctuation terms do not.
    whole_word: Vec<bool>,
}

/// Short canonical names that are common English words. Only their aliases are
/// scanned, so "go above" or "the rest" do not become Go/REST gaps.
const WEAK_CANONICAL: &[&str] = &["Go", "REST", "Spark", "Base", "Farm", "RAG", "BFF", "Nx"];

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn push_pattern(
    patterns: &mut Vec<String>,
    canonical: &mut Vec<usize>,
    whole_word: &mut Vec<bool>,
    text: &str,
    index: usize,
) {
    let lower = text.trim().to_lowercase();
    if lower.is_empty() {
        return;
    }
    whole_word.push(
        lower
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-'),
    );
    patterns.push(lower);
    canonical.push(index);
}

fn scanner() -> &'static Scanner {
    static SCANNER: OnceLock<Scanner> = OnceLock::new();
    SCANNER.get_or_init(|| {
        let names: Vec<&'static str> = JOB_SKILLS.iter().map(|(name, _)| *name).collect();
        let mut patterns: Vec<String> = Vec::new();
        let mut canonical: Vec<usize> = Vec::new();
        let mut whole_word: Vec<bool> = Vec::new();
        for (index, (name, aliases)) in JOB_SKILLS.iter().enumerate() {
            if !WEAK_CANONICAL.contains(name) {
                push_pattern(&mut patterns, &mut canonical, &mut whole_word, name, index);
            }
            for alias in aliases.iter() {
                push_pattern(&mut patterns, &mut canonical, &mut whole_word, alias, index);
            }
        }
        let acc = AhoCorasick::new(patterns).expect("valid skill patterns");
        Scanner {
            acc,
            canonical,
            names,
            whole_word,
        }
    })
}

fn normalize_skill(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn alias_map() -> &'static HashMap<String, &'static str> {
    static MAP: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = HashMap::new();
        for (name, aliases) in JOB_SKILLS {
            map.insert(normalize_skill(name), *name);
            for alias in aliases.iter() {
                map.insert(normalize_skill(alias), *name);
            }
        }
        map
    })
}

/// Canonical name for a CV skill, when the lexicon knows it.
pub fn canonicalize(skill: &str) -> Option<&'static str> {
    alias_map().get(&normalize_skill(skill)).copied()
}

/// All canonical skills mentioned in a text, in lexicon order.
pub fn extract(text: &str) -> Vec<String> {
    let scanner = scanner();
    let lower = text.to_lowercase();
    let mut hits = vec![false; scanner.names.len()];

    for matched in scanner.acc.find_overlapping_iter(&lower) {
        let pattern = matched.pattern().as_usize();
        if scanner.whole_word[pattern] {
            let before_ok = lower[..matched.start()]
                .chars()
                .next_back()
                .map(|c| !is_word_char(c))
                .unwrap_or(true);
            let after_ok = lower[matched.end()..]
                .chars()
                .next()
                .map(|c| !is_word_char(c))
                .unwrap_or(true);
            if !before_ok || !after_ok {
                continue;
            }
        }
        hits[scanner.canonical[pattern]] = true;
    }

    scanner
        .names
        .iter()
        .enumerate()
        .filter(|(index, _)| hits[*index])
        .map(|(_, name)| (*name).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(items: &[String], value: &str) -> bool {
        items.iter().any(|item| item == value)
    }

    #[test]
    fn extracts_canonical_skills_from_a_posting() {
        let text = "Lead Developer (Vue.js, Node.js, TypeScript, NuxtJS). \
                    Requirements: Prisma, GraphQL, TypeORM, AWS, PostgreSQL, Docker, \
                    Kubernetes (K8s), Terraform, GitLab CI, Ansible, Podman, TDD.";
        let hits = extract(text);
        for skill in [
            "Vue",
            "Node.js",
            "TypeScript",
            "Nuxt",
            "Prisma",
            "GraphQL",
            "AWS",
            "PostgreSQL",
            "Docker",
            "Kubernetes",
            "Terraform",
            "GitLab CI",
            "Ansible",
            "Podman",
            "TDD",
        ] {
            assert!(has(&hits, skill), "missing {skill} in {hits:?}");
        }
    }

    #[test]
    fn canonicalizes_cv_spellings() {
        assert_eq!(canonicalize("Node"), Some("Node.js"));
        assert_eq!(canonicalize("Node.js"), Some("Node.js"));
        assert_eq!(canonicalize("Vue.js"), Some("Vue"));
        assert_eq!(canonicalize("NuxtJS"), Some("Nuxt"));
        assert_eq!(canonicalize("Github Actions"), Some("GitHub Actions"));
        assert_eq!(canonicalize("drizzle"), Some("Drizzle"));
        assert_eq!(canonicalize("sea-orm"), Some("SeaORM"));
        assert_eq!(canonicalize("cargo test"), Some("Cargo"));
        assert_eq!(canonicalize("unknown thing"), None);
    }

    #[test]
    fn word_boundaries_avoid_substrings() {
        let hits = extract("algorithms, governance and trustworthy systems");
        assert!(!has(&hits, "Go"), "{hits:?}");
        assert!(!has(&hits, "Rust"), "{hits:?}");
        assert!(!has(&hits, "Java"), "{hits:?}");
    }

    #[test]
    fn weak_canonical_terms_do_not_match_prose() {
        let hits = extract(
            "Based in Brazil. Base salary. Our server farm. The rest of the team. \
             A rag. Bff. Nx.",
        );
        for skill in ["Base", "Farm", "REST", "RAG", "BFF", "Nx"] {
            assert!(!has(&hits, skill), "{skill} false positive: {hits:?}");
        }

        let hits = extract(
            "Base chain, farmfe, retrieval augmented generation, \
             backend for frontend, nx monorepo",
        );
        for skill in ["Base", "Farm", "RAG", "BFF", "Nx"] {
            assert!(has(&hits, skill), "missing {skill} in {hits:?}");
        }
    }
}
