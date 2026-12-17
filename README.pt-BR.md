# Project Apply

**Descoberta de vagas local-first no desktop, com score baseado no seu currículo.**

Project Apply é um app desktop para Windows que coleta vagas de boards ATS e feeds públicos, pontua cada vaga contra o seu currículo e mantém o que é útil em um dashboard local. Sem conta, sem banco na nuvem e sem telemetria.

[English](README.md) | [Português](README.pt-BR.md)

![Status](https://img.shields.io/badge/status-em%20desenvolvimento-bff264)
![Tauri](https://img.shields.io/badge/Tauri-v2-24c8db)
![Rust](https://img.shields.io/badge/Rust-stable-b7410e)
![Vue](https://img.shields.io/badge/Vue-3-42b883)
![License](https://img.shields.io/badge/license-MIT-blue)

## Preview

![Detalhe da vaga com breakdown do score, skills encontradas e gaps nominais](docs/screenshots/02-job-detail-1440.png)

| Vagas | Perfil |
| --- | --- |
| [![Dashboard de vagas com filtros, scores e contadores ao vivo](docs/screenshots/01-jobs-1440.png)](docs/screenshots/01-jobs-1440.png) | [![Perfil com skills detectadas e sinal de match](docs/screenshots/03-profile-1440.png)](docs/screenshots/03-profile-1440.png) |
| **Configurações** | **Logs ao vivo** |
| [![Configurações com fontes e termos de busca](docs/screenshots/04-settings-1440.png)](docs/screenshots/04-settings-1440.png) | [![Telemetria do worker e logs do ciclo](docs/screenshots/05-logs-1440.png)](docs/screenshots/05-logs-1440.png) |

*Layout estreito (1024px):*

[![Layout de vagas em 1024px](docs/screenshots/06-jobs-1024.png)](docs/screenshots/06-jobs-1024.png)

## Por quê

Procurar vaga normalmente vira vinte abas, agregadores barulhentos e uma planilha. O Project Apply concentra o pipeline:

- puxa vagas de **62 boards ATS predefinidos** e feeds remotos públicos;
- lê o seu CV e extrai as skills que você realmente tem;
- pontua as skills que a **vaga pede**, não só palavras-chave genéricas;
- mostra os gaps reais por nome;
- roda de forma incremental, local, com contadores e logs ao vivo.

## Como funciona

```text
Boards ATS + feeds + discovery opcional via SerpAPI
        │
        ▼
normaliza → deduplica → pontua contra o CV → aplica filtros
        │
        ▼
SQLite local → dashboard ao vivo
```

- **Fontes:** Ashby, Greenhouse, Lever, Workable, Gupy, Wellfound, RemoteOK, Remotive, We Work Remotely, Jobicy, Programathor, Himalayas e discovery opcional via SerpAPI.
- **Worker:** roda dentro do app, busca até 8 fontes em paralelo, insere cada fonte assim que termina e transmite o progresso para a UI.
- **Score:** `10 × fit × stack^curva`. O `stack` é a fração das skills pedidas que estão no CV; vagas dev recebem um piso pequeno para um match razoável não sumir.
- **Gaps:** skills pedidas que não estão no CV, listadas por nome.
- **Armazenamento:** SQLite em `%APPDATA%\com.projectapply.desktop\project-apply.sqlite3`.
- **Segredos:** a chave SerpAPI fica no Windows Credential Manager, nunca no banco.

## Status de desenvolvimento

| Área | Status |
| --- | --- |
| App desktop (Tauri v2 + Vue 3) | ✅ |
| 62 presets de ATS + boards custom | ✅ |
| Import de CV (PDF / texto colado) | ✅ |
| Score, cobertura e gaps por vaga | ✅ |
| Worker incremental + eventos ao vivo | ✅ |
| Filtros, notificações, bandeja, autostart | ✅ |
| SQLite local, sem conta/nuvem | ✅ |
| Hardening de segurança (URL/CSP/CV/slug) | ✅ |
| CI, `cargo audit`, performance em lote | ✅ |
| Auto-update via GitHub Releases | ✅ |
| Servidor MCP para agentes de IA (stdio) | ✅ |
| Code signing | ⏳ certificado |

## Features

| Feature | Status |
| --- | --- |
| Discovery em ATS (Ashby, Greenhouse, Lever, Workable) | ✅ |
| Feeds remotos (RemoteOK, Remotive, WWR, Jobicy, Himalayas) | ✅ |
| Fontes Brasil (Gupy, Programathor) | ✅ |
| Wellfound role pages | ✅ |
| Discovery booleano opcional via SerpAPI | ✅ |
| Skills, senioridade, idiomas e contato do CV | ✅ |
| Score por vaga e gaps com nome | ✅ |
| View FILTERED com motivo por regra | ✅ |
| Logs, progresso e mini log de fontes ao vivo | ✅ |
| Notificações desktop com cap diário | ✅ |
| Bandeja, autostart e single instance | ✅ |
| Auto-update | ✅ (unsigned) |
| Servidor MCP para agentes (buscar, adicionar, curar, remover) | ✅ |
| Code signing | ⏳ certificado |
| Múltiplos perfis de CV | 🔜 |
| Busca full-text | 🔜 |
| Aplicações assistidas por IA | 🔜 |

## Download

Baixe o instalador mais recente para Windows em
[GitHub Releases](https://github.com/lnxdxtf/project-apply/releases/latest).
O build é sem assinatura, então o SmartScreen mostra um aviso até existir um
certificado. Cópias instaladas se atualizam pelas mesmas releases.

## Acesso de agentes (MCP)

O Project Apply inclui um servidor [MCP](https://modelcontextprotocol.io) local
via stdio, então qualquer agente compatível (OpenCode, Claude Code, Codex,
Cursor, ...) pode usar o banco local **sem API key**. Os agentes podem:

- buscar e ler vagas, stats, resumo do perfil e fontes;
- adicionar vagas encontradas fora do app — validadas, deduplicadas e pontuadas localmente;
- curar com status e notas;
- remover vagas permanentemente quando for pedido.

Os resultados são JSON, então cada cliente exibe do jeito dele. Ative em
**Settings → Background → Agent access (MCP)**; setup e permissões estão em
[docs/MCP.md](docs/MCP.md), com exemplos de OpenCode, Claude Desktop e Codex.
Fluxos completos (busca automatizada, candidatura com Browse, múltiplos agentes
e respostas padrão) estão em [docs/USE_CASES.md](docs/USE_CASES.md).

## Quick start

Pré-requisitos: Windows 10/11, WebView2, Rust stable, Bun e as dependências de build do Tauri.

```bash
bun install
bun run app:dev     # app desktop em desenvolvimento
bun run build       # build do frontend
bun run typecheck   # vue-tsc
bun run smoke       # E2E via CDP (Edge/Chrome headless)

cd src-tauri
cargo test
```

Gerar o instalador:

```bash
bun run app:build
```

## Contribuindo

Contribuições são bem-vindas, em português ou inglês.

- Abra uma issue para bugs, adaptadores de fonte, ideias de score ou docs.
- Faça fork, crie uma branch e abra um PR com uma descrição curta.
- Antes do PR: `cargo test`, `bun run typecheck`, `bun run smoke`.
- Use Conventional Commits (`feat:`, `fix:`, `docs:`…).
- Nunca commite CV, chaves de API ou o banco SQLite local.
- Correções de tradução no `README.pt-BR.md` são bem-vindas.

Veja [CONTRIBUTING.md](CONTRIBUTING.md) para o fluxo completo.

**OpenCode Agent:** este repositório está preparado para usar o [OpenCode Agent](https://github.com/apps/opencode-agent). Mencione `/opencode` ou `/oc` em uma issue ou PR para pedir explicação, implementação ou review. O workflow/API key entra na Fase 5.

## Segurança e privacidade

- Local-first: sem conta, sem telemetria, sem banco remoto.
- Links de vaga só abrem após validação `http(s)` no backend Rust.
- Import de PDF valida caminho, extensão e tamanho (máx. 25 MB).
- Slugs de board são validados antes de entrar na URL do provider.
- A chave opcional do SerpAPI fica no keychain do sistema.
- Vagas `outside search terms` são descartadas no ingest; o **PURGE OUTSIDE TERMS** explícito preserva applied/shortlisted/dismissed.
- O servidor MCP é stdio-only, desligado por padrão, controlado no Settings e nunca expõe contato/raw CV.

## Documentação

- [Arquitetura](docs/ARCHITECTURE.md)
- [Fontes e presets](docs/SOURCES.md)
- [Desenvolvimento](docs/DEVELOPMENT.md)
- [Release e auto-update](docs/RELEASE.md)
- [Servidor MCP](docs/MCP.md)
- [Casos de uso (OpenCode + Browse + Automations)](docs/USE_CASES.md)
- [Roadmap](docs/ROADMAP.md)

## Licença

[MIT](LICENSE) © 2026 Gabriel Michaliszen.
