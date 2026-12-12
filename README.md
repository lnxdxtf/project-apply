# Project Apply

App desktop **local-first** para descobrir vagas, pontuar o match com o seu currículo de 0 a 10
e acompanhar tudo em tempo real.

- **Frontend:** Vue 3 + TypeScript + Farm + **Tailwind CSS 4** (via `@tailwindcss/postcss`)
- **Design:** "Terminal Line" — dark, hairlines de 8%/18%, cor só em texto, tipografia
  Archivo condensada (`wdth 70`) + JetBrains Mono. UI em inglês; os anúncios ficam no idioma da fonte.
- **Compilador de SFC:** `@farmfe/js-plugin-vue` (compilador oficial `@vue/compiler-sfc`)
- **Backend:** Rust + Tauri v2
- **Banco:** SQLite local (criado automaticamente na primeira execução)
- **Worker:** roda junto com o app, com agenda configurável

> Nota: usamos o plugin JS de Vue, não o plugin Rust (`@farmfe/plugin-vue`/fervid).
> O fervid 2.0.1 não emite `patchFlag` em parte dos nós, então textos interpolados,
> listas e `v-model` paravam de atualizar sem reload.

## Como rodar

```bash
bun install
bun run app:dev     # app desktop em modo desenvolvimento
bun run build       # build do frontend
bun run typecheck   # checagem de tipos do frontend
```

Rodar só o frontend (com dados de demonstração, sem backend):

```bash
bun run dev         # http://localhost:1420
```

No modo web o app usa um backend de demonstração em memória (vagas, perfil, logs e
configurações), com settings/perfil persistidos em `localStorage` entre reloads.

Smoke test (navegador de verdade, sem baixar browser):

```bash
bun run smoke
```

Sobe o dev server e o Edge/Chrome headless se preciso, dirige o app via CDP e valida
navegação, reatividade, filtros, import de currículo e persistência. Screenshots em
`%TEMP%\opencode\smoke`.

Cargo:

```bash
cd src-tauri
cargo test          # testes de scoring / parsing
cargo check
```

## O que já funciona (MVP)
1. **SQLite automático** em `%APPDATA%\com.projectapply.desktop\project-apply.sqlite3`
   (migrações `CREATE TABLE IF NOT EXISTS` na inicialização).
2. **Worker embutido** que:
   - consulta as fontes habilitadas em paralelo;
   - normaliza, deduplica e grava as vagas;
   - pontua cada vaga de 0 a 10 e aplica os filtros must-have;
   - emite logs ao vivo (`worker-log`), resumo de ciclo (`worker-run`) e atualização de vagas.
3. **Agendador** com intervalo em minutos e `run_on_start`.
4. **Currículo:** importa PDF (extração de texto em Rust), lê a seção de skills do próprio CV,
   senioridade, anos de experiência, idiomas, e-mail, telefone e links. Também aceita texto
   colado. As skills podem ser editadas (add/remove) na mão, mas o app não sugere um catálogo.
   **CLEAR RESUME** apaga o perfil e o app segue buscando (score neutro). Settings e Profile
   têm **auto-save** com debounce; não existe botão SAVE.
5. **Filtros configuráveis:** somente remoto, termos obrigatórios, termos bloqueados,
   localizações aceitas, cargos bloqueados e score mínimo.
6. **Busca e filtros da lista:** status, score mínimo, gaps/cobertura, fontes
   (Ashby/Greenhouse/RemoteOK), data de publicação (24h/7d/30d), remote-only, keywords,
   blocked keywords (vermelho) e ordenação por score, data ou cobertura. Score mínimo e
   remote-only **abrem com os valores salvos em Settings** (e voltam a eles após salvar).
   A linha `BLOCKED` é local: dá para adicionar/remover na hora, sem gravar nos Settings, e
   volta ao salvo no próximo boot. Tudo isso é **visualização**: não altera o status salvo.
   Os chips de keyword são as **3 primeiras skills do currículo**; `+ KEYWORD` adiciona mais.
7. **UI:** lista de vagas com score, stacks detectadas, cobertura de skills na própria linha,
   status detalhado (not applied/applied/…), detalhamento do match com três blocos de skills
   (matched · gaps · outras skills do currículo), ações (abrir/favoritar/aplicado/dispensar),
   currículo, logs ao vivo e configurações em grid.
8. **Bandeja:** X esconde a janela e mantém o worker rodando; menu da bandeja com Show, Run
   worker now e Quit. Autostart opcional inicia escondido; single instance foca a janela atual.
9. **Janela própria:** `decorations: false` + titlebar do design (drag region, minimizar,
   maximizar, fechar) — sem a barra nativa do Windows.

## Fontes (v1, tudo API pública, sem login)

| Fonte | Endpoint | Config |
| --- | --- | --- |
| Ashby | `api.ashbyhq.com/posting-api/job-board/<slug>` | switch + presets + custom |
| Greenhouse | `boards-api.greenhouse.io/v1/boards/<token>/jobs?content=true` | presets + custom |
| Lever | `api.lever.co/v0/postings/<slug>?mode=json` | presets + custom |
| Workable | `apply.workable.com/api/v1/widget/accounts/<slug>?details=true` | presets + custom |
| RemoteOK | `remoteok.com/api?tags=<tag>` | liga/desliga + tags dos termos |
| Remotive | `remotive.com/api/remote-jobs` | liga/desliga |
| We Work Remotely | RSS `weworkremotely.com/categories/remote-programming-jobs.rss` | liga/desliga |
| Jobicy | `jobicy.com/api/v2/remote-jobs` | liga/desliga |
| **Wellfound** | páginas `/role/r/<slug>` + JSON-LD `JobPosting` da vaga | liga/desliga + roles dos termos |
| **Gupy** | `portal.gupy.io/job-search/term=<termo>?page=N` (`__NEXT_DATA__`) | liga/desliga + termos PT |
| **Programathor** | listagem `programathor.com.br/jobs?page=N` + página de detalhe | liga/desliga |
| **Himalayas** | `himalayas.app/jobs/api` (JSON, cursor) | liga/desliga |

Para achar o slug do Ashby: `https://jobs.ashbyhq.com/<slug>`.
Para Greenhouse: `https://boards.greenhouse.io/<token>`.
Para Lever/Workable: use **Add a company** em Settings → 01 SOURCES — o app testa o nome nos
quatro ATS e adiciona o board que responder.

Os boards vêm com um **catálogo de presets** (Ashby, Greenhouse, Lever e Workable). Todo preset
aparece no card: clicar **liga/desliga** e nunca apaga. Boards adicionados fora do catálogo ficam
em **CUSTOM** e podem ser removidos com `×`. O switch **ENABLED** do ATS desliga o grupo inteiro
sem apagar nada. Na primeira execução desta versão, o catálogo completo é ativado uma única vez;
depois disso o app respeita o que você desligou. O worker busca no máximo **8 fontes em paralelo**
para não estourar rate limit com muitos boards ativos.

**Brasil**: Gupy é o maior ATS do país — o worker consulta o portal público com os termos
traduzidos para PT (`desenvolvedor`, `engenheiro de software`, `backend`, `dados`…).
Programathor é um board brasileiro (listagem + detalhe). Himalayas é global; o adapter mantém só
vagas abertas para Brazil/LatAm/worldwide.

**Wellfound**: as páginas de função (`wellfound.com/role/r/<role>`) são SSR e expõem os links
`/jobs/<id>-<slug>`; cada vaga publica `schema.org/JobPosting`, lido pelo mesmo extrator da busca.
Os roles vêm do campo único de termos (`developer` → `software-engineer`, `backend developer` →
`backend-engineer`). A busca é limitada a 30 detalhes e 90s por ciclo (15s por request), com 300ms
entre páginas; falhas por role viram `warn` (a Wellfound pode bloquear via Cloudflare; as outras
fontes seguem).

**RemoteOK**: a API aceita uma tag por request. O adapter consulta uma tag por conceito
(`backend`, `front-end`, `full-stack`, `engineer`, `data`, `devops`, `ml`, `mobile`) e usa os
termos soltos como tags (`rust`, `node`, `typescript`), com limite de 8 e fallback para o feed
global quando nenhuma tag retorna vaga.

**Rate limit por fonte**: quando uma fonte responde HTTP 429, ela entra em cooldown de 45 min
(`meta.source_cooldown.<fonte>`) e é pulada nas rodadas seguintes com um `warn`, sem derrubar as
outras. O cooldown é limpo no primeiro fetch bem-sucedido.

Na primeira execução após esta versão, um filtro `locations_allowed` que contenha apenas
"BRAZIL" é ampliado para `brazil, brasil, latam, remote, anywhere, worldwide` (flag
`locations_broadened`), senão as vagas remotas globais seriam descartadas.

## Discovery (SerpAPI)

Camada opcional em **Settings → 04 DISCOVERY**:

- **Um campo único de termos** (`Search terms`) alimenta todas as fontes. O dicionário interno
  (`worker/terms.rs`) traduz cada termo para o formato da fonte:
  busca (1 representante por conceito), Gupy (variantes PT), Wellfound (role slug) e RemoteOK (tag).
  O preview no Settings mostra o que cada fonte vai receber. `developer`/`desenvolvedor` caem no
  mesmo conceito; `backend developer` → `backend`/`backend-engineer`.
- Os termos também **filtram todas as vagas** no ingest/rescore: passa quem tem qualquer termo
  (ou variante PT) no título/descrição; o resto vira `filtered_out` com motivo
  `outside search terms`. Lista vazia desliga a regra. Para CVs não-tech, edite os termos
  (`sales`, `account executive`, `marketing`…) e refine em FILTER RULES.
- Os termos (`terms` + `locations` + `query_domains`) geram as queries booleanas, uma por domínio:
  `site:jobs.lever.co ("rust" OR "typescript") ("brazil" OR "latam" OR "remote")`.
- Migração: as listas antigas de Gupy/Wellfound/override são fundidas no campo único, mantendo
  um representante por conceito (sem duplicar `developer`/`desenvolvedor`).
- `Advanced queries` substitui as queries geradas (migração copia as queries antigas para lá).
- **Provider único: SerpAPI** (250 buscas/mês grátis), manual por padrão. A chave fica no
  **Windows Credential Manager** (keychain), nunca no SQLite; o Settings só mostra
  `CONFIGURED`/`NOT SET` e permite colar, testar e remover. **TEST KEY** lê
  `serpapi.com/account` e mostra plano + buscas restantes.
- Consultas usam `gl=us`/`hl=en`: o Google Brasil retornava zero para páginas ATS em inglês.
- Só domínios da allowlist são abertos (Lever, Workable, SmartRecruiters, Recruitee, Teamtailor,
  Breezy, Jobvite, BambooHR, Personio, Pinpoint) — é onde as páginas publicam
  `schema.org/JobPosting` em JSON-LD, então o extrator funciona sem parser por site.
- LinkedIn, Indeed, Glassdoor e agregadores similares são descartados: além de violar ToS, não têm
  dado estruturado.
- Limites: `max_pages_per_cycle` (default 8), 1,2s entre queries e 300ms entre páginas.
- **Run with worker** (default `false`): com ele desligado a busca não entra nos ciclos
  automáticos. O botão **RUN DISCOVERY NOW** roda só a descoberta, criando a própria seção no log.
- **Erros da SerpAPI** (key inválida, cota esgotada) aparecem no log com a mensagem da API.
  Consultas sem resultado (“Google hasn't returned any results”) são tratadas como vazias e não
  interrompem as outras. Ao final de cada rodada, o log mostra o plano e quantas buscas restam.
- As fontes diretas (Lever/Workable/Remotive/WWR/Jobicy/Wellfound) seguem funcionando
  independentemente da busca.

## Auto-save

Settings e Profile salvam automaticamente **800 ms após a última mudança**, sem botão SAVE.
O indicador `AUTO-SAVE / SAVING… / SAVED` confirma. Mudanças que afetam vagas
(filters, scoring, search terms) disparam o rescore; schedule/sources/system/notifications
salvam sem rescore. No Profile, edições de contato não rescoram; skills/senioridade/raw text
rescoram. O `RESET` recarrega o último estado salvo. **RESET SETTINGS** (Maintenance) volta tudo
ao padrão dev-fullstack, mantém as vagas, reativa os 62 presets e recalcula — a chave SerpAPI
fica no keychain e não é tocada. Se o worker estiver rodando, o rescore entra numa fila e roda
assim que o ciclo terminar.

## Logs

O terminal agrupa as mensagens **por rodada do worker**:

- Cada execução gera uma seção `RUN #N` (colapsável, cabeçalho com o resumo do ciclo).
- Uma linha por fonte, criada como `fetching…` e atualizada em tempo real
  (`20 job(s) read · 3 new · 2 filtered`) — o banco guarda uma linha por `(run_id, scope)`.
- Ícones: `✓` sucesso, `✕` erro, `!` aviso, spinner ASCII enquanto `running`.
- Em erro a linha mantém o último texto, fica vermelha e a linha seguinte mostra o motivo.
- As 20 rodadas mais recentes ficam na tela; as antigas continuam no SQLite.

## Worker em tempo real

- O worker **insere por fonte**: assim que um pack termina (ex.: `gupy:desenvolvedor`), as vagas
  são deduplicadas, pontuadas e gravadas; o front recebe `jobs-updated` e as vagas aparecem sem
  esperar as outras fontes.
- Até 8 fontes buscam em paralelo; cada uma pode emitir progresso a cada ~25/50 vagas.
- O evento `worker-source` alimenta o **mini log de 3 linhas na topbar**, ao lado de `LOCAL DB`:
  fonte + `+N` inseridos (ou `ERR`). Clicar em qualquer linha abre **Logs**.
- `worker-progress` atualiza FETCHED/INSERTED/UPDATED/FILTERED/ERRORS da página Logs durante o
  ciclo, não só no fim.
- Os contadores principais usam `AnimatedNumber` (count-up de ~400 ms, respeita
  `prefers-reduced-motion`).
- A lista atualiza sozinha quando você está no topo; se estiver scrollado, os contadores mudam
  sem pular o scroll.

## Danger zone

Em **Settings → 08 DANGER ZONE**: apagar todas as vagas (exige digitar `DELETE`) e limpar o
histórico de logs. Perfil e configurações são preservados. Ao limpar vagas/logs, os totais do
WorkerCard e da página Logs zeram na hora.

Em **Settings → 07 MAINTENANCE**, **PURGE OUTSIDE TERMS** (digite `PURGE`) remove apenas as
vagas rejeitadas por `outside search terms`, preservando `applied`/`shortlisted`/`dismissed`.
Esse purge não roda automaticamente em autosave, boot ou ciclo.

## Segurança

- **Links de vaga:** só `http`/`https`; `file:`, `javascript:`, `data:` e URLs com credenciais
  são rejeitados pelo backend antes de chamar o opener do sistema.
- **CSP:** `tauri.conf.json` tem CSP restritiva em produção e `devCsp` separada para o Farm/HMR.
- **CV:** o import valida existência, extensão `.pdf`, tamanho máximo de 25 MB e canonicaliza o
  caminho.
- **Boards:** slugs seguem `^[A-Za-z0-9][A-Za-z0-9._-]{0,119}$`; `/`, `?`, `%` e espaços são
  rejeitados antes de entrar na URL do provider.
- **SerpAPI:** a chave fica no keychain do Windows, nunca no SQLite; erros de rede não incluem a
  URL com `api_key`.
- **Rescore:** settings/profile salvam na hora, mas o rescore espera o ciclo terminar (fila)
  para não misturar regras antigas com novas.
- **Auditoria:** `bun audit` está limpo para runtime (advisories restantes são dev-only);
  `cargo audit` pode ser rodado com `cargo install cargo-audit && cargo audit`.
- **Distribuição:** o app não tem auto-update nem code signing configurados; o instalador NSIS
  é manual.

## Bandeja, autostart e notificações

- **X** esconde a janela; o worker continua rodando. Para encerrar, use **Quit** no menu da
  bandeja (clique esquerdo mostra a janela; o menu tem `Show Project Apply`, `Run worker now` e
  `Quit`).
- **Single instance**: abrir o exe de novo foca a janela existente; não cria um segundo worker.
- **Launch at login** (Settings → 06 BACKGROUND, default ligado): inicia direto na bandeja com
  `--hidden`, sem abrir a janela.
- **Desktop notifications**: quando um ciclo insere vaga que passa no score **e** no coverage
  mínimos (quando configurado), envia uma notificação agregada (`N role(s) discovered`, até 3
  vagas) e toca o `notification.wav` pelo próprio app. `MAX/DAY` limita quantas notificações por
  dia (default 6; 0 = ilimitado). Só funciona com o app aberto/na bandeja. O botão
  **TEST NOTIFICATION** (Settings → 06) valida som e toast.
- **Ícone da notificação**: o plugin do Tauri só registra o AppUserModelID fora de
  `target/debug|release`. Rodando o app **instalado** (NSIS), o toast usa o ícone do app; o exe
  de desenvolvimento mostra o ícone genérico do PowerShell.
- **Descobertas desde a última visita**: banner `+N ROLES DISCOVERED SINCE YOUR LAST VISIT`
  (baseado em `first_seen_at`, ou seja, o que o worker achou). `SHOW` entra em uma view isolada
  (status ALL, sem outros filtros) e `CLEAR` restaura a view anterior; `MARK SEEN` zera e grava
  a visita em `meta.last_visit_at`.

Boards grandes (Greenhouse ~3,6 MB) fazem retry automático com backoff e timeout de 60s.

## Como o score é calculado

```
score = 10 × fit × stack^curva
```

- **stack** (0..1): fração das **skills que a vaga pede** que estão no seu CV. O léxico técnico
  lê o título e o texto do anúncio (`Vue`, `Node.js`, `NuxtJS`, `Prisma`, `PostgreSQL`,
  `Kubernetes`, `Terraform`…). Para vagas dev há um piso: `stack = 0.25 + 0.75 × cobertura`.
  Assim uma vaga com ~40% dos requisitos já passa de 5; vagas fora da área não recebem o piso.
- **fit** (0..1): média ponderada de cargo (mesma área 2.5 · tech adjacente 1.8 · fora 0.5),
  senioridade (igual 1.5 · 1 nível 1.0 · 2 níveis 0.4), remoto (1.0 / 0.35) e recência
  (≤3d 1.0 · ≤7d 0.85 · ≤14d 0.65 · ≤30d 0.45 · antiga 0.25). Pesos em
  **Settings → 05 SCORING** (defaults 2.5 / 1.5 / 1 / 1).
- **curva**: **0.70 suave (default)** · 0.85 equilibrado · 1.00 estrito.

As famílias (engenharia, vendas, marketing, design, produto, suporte, finanças, jurídico,
recruiting, etc.) são inferidas do **texto do CV + skills**, não de um catálogo fixo. Um cargo
tech sem família reconhecida não zera: fica no neutro (1.8). Cargos não-tech sem match ficam em
0.5, em vez de 0.

**Stacks evitadas** (Settings → 05): skill citada no título e ausente do CV → stack 0; só no
corpo → stack −30%. **Vagas sem nível** contam como mid por default.

Sem currículo importado o score é neutro (5.0) e isso fica explícito na UI e nos logs.

Vagas que falham em um filtro viram `filtered_out` com o motivo salvo. A exceção é
**`outside search terms`**: elas são descartadas no ingest (e as antigas são apagadas no rescore),
exceto vagas com status manual (`applied`/`shortlisted`/`dismissed`).

## Status e filtros

`filtered_out` significa **rejeitada pelas regras salvas** em Settings → 03 FILTER RULES: remote
only, localizações aceitas, keywords/títulos bloqueados ou score abaixo do mínimo. A aba
**FILTERED** mostra essas vagas e o tooltip dela traz o breakdown por regra (location / remote /
keywords / title / score).

O card **IN VIEW** mostra o total que casa com os filtros atuais (ex.: `200 OF 937`). Na linha, o
status aparece curto (`NOT APPLIED`, `APPLIED`, `SHORTLISTED`, `DISMISSED`) em todas as vagas,
inclusive nas filtradas. Vagas `filtered_out` ganham fundo sólido **`#390009`** e chips neutros
transparentes no canto inferior direito, um por regra (`OUT-LOCATION`, `OUT-SCORE`, `OUT-REMOTE`,
`OUT-KEYWORD`, `OUT-TITLE`, `OUT-OTHER`), lado a lado; acima de três aparece `+N`. O código de
barras determinístico fica sempre por último, à direita.

Cores de leitura: **AVG SCORE** (hero e strip) fica verde >7, azul ≥5 e vermelho <5; a idade de
cada vaga fica verde ≤24h, azul ≤7d, amarela ≤21d e vermelha >21d. Barcodes decorativos (seeds
únicos) aparecem também no topbar, headers, cards de stats, seções de Settings, runs do log,
worker e banner de descobertas.

A barra da lista (`MIN SCORE · VIEW`, `REMOTE ONLY · VIEW`, `BLOCKED`, status, data, fontes,
keywords e busca) é só visualização: ela filtra a consulta e **não** reclassifica nada. Score
mínimo e remote-only abrem com os valores de Settings e voltam a eles após salvar. A linha
`BLOCKED` mostra as keywords bloqueadas em vermelho; adicionar/remover ali vale só para a sessão
(não grava nos Settings). Ao abrir **FILTERED**, esses gates são limpos para mostrar todas as
rejeitadas e restaurados ao sair. Para mudar o que é descartado, use as regras em Settings e
salve — o app rescoreia e atualiza os cards.

O chip **WEB** agrega todos os boards de empresa (`lever`, `ashby`, `greenhouse`, `workable`) mais
os jobs descobertos pela busca; os chips individuais continuam filtrando cada board. Em **todas**
as linhas com empresa, a coluna de origem mostra o board/source em cima e a empresa embaixo
(`LEVER` / `AnyCompany`, `GUPY` / `3corações`): **verde** para boards, **azul** para os demais
sources e **amarelo** para a empresa. Jobs `web` têm o ATS derivado do host da URL; quando não é
um board conhecido, a coluna mostra `WEB`. No desktop a empresa sai da linha de metadados; no
mobile ela continua ali, já que o bloco direito é oculto.

## Lista e scroll infinito

- 50 vagas por página; um `IntersectionObserver` (600px de antecedência) carrega a próxima
  quando o fim se aproxima.
- Barra de 3px entre a lista e o rodapé mostra `carregadas / total`; quando acaba, vira
  `END OF LIST · N ROLES`.
- Rodapé: `150 LOADED OF 510 · SORT: SCORE ↓`.
- Filtros de visualização: status, score mínimo, **gaps ≤ N**, **cobertura ≥ X%**, data, fontes,
  keywords, busca e remote-only. O sort inclui `COVERAGE ↓` (melhor stack primeiro).
- `NEWEST`/`OLDEST` usam `posted_at` (fallback `first_seen_at`), e a coluna de idade mostra a
  mesma data — nada de ordenar por `last_seen_at` (que muda a cada ciclo).
- A ordenação inclui `id` como desempate para a paginação não duplicar linhas com score igual.
- Mudar filtro/busca/ordenação reseta para a primeira página e volta ao topo.

## Cobertura de skills

Cada vaga guarda no `match_data`:
- **role_skills**: skills que a vaga pede, extraídas do título + texto com o léxico técnico;
- **matched**: skills pedidas que estão no CV;
- **gap_skills**: skills pedidas que **não** estão no CV;
- **missing_skills**: skills do CV que a vaga não cita;
- **coverage** = matched / skills pedidas pela vaga.

A linha mostra `72% · 7/10 MATCHED · 3 GAPS`; a sidebar repete `7 OF 10 REQUESTED SKILLS ON
YOUR CV` e lista os nomes dos gaps. O scan usa fronteira de palavra ("Go" não casa com
"algorithms", "Java" não casa com "JavaScript") e canonicaliza aliases (`Node` → `Node.js`,
`NuxtJS` → `Nuxt`, `postgres` → `PostgreSQL`). Se o anúncio não tiver skill reconhecida, a
cobertura é escondida em vez de mostrar `0/0`.

## Estrutura

```
src/                      # Vue 3 + TS
src/App.vue               # shell: topbar sticky + views + toast + boot
src/style.css             # Tailwind 4 (@import) + @theme tokens + classes do design
src/components/           # AppTopbar, TopbarSourceLog, StatsStrip, AnimatedNumber,
                          # FilterBar, JobRow, MatchBreakdown, WorkerCard, LogTerminal
src/views/                # JobsView, ProfileView, SettingsView, LogsView
src/lib/api.ts            # wrappers de invoke()
src/lib/store.ts          # estado reativo + eventos do Tauri (única fonte de lógica)
src/lib/demo.ts           # backend de demonstração (modo web) + persistência local
scripts/smoke.ts          # E2E via CDP (Edge/Chrome headless)
scripts/cdp.ts            # driver CDP sem dependências
src-tauri/src/
  db.rs                   # schema SQLite + consultas
  worker/mod.rs           # ciclo, agendador, logs
  worker/sources.rs       # Ashby / Greenhouse / RemoteOK
  score.rs                # pontuação e filtros
  profile.rs              # parsing de PDF/currículo + catálogo de skills
  text.rs                 # HTML -> texto (entidades duplas inclusas)
  commands.rs             # comandos expostos ao frontend
```

## Design (Terminal Line)

- Tokens em `@theme` (`src/style.css`): `ink`, `surface`, `raised`, `paper`, `muted`,
  `dim`, `lime`, `blue`, `err`. Hairlines via `border-white/8` e `/18`.
- Sem sombras, gradientes, glow ou cantos arredondados (>2px). Botão primário = branco com texto preto.
- Lime e blue só como cor de texto. `AÇÕES` ficam no corpo do accordion — nunca dentro do `<summary>`.
- `prefers-reduced-motion` respeitado no pulse do LIVE e nas transições.
- `data-testid` estável em todas as peças usadas pelo smoke test.

## Próximos passos (fora do MVP)

- Score por LLM opcional (com chave do usuário) + geração de cover letter.
- Aplicação via ATS (Greenhouse/Lever/Ashby) e envio por e-mail quando o anúncio tiver contato.
- Mais fontes: Lever, Workable, Remotive, We Work Remotely.
- Deduplicação entre fontes (mesma vaga em boards diferentes).
