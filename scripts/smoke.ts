/**
 * Smoke test do frontend em modo web (dados de demonstração).
 *
 *   bun run smoke
 *
 * Sobe o dev server e o Edge headless se necessário, dirige o app via CDP
 * e valida navegação, reatividade, filtros e persistência local.
 * Screenshots em %TEMP%\opencode\smoke.
 */
import { existsSync, mkdirSync } from 'node:fs';
import { Cdp } from './cdp';

const BASE = process.env.SMOKE_URL ?? 'http://localhost:1420';
const PORT = Number(process.env.SMOKE_CDP_PORT ?? 9222);
const SHOTS = process.env.SMOKE_SHOTS ?? `${process.env.TEMP ?? '.'}\\opencode\\smoke`;
mkdirSync(SHOTS, { recursive: true });

const problems: string[] = [];

function check(name: string, ok: boolean, detail = '') {
  console.log(`[${ok ? 'PASS' : 'FAIL'}] ${name}${detail ? ` — ${detail}` : ''}`);
  if (!ok) problems.push(`${name}${detail ? ` — ${detail}` : ''}`);
}

async function httpOk(url: string) {
  try {
    const r = await fetch(url);
    return r.ok;
  } catch {
    return false;
  }
}

function killTree(proc: ReturnType<typeof Bun.spawn> | null) {
  if (!proc) return;
  try {
    if (process.platform === 'win32') {
      Bun.spawnSync(['taskkill', '/PID', String(proc.pid), '/T', '/F'], {
        stdout: 'ignore',
        stderr: 'ignore',
      });
    } else {
      proc.kill();
    }
  } catch {
    /* ignore */
  }
}

async function ensureServer() {
  if (await httpOk(`${BASE}/`)) return null;
  console.log('starting dev server…');
  const proc = Bun.spawn(['bun', 'run', 'dev'], { stdout: 'ignore', stderr: 'ignore' });
  for (let i = 0; i < 100; i++) {
    if (await httpOk(`${BASE}/`)) return proc;
    await Bun.sleep(300);
  }
  throw new Error('dev server did not start in 30s');
}

async function ensureBrowser() {
  if (await httpOk(`http://127.0.0.1:${PORT}/json/version`)) return null;
  const candidates = [
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  ];
  const bin = candidates.find((p) => existsSync(p));
  if (!bin) throw new Error('Edge/Chrome not found for the smoke test');
  console.log('launching headless browser…');
  const proc = Bun.spawn(
    [
      bin,
      '--headless=new',
      '--disable-gpu',
      '--no-first-run',
      '--no-default-browser-check',
      `--remote-debugging-port=${PORT}`,
      `--user-data-dir=${SHOTS}\\profile`,
      'about:blank',
    ],
    { stdout: 'ignore', stderr: 'ignore' }
  );
  for (let i = 0; i < 150; i++) {
    if (await httpOk(`http://127.0.0.1:${PORT}/json/version`)) return proc;
    await Bun.sleep(200);
  }
  throw new Error('browser did not open the debug port');
}

const server = await ensureServer();
let browserProc: ReturnType<typeof Bun.spawn> | null = null;
let cdp: Cdp;
try {
  browserProc = await ensureBrowser();
  cdp = await Cdp.connect(PORT);
} catch (err) {
  killTree(server);
  killTree(browserProc);
  console.error(`smoke setup failed: ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}

const STORAGE_KEY = 'project-apply-demo-v2';

const setViewport = (width: number, height: number) =>
  cdp.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });

const byTestId = (id: string) => `[data-testid="${id}"]`;

try {
  await cdp.openPage(BASE, { width: 1440, height: 900 });
  await cdp.waitFor('document.querySelector(".app") ?? document.querySelector("[data-testid=app-topbar]")');

  // Deterministic start: drop any state left by a previous run.
  await cdp.eval(`localStorage.removeItem(${JSON.stringify(STORAGE_KEY)})`);
  await cdp.eval('location.reload()');
  await Bun.sleep(1200);
  await cdp.waitForSelector(byTestId('app-topbar'));

  // ------------------------------------------------------------------ jobs
  check('jobs view mounts', (await cdp.count(byTestId('view-jobs'))) > 0);
  const jobCards = await cdp.count('[data-testid^="job-row-"]');
  check('job rows rendered', jobCards > 0, `${jobCards} rows`);
  check('stats strip renders', (await cdp.count(byTestId('stat-total'))) === 1);
  const avg = (await cdp.text(byTestId('avg-score'))) ?? '';
  check('avg score is shown', /\d\.\d/.test(avg), avg.replace(/\s+/g, ' ').trim());
  const avgValue = Number(avg.replace(/[^0-9.]/g, ''));
  const expectedTone = avgValue > 7 ? 'text-lime' : avgValue >= 5 ? 'text-blue' : 'text-err';
  const avgClass = await cdp.eval<string>(`document.querySelector('[data-testid="avg-score"]').className`);
  const statAvgClass = await cdp.eval<string>(
    `document.querySelector('[data-testid="stat-avg-score"] b')?.className ?? ''`
  );
  check(
    'avg score color follows the value',
    avgClass.includes(expectedTone) && statAvgClass.includes(expectedTone),
    `value=${avgValue} tone=${expectedTone}`
  );

  const newBanner = ((await cdp.text(byTestId('new-since-banner'))) ?? '').replace(/\s+/g, ' ').trim();
  check(
    'new since banner renders',
    (await cdp.count(byTestId('new-since-banner'))) === 1 &&
      newBanner.includes('4 ROLES DISCOVERED'),
    newBanner
  );
  await cdp.click(byTestId('new-since-toggle'));
  await Bun.sleep(600);
  check(
    'discovered view isolates the new rows',
    (await cdp.count('[data-testid^="job-row-"]')) === 4,
    `${await cdp.count('[data-testid^="job-row-"]')} rows`
  );
  check(
    'discovered view selects all statuses',
    (await cdp.eval<string>(`document.querySelector('[data-testid="filter-all"]').className`)).includes(
      'text-lime'
    )
  );
  await cdp.click(byTestId('new-since-toggle'));
  await Bun.sleep(600);
  check(
    'clearing the discovered view restores the previous filters',
    (await cdp.count('[data-testid^="job-row-"]')) === 2
  );
  await cdp.click(byTestId('new-since-seen'));
  await Bun.sleep(600);
  check('mark seen clears the new since banner', (await cdp.count(byTestId('new-since-banner'))) === 0);

  await cdp.click(byTestId('min-score-tick-8'));
  await Bun.sleep(500);
  const minScore = (await cdp.text(byTestId('min-score-value')))?.trim();
  check('min score meter updates', minScore === '8.0', `value=${minScore}`);
  const filteredCards = await cdp.count('[data-testid^="job-row-"]');
  check('min score filters the list', filteredCards < jobCards, `${jobCards} -> ${filteredCards}`);
  const viewAt8 = await cdp.eval<string>(
    `document.querySelector('[data-testid="stat-in-view"] b')?.textContent ?? ''`
  );
  check('in view card follows the min score', viewAt8.trim() === '1', `view=${viewAt8}`);
  await cdp.click(byTestId('min-score-tick-8'));
  await Bun.sleep(500);
  check('min score resets to zero', (await cdp.text(byTestId('min-score-value')))?.trim() === '0.0');
  const viewReset = await cdp.eval<string>(
    `document.querySelector('[data-testid="stat-in-view"] b')?.textContent ?? ''`
  );
  check('in view resets with the filters', viewReset.trim() === '2', `view=${viewReset}`);

  await cdp.fill(byTestId('search-input'), 'linear');
  await Bun.sleep(700);
  const searchCards = await cdp.count('[data-testid^="job-row-"]');
  check('search filters the list', searchCards > 0 && searchCards < jobCards, `${searchCards} rows with "linear"`);
  await cdp.fill(byTestId('search-input'), '');
  await Bun.sleep(500);

  // status filter
  await cdp.click(byTestId('filter-all'));
  await Bun.sleep(500);
  const totalRows = await cdp.count('[data-testid^="job-row-"]');
  await cdp.click(byTestId('filter-filtered_out'));
  await Bun.sleep(400);
  const filteredOnly = await cdp.count('[data-testid^="job-row-"]');
  check('status filter works', filteredOnly > 0 && filteredOnly < totalRows, `${filteredOnly} filtered rows`);
  const filteredBg = await cdp.eval<string>(
    `getComputedStyle(document.querySelector('[data-testid^="job-row-"] summary')).backgroundColor`
  );
  check('filtered rows use the solid red background', filteredBg === 'rgb(57, 0, 9)', filteredBg);
  await cdp.click(byTestId('filter-new'));
  await Bun.sleep(400);

  // accordion
  await cdp.click('[data-testid^="job-row-"] summary');
  await Bun.sleep(300);
  check('job detail opens', (await cdp.count('details[open]')) === 1);
  check(
    'match breakdown renders inside the open row',
    (await cdp.count('details[open] [data-testid="match-breakdown"]')) === 1
  );
  const breakdown = ((await cdp.text('details[open] [data-testid="match-breakdown"]')) ?? '').toUpperCase();
  check(
    'breakdown shows stack and fit',
    breakdown.includes('STACK') && breakdown.includes('FIT'),
    breakdown.replace(/\s+/g, ' ').trim()
  );
  check('stack tags render in rows', (await cdp.count(byTestId('job-stacks'))) > 0);
  check(
    'status detail renders in rows',
    ((await cdp.text(byTestId('job-status-detail'))) ?? '').length > 0
  );
  await cdp.screenshot(`${SHOTS}\\01-jobs-1440.png`);

  // sources: explicit selection, not "all looks selected"
  await cdp.click(byTestId('filter-all'));
  await Bun.sleep(500);
  const allRows = await cdp.count('[data-testid^="job-row-"]');
  check('all sources selected by default', (await cdp.eval<string>(`document.querySelector('[data-testid="source-all"]').getAttribute('aria-pressed')`)) === 'true');

  const ageClasses = await cdp.eval<string[]>(
    `Array.from(document.querySelectorAll('[data-testid="job-age"]')).map((el) => el.className)`
  );
  check(
    'job age uses the age color scale',
    ageClasses.some((value) => value.includes('text-lime')) &&
      ageClasses.some((value) => value.includes('text-err')),
    ageClasses.join(' | ')
  );
  const seeds = await cdp.eval<string[]>(
    `Array.from(document.querySelectorAll('[data-testid="job-barcode"][data-seed], [data-testid="barcode"][data-seed]')).map((el) => el.getAttribute('data-seed'))`
  );
  check(
    'every barcode has a unique seed',
    seeds.length > jobCards && new Set(seeds).size === seeds.length,
    `${seeds.length} seeds`
  );

  await cdp.click(byTestId('source-remoteok'));
  await Bun.sleep(500);
  const remoteokRows = await cdp.count('[data-testid^="job-row-"]');
  check('source filter narrows the list', remoteokRows === 1 && allRows > 1, `${allRows} -> ${remoteokRows}`);
  check(
    'source chip reflects the selection',
    (await cdp.eval<string>(`document.querySelector('[data-testid="source-remoteok"]').getAttribute('aria-pressed')`)) === 'true' &&
      (await cdp.eval<string>(`document.querySelector('[data-testid="source-all"]').getAttribute('aria-pressed')`)) === 'false'
  );
  await cdp.click(byTestId('source-all'));
  await Bun.sleep(500);
  check('source filter resets to all', (await cdp.count('[data-testid^="job-row-"]')) === allRows);
  check(
    'new sources appear in the filter',
    (await cdp.count(byTestId('source-lever'))) === 1 &&
      (await cdp.count(byTestId('source-workable'))) === 1 &&
      (await cdp.count(byTestId('source-remotive'))) === 1 &&
      (await cdp.count(byTestId('source-weworkremotely'))) === 1 &&
      (await cdp.count(byTestId('source-jobicy'))) === 1 &&
      (await cdp.count(byTestId('source-wellfound'))) === 1
  );

  await cdp.click(byTestId('source-web'));
  await Bun.sleep(500);
  const webRows = await cdp.count('[data-testid^="job-row-"]');
  check(
    'web filter aggregates company boards',
    webRows === 3 && webRows < allRows,
    `${allRows} -> ${webRows}`
  );
  check(
    'board rows show ATS and company stacked',
    (await cdp.count(byTestId('job-board'))) > 0 &&
      (await cdp.count(byTestId('job-company'))) === (await cdp.count(byTestId('job-board')))
  );
  await cdp.click(byTestId('source-all'));
  await Bun.sleep(500);

  await cdp.click(byTestId('date-24h'));
  await Bun.sleep(500);
  const recentRows = await cdp.count('[data-testid^="job-row-"]');
  check('date filter drops old postings', recentRows === allRows - 1, `${allRows} -> ${recentRows}`);
  await cdp.click(byTestId('date-all'));
  await Bun.sleep(500);

  // sort: 4 directions
  await cdp.click(byTestId('sort-newest'));
  await Bun.sleep(500);
  const firstScore = (await cdp.text('[data-testid^="job-row-"] [data-testid="job-score"]'))?.trim();
  check('sort by newest works', firstScore === '2.1', `first score=${firstScore}`);

  await cdp.click(byTestId('sort-oldest'));
  await Bun.sleep(500);
  const oldestScore = (await cdp.text('[data-testid^="job-row-"] [data-testid="job-score"]'))?.trim();
  check('sort by oldest works', oldestScore === '4.5', `first score=${oldestScore}`);

  await cdp.click(byTestId('sort-score_asc'));
  await Bun.sleep(500);
  const lowestScore = (await cdp.text('[data-testid^="job-row-"] [data-testid="job-score"]'))?.trim();
  check('sort by lowest score works', lowestScore === '2.1', `first score=${lowestScore}`);

  await cdp.click(byTestId('sort-score_desc'));
  await Bun.sleep(500);
  const bestScore = (await cdp.text('[data-testid^="job-row-"] [data-testid="job-score"]'))?.trim();
  check('sort by highest score works', bestScore === '8.4', `first score=${bestScore}`);

  // remote-only in the filter bar is a view filter (the saved rule lives in Settings)
  check(
    'remote-only view starts from settings',
    (await cdp.eval<string>(`document.querySelector('[data-testid="remote-only-toggle"]').getAttribute('aria-pressed')`)) === 'false'
  );
  const rowsWithRemoteOff = await cdp.count('[data-testid^="job-row-"]');
  await cdp.click(byTestId('remote-only-toggle'));
  await Bun.sleep(600);
  const rowsWithRemoteOn = await cdp.count('[data-testid^="job-row-"]');
  check(
    'remote-only view hides onsite rows',
    rowsWithRemoteOn <= rowsWithRemoteOff,
    `${rowsWithRemoteOff} -> ${rowsWithRemoteOn}`
  );
  await cdp.click(byTestId('remote-only-toggle'));
  await Bun.sleep(600);
  check(
    'remote-only view can be turned off',
    (await cdp.count('[data-testid^="job-row-"]')) === rowsWithRemoteOff
  );

  // keywords: clicking toggles colour but the chip keeps its position
  await cdp.fill(byTestId('keyword-input'), 'linear');
  await cdp.click(byTestId('keyword-add'));
  await Bun.sleep(700);
  check('keyword chip appears', (await cdp.count(byTestId('keyword-chip-linear'))) === 1);
  const keywordRows = await cdp.count('[data-testid^="job-row-"]');
  check('keyword filters the list', keywordRows < allRows, `${allRows} -> ${keywordRows}`);
  const chipLeftBefore = await cdp.eval<number>(
    `document.querySelector('[data-testid="keyword-chip-linear"]').getBoundingClientRect().left`
  );
  await cdp.click(byTestId('keyword-chip-linear'));
  await Bun.sleep(600);
  check('keyword chip stays in place after toggling', (await cdp.count(byTestId('keyword-chip-linear'))) === 1);
  const chipLeftAfter = await cdp.eval<number>(
    `document.querySelector('[data-testid="keyword-chip-linear"]').getBoundingClientRect().left`
  );
  check('keyword chip order is stable', Math.abs(chipLeftAfter - chipLeftBefore) < 1, `${chipLeftBefore} -> ${chipLeftAfter}`);
  check(
    'keyword chip dims when inactive',
    (await cdp.eval<string>(`document.querySelector('[data-testid="keyword-chip-linear"]').getAttribute('aria-pressed')`)) === 'false'
  );
  await cdp.click(byTestId('filter-new'));
  await Bun.sleep(500);

  // blocked keywords: seeded from Settings, editable locally only
  check('blocked keywords render from settings', (await cdp.count(byTestId('blocked-chip-php'))) === 1);
  await cdp.click(byTestId('blocked-chip-php'));
  await Bun.sleep(500);
  check('blocked keyword can be removed locally', (await cdp.count(byTestId('blocked-chip-php'))) === 0);
  await cdp.fill(byTestId('blocked-input'), 'Elixir');
  await cdp.click(byTestId('blocked-add'));
  await Bun.sleep(500);
  check('blocked keyword can be added locally', (await cdp.count(byTestId('blocked-chip-elixir'))) === 1);

  // -------------------------------------------------------------- profile
  await cdp.click(byTestId('nav-profile'));
  await cdp.waitForSelector(byTestId('view-profile'));
  check('profile view mounts', (await cdp.count(byTestId('view-profile'))) === 1);

  await cdp.click(byTestId('toggle-paste'));
  await Bun.sleep(200);
  await cdp.fill(
    byTestId('paste-input'),
    'Gabriel Teste\nSenior Software Engineer\nSKILLS\nRust, TypeScript, Vue, Tauri, Docker\nEXPERIENCE\n6 years of experience\nEnglish'
  );
  await cdp.click(byTestId('save-pasted-text'));
  await Bun.sleep(1000);

  check('profile created from pasted text', (await cdp.eval<string>(`document.querySelector('[data-testid="profile-name"]')?.value ?? ''`)) !== '');
  const counter = (await cdp.text(byTestId('skills-counter'))) ?? '';
  check('skills counter shows N skills', /^\d+ SKILLS$/.test(counter.trim()) && counter.trim().startsWith('5'), counter.trim());

  const skillsBefore = await cdp.count('[data-testid="skills-detected"] .dk-chip-lime');
  check('detected skills come from the CV section', skillsBefore === 5, `${skillsBefore} skills`);

  await cdp.fill(byTestId('skill-input'), 'Elixir');
  await cdp.click(byTestId('skill-add'));
  await Bun.sleep(300);
  const skillsAfter = await cdp.count('[data-testid="skills-detected"] .dk-chip-lime');
  check('skill added without reload', skillsAfter === skillsBefore + 1, `${skillsBefore} -> ${skillsAfter}`);

  await cdp.click(byTestId('toggle-raw'));
  await Bun.sleep(300);
  const raw = (await cdp.text(byTestId('raw-text'))) ?? '';
  check('raw text opens with content', raw.includes('Gabriel'), `${raw.length} chars`);
  await Bun.sleep(1100);
  check('profile autosaves', ((await cdp.text(byTestId('profile-autosave'))) ?? '').trim() === 'SAVED');
  await cdp.screenshot(`${SHOTS}\\02-profile-1440.png`);

  // skills sidebar: matched / gaps / other, now that a resume exists
  await cdp.click(byTestId('nav-jobs'));
  await cdp.waitForSelector(byTestId('view-jobs'));
  await cdp.click(byTestId('filter-all'));
  await Bun.sleep(400);

  // keyword chips are the first three CV skills; the earlier "linear" pin stays
  check(
    'keyword filter samples 3 profile skills',
    (await cdp.count(byTestId('keyword-chip-rust'))) === 1 &&
      (await cdp.count(byTestId('keyword-chip-typescript'))) === 1 &&
      (await cdp.count(byTestId('keyword-chip-vue'))) === 1 &&
      (await cdp.count(byTestId('keyword-chip-tauri'))) === 0
  );

  const badgeTexts = async (id: string) =>
    cdp.eval<string[]>(
      `[...document.querySelectorAll('[data-testid="job-row-${id}"] [data-testid="job-filter-badge"]')].map((el) => el.textContent.trim())`
    );
  const ashbyBadges = await badgeTexts('demo-ashby-staff-backend');
  const pmBadges = await badgeTexts('demo-remoteok-pm');
  check(
    'filter badges show every rule',
    ashbyBadges.includes('OUT-REMOTE') &&
      ashbyBadges.includes('OUT-SCORE') &&
      pmBadges.includes('OUT-SCORE'),
    `${ashbyBadges.join('+')} / ${pmBadges.join('+')}`
  );
  check(
    'barcode is the last corner element',
    await cdp.eval<boolean>(`(() => {
      const corner = document.querySelector('[data-testid="job-row-demo-ashby-staff-backend"] [data-testid="job-corner"]');
      const children = [...(corner?.children ?? [])];
      const badge = children.findIndex((el) => el.getAttribute('data-testid') === 'job-filter-badge');
      const barcode = children.findIndex((el) => el.getAttribute('data-testid') === 'job-barcode');
      return badge >= 0 && barcode > badge;
    })()`)
  );
  const filteredStatus = (
    (await cdp.text('[data-testid="job-row-demo-ashby-staff-backend"] [data-testid="job-status-detail"]')) ?? ''
  ).trim();
  check('filtered rows keep the applied status', filteredStatus === 'NOT APPLIED', filteredStatus);
  const barcodes = await cdp.count(byTestId('job-barcode'));
  const rowCount = await cdp.count('[data-testid^="job-row-"]');
  check('every row carries a barcode', barcodes === rowCount, `${barcodes} barcodes / ${rowCount} rows`);
  const newStatus = (
    (await cdp.text('[data-testid="job-row-demo-linear-fullstack"] [data-testid="job-status-detail"]')) ?? ''
  ).trim();
  check('status shows only the label', newStatus === 'NOT APPLIED', newStatus);

  const setFilter = async (testid: string, value: string) => {
    await cdp.eval(
      `(() => { const el = document.querySelector('[data-testid="${testid}"]'); if (!el) return; el.value = ${JSON.stringify(
        value
      )}; el.dispatchEvent(new Event('change', { bubbles: true })); })()`
    );
    await Bun.sleep(600);
  };
  await setFilter('max-gaps-input', '1');
  const gapRows = await cdp.count('[data-testid^="job-row-"]');
  check('max gaps filters the list', gapRows === 2, `${gapRows} rows`);
  await setFilter('min-coverage-input', '70');
  const coverageRows = await cdp.count('[data-testid^="job-row-"]');
  check('coverage filter narrows the list', coverageRows === 1, `${coverageRows} rows`);
  await setFilter('min-coverage-input', '');
  await setFilter('max-gaps-input', '');
  check('gap/coverage filters reset', (await cdp.count('[data-testid^="job-row-"]')) === 4);
  await cdp.click(byTestId('sort-coverage'));
  await Bun.sleep(500);
  const coverageFirst = (await cdp.text('[data-testid^="job-row-"] [data-testid="job-score"]'))?.trim();
  check('coverage sort puts the best stack first', coverageFirst === '8.4', `first=${coverageFirst}`);
  await cdp.click(byTestId('sort-score_desc'));
  await Bun.sleep(400);

  await cdp.eval(
    `document.querySelector('[data-testid="job-row-demo-gitlab-backend"] summary')?.click()`
  );
  await Bun.sleep(500);
  const gitlabRow = '[data-testid="job-row-demo-gitlab-backend"]';
  check(
    'skill gaps render',
    (await cdp.count(`${gitlabRow} [data-testid="skills-gaps"]`)) === 1
  );
  const gapText = ((await cdp.text(`${gitlabRow} [data-testid="skills-gaps"]`)) ?? '').toUpperCase();
  check('gap chips list role tech', gapText.includes('POSTGRESQL'), gapText.replace(/\s+/g, ' ').trim());
  check(
    'matched skills render',
    (await cdp.count(`${gitlabRow} [data-testid="skills-matched"]`)) === 1
  );
  check(
    'other skills render',
    (await cdp.count(`${gitlabRow} [data-testid="skills-other"]`)) === 1
  );

  const rowCoverage =
    ((await cdp.text(`${gitlabRow} [data-testid="job-coverage"]`)) ?? '').replace(/\s+/g, ' ').trim();
  check(
    'row shows coverage badge',
    /\d+%/.test(rowCoverage) &&
      /\d+\/\d+ MATCHED/.test(rowCoverage) &&
      rowCoverage.includes('GAPS'),
    rowCoverage
  );
  const sidebarCoverage = (await cdp.text(`${gitlabRow} [data-testid="coverage-value"]`))?.trim() ?? '';
  check(
    'sidebar coverage matches the row',
    sidebarCoverage === (rowCoverage.match(/\d+%/) ?? [''])[0],
    `row=${rowCoverage} sidebar=${sidebarCoverage}`
  );
  await cdp.click(byTestId('filter-all'));
  await Bun.sleep(300);
  check(
    'coverage hides when the posting has no recognized skills',
    (await cdp.count('[data-testid="job-row-demo-remoteok-pm"] [data-testid="job-coverage"]')) === 0
  );
  const viewCard = ((await cdp.text(byTestId('stat-in-view'))) ?? '').toUpperCase();
  check(
    'in view card shows the current total',
    viewCard.includes('IN VIEW') && /OF \d+/.test(viewCard),
    viewCard.replace(/\s+/g, ' ').trim()
  );
  const listEnd = ((await cdp.text(byTestId('list-end'))) ?? '').toUpperCase();
  check('list ends with a marker', listEnd.includes('END OF LIST'), listEnd.replace(/\s+/g, ' ').trim());
  check('progress bar hides when everything is loaded', (await cdp.count(byTestId('load-progress'))) === 0);
  await cdp.screenshot(`${SHOTS}\\02b-skills-sidebar.png`);

  // clear the resume: profile goes blank and the app keeps searching without it
  await cdp.click(byTestId('nav-profile'));
  await cdp.waitForSelector(byTestId('view-profile'));
  await cdp.click(byTestId('profile-clear'));
  await Bun.sleep(150);
  await cdp.click(byTestId('profile-clear'));
  await Bun.sleep(1200);
  const clearName = (await cdp.eval<string>(`document.querySelector('[data-testid="profile-name"]')?.value ?? ''`)) ?? '';
  const clearSkills =
    (await cdp.count(byTestId('skills-counter'))) === 1
      ? ((await cdp.text(byTestId('skills-counter'))) ?? '').trim()
      : '0 SKILLS';
  check(
    'resume clears to an empty profile',
    clearName === '' && clearSkills === '0 SKILLS',
    `name="${clearName}" skills="${clearSkills}"`
  );
  await cdp.click(byTestId('nav-jobs'));
  await Bun.sleep(700);
  const neutralScore = (await cdp.text('[data-testid^="job-row-"] [data-testid="job-score"]'))?.trim();
  check(
    'jobs keep working without a resume',
    (await cdp.count(byTestId('no-profile-banner'))) === 1 && neutralScore === '5.0',
    `score=${neutralScore}`
  );

  // ------------------------------------------------------------- settings
  await cdp.click(byTestId('nav-settings'));
  await cdp.waitForSelector(byTestId('view-settings'));
  check('settings view mounts', (await cdp.count(byTestId('view-settings'))) === 1);
  check(
    'new feeds and boards render',
    (await cdp.count(byTestId('remotive-toggle'))) === 1 &&
      (await cdp.count(byTestId('weworkremotely-toggle'))) === 1 &&
      (await cdp.count(byTestId('jobicy-toggle'))) === 1 &&
      (await cdp.count(byTestId('lever-add'))) === 1 &&
      (await cdp.count(byTestId('workable-add'))) === 1 &&
      (await cdp.count(byTestId('company-detect'))) === 1
  );
  check(
    'ats boards have enable switches',
    (await cdp.count(byTestId('ashby-toggle'))) === 1 &&
      (await cdp.count(byTestId('greenhouse-toggle'))) === 1 &&
      (await cdp.count(byTestId('lever-toggle'))) === 1 &&
      (await cdp.count(byTestId('workable-toggle'))) === 1
  );
  check(
    'search terms note says they filter every source',
    ((await cdp.text(byTestId('section-sources'))) ?? '').toUpperCase().includes('ALSO FILTERS EVERY SOURCE')
  );
  check('scoring section renders', (await cdp.count(byTestId('section-scoring'))) === 1);
  check('background section renders', (await cdp.count(byTestId('section-background'))) === 1);
  check(
    'discovery key renders without a provider switch',
    (await cdp.count(byTestId('serpapi-key'))) === 1 &&
      (await cdp.count(byTestId('serpapi-test'))) === 1 &&
      (await cdp.count(byTestId('search-provider-serpapi'))) === 0 &&
      (await cdp.count(byTestId('search-provider-duckduckgo'))) === 0
  );
  check(
    'wellfound source renders',
    (await cdp.count(byTestId('wellfound-toggle'))) === 1 &&
      (await cdp.count(byTestId('wellfound-use-global'))) === 0 &&
      (await cdp.count(byTestId('wellfound-add'))) === 0
  );
  check('gupy source has its own switch', (await cdp.count(byTestId('gupy-toggle'))) === 1);
  check(
    'terms live inside the sources section',
    (await cdp.eval<string>(
      `String(!!document.querySelector('[data-testid="section-sources"] [data-testid="search-term-add"]'))`
    )) === 'true' &&
      (await cdp.eval<string>(
        `String(!!document.querySelector('[data-testid="section-sources"] [data-testid="source-terms-preview"]'))`
      )) === 'true'
  );
  check(
    'sections are wrapped with the accent border',
    (await cdp.count('[data-testid="section-sources"].dk-section')) === 1 &&
      (await cdp.count('[data-testid="section-filters"].dk-section')) === 1
  );
  const filtersText = ((await cdp.text(byTestId('section-filters'))) ?? '').toUpperCase();
  check('filter rules explain the persisted behaviour', filtersText.includes('RESCORE'), filtersText.slice(0, 60));
  check(
    'local blocked edits stay out of settings',
    (await cdp.count(byTestId('settings-blocked-php'))) === 1 &&
      (await cdp.count(byTestId('settings-blocked-elixir'))) === 0
  );
  check(
    'single term list has a source preview',
    (await cdp.count(byTestId('search-term-add'))) === 1 &&
      (await cdp.count(byTestId('source-terms-preview'))) === 1 &&
      (await cdp.count(byTestId('search-use-global'))) === 0
  );
  check(
    'generated queries preview renders',
    (await cdp.count('[data-testid="generated-query"]')) > 0
  );
  check(
    'autostart defaults on',
    (await cdp.eval<string>(
      `document.querySelector('[data-testid="autostart-toggle"]').getAttribute('aria-pressed')`
    )) === 'true'
  );
  check(
    'notifications default off',
    (await cdp.eval<string>(
      `document.querySelector('[data-testid="notifications-toggle"]').getAttribute('aria-pressed')`
    )) === 'false'
  );
  check(
    'notifications max/day renders',
    (await cdp.eval<string>(
      `document.querySelector('[data-testid="notify-max-day"]')?.value`
    )) === '6'
  );
  await cdp.click(byTestId('notifications-toggle'));
  await Bun.sleep(150);
  check('test notification button renders', (await cdp.count(byTestId('test-notification'))) === 1);
  const roleWeight = await cdp.eval<string>(
    `document.querySelector('[data-testid="weight-role"]').value`
  );
  check('fit weights default to 2.5', roleWeight === '2.5', roleWeight);

  await cdp.click(byTestId('stack-strict'));
  await Bun.sleep(150);
  check(
    'stack strictness preset switches',
    (await cdp.eval<string>(
      `document.querySelector('[data-testid="stack-strict"]').getAttribute('aria-pressed')`
    )) === 'true'
  );
  await cdp.fill(byTestId('avoid-stack-add'), 'PHP');
  await cdp.eval(`(() => {
    const el = document.querySelector('[data-testid="avoid-stack-add"]');
    el.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', bubbles: true }));
  })()`);
  await Bun.sleep(200);
  check('avoid stack chip appears', (await cdp.count(byTestId('avoid-stack-PHP'))) === 1);

  await cdp.fill(byTestId('interval-input'), '45');
  await cdp.click(byTestId('remoteok-toggle'));

  // presets are always rendered and toggle instead of deleting
  check(
    'preset boards render even when disabled',
    (await cdp.count(byTestId('ashby-openai'))) === 1 &&
      (await cdp.eval<string>(
        `document.querySelector('[data-testid="ashby-openai"]').getAttribute('aria-pressed')`
      )) === 'false'
  );
  await cdp.click(byTestId('ashby-openai'));
  await Bun.sleep(250);
  check(
    'clicking a preset enables it',
    (await cdp.eval<string>(
      `document.querySelector('[data-testid="ashby-openai"]').getAttribute('aria-pressed')`
    )) === 'true'
  );
  await cdp.click(byTestId('ashby-openai'));
  await Bun.sleep(250);
  check(
    'clicking again disables but keeps the preset',
    (await cdp.count(byTestId('ashby-openai'))) === 1 &&
      (await cdp.eval<string>(
        `document.querySelector('[data-testid="ashby-openai"]').getAttribute('aria-pressed')`
      )) === 'false'
  );
  await cdp.click(byTestId('ashby-openai'));
  await Bun.sleep(250);

  await cdp.fill(byTestId('ashby-add'), 'acme-jobs');
  await cdp.eval(`(() => {
    const el = document.querySelector('[data-testid="ashby-add"]');
    el.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', bubbles: true }));
  })()`);
  await Bun.sleep(250);
  check('custom board can be added', (await cdp.count(byTestId('ashby-acme-jobs'))) === 1);

  await cdp.click(byTestId('settings-min-score-tick-6'));
  await Bun.sleep(200);
  check('settings min score meter updates', (await cdp.text(byTestId('settings-min-score')))?.trim() === '6.0');

  await Bun.sleep(1200);
  check(
    'settings autosave replaces the save button',
    (await cdp.count(byTestId('settings-save'))) === 0 &&
      ((await cdp.text(byTestId('settings-autosave'))) ?? '').trim() === 'SAVED'
  );
  await cdp.screenshot(`${SHOTS}\\03-settings-1440.png`);

  // persistence through reload (demo backend keeps state in localStorage)
  await cdp.eval('location.reload()');
  await Bun.sleep(1500);
  await cdp.waitForSelector(byTestId('app-topbar'));
  await cdp.click(byTestId('nav-settings'));
  await Bun.sleep(400);
  const interval = await cdp.eval<string>(`document.querySelector('[data-testid="interval-input"]').value`);
  const presetOn = await cdp.eval<string>(
    `document.querySelector('[data-testid="ashby-openai"]').getAttribute('aria-pressed')`
  );
  const customBoard = await cdp.count(byTestId('ashby-acme-jobs'));
  check(
    'settings survive reload',
    interval === '45' && presetOn === 'true' && customBoard === 1,
    `interval=${interval} preset=${presetOn} custom=${customBoard}`
  );
  const strict = await cdp.eval<string>(
    `document.querySelector('[data-testid="stack-strict"]').getAttribute('aria-pressed')`
  );
  check(
    'scoring settings survive reload',
    strict === 'true' && (await cdp.count(byTestId('avoid-stack-PHP'))) === 1,
    `strict=${strict}`
  );
  check(
    'background settings survive reload',
    (await cdp.eval<string>(
      `document.querySelector('[data-testid="notifications-toggle"]').getAttribute('aria-pressed')`
    )) === 'true'
  );

  // view gates reset to the saved rules; FILTERED clears them and restores on exit
  await cdp.click(byTestId('nav-jobs'));
  await Bun.sleep(700);
  const seededAfterSave = (await cdp.text(byTestId('min-score-value')))?.trim();
  const remoteAfterSave = await cdp.eval<string>(
    `document.querySelector('[data-testid="remote-only-toggle"]').getAttribute('aria-pressed')`
  );
  check(
    'view resets to saved rules after save',
    seededAfterSave === '6.0' && remoteAfterSave === 'true',
    `min=${seededAfterSave} remote=${remoteAfterSave}`
  );
  await cdp.click(byTestId('filter-filtered_out'));
  await Bun.sleep(500);
  const filteredScore = (await cdp.text(byTestId('min-score-value')))?.trim();
  const filteredRemote = await cdp.eval<string>(
    `document.querySelector('[data-testid="remote-only-toggle"]').getAttribute('aria-pressed')`
  );
  check(
    'filtered clears the view gates',
    filteredScore === '0.0' &&
      filteredRemote === 'false' &&
      (await cdp.count(byTestId('blocked-chip-php'))) === 0,
    `min=${filteredScore} remote=${filteredRemote}`
  );
  await cdp.click(byTestId('filter-new'));
  await Bun.sleep(500);
  const restoredScore = (await cdp.text(byTestId('min-score-value')))?.trim();
  const restoredRemote = await cdp.eval<string>(
    `document.querySelector('[data-testid="remote-only-toggle"]').getAttribute('aria-pressed')`
  );
  check(
    'leaving filtered restores the view gates',
    restoredScore === '6.0' &&
      restoredRemote === 'true' &&
      (await cdp.count(byTestId('blocked-chip-php'))) === 1,
    `min=${restoredScore} remote=${restoredRemote}`
  );

  // ------------------------------------------------------------------ logs
  await cdp.click(byTestId('nav-logs'));
  await cdp.waitForSelector(byTestId('view-logs'));
  check('logs view mounts', (await cdp.count(byTestId('view-logs'))) === 1);
  check(
    'logs page does not scroll (terminal owns the scroll)',
    await cdp.eval<boolean>(
      'document.documentElement.scrollHeight <= document.documentElement.clientHeight + 1'
    )
  );
  const logLines = await cdp.count(byTestId('log-line'));
  check('logs render', logLines > 0, `${logLines} lines`);

  await cdp.click(byTestId('log-level-error'));
  await Bun.sleep(300);
  const errorLines = await cdp.count(byTestId('log-line'));
  check('log level filter works', errorLines <= logLines, `${errorLines} error lines`);
  await cdp.click(byTestId('log-level-all'));
  await Bun.sleep(200);

  const groupCount = () => cdp.count('[data-testid^="log-group-toggle-"]');
  const groupsBefore = await groupCount();
  await cdp.click(byTestId('logs-run-now'));
  await Bun.sleep(1500);
  const groupsAfter = await groupCount();
  check('logs create a new run section', groupsAfter > groupsBefore, `${groupsBefore} -> ${groupsAfter} runs`);

  // Topbar mini log: latest sources + click-through to Logs.
  await Bun.sleep(1100);
  const sourceLine = ((await cdp.text(byTestId('topbar-source-log-0'))) ?? '').toUpperCase();
  check(
    'topbar source log shows the latest source',
    sourceLine.includes('GUPY') || sourceLine.includes('ASHBY'),
    sourceLine
  );
  await cdp.click(byTestId('nav-jobs'));
  await Bun.sleep(250);
  await cdp.click(byTestId('topbar-source-log-0'));
  await Bun.sleep(350);
  check('topbar source log opens the logs view', (await cdp.count(byTestId('view-logs'))) === 1);

  // Collapsible sections: toggling the newest header hides its lines.
  const lastToggle = `[data-testid="log-group-toggle-run-${groupsAfter}"]`;
  const linesOpen = await cdp.count(byTestId('log-line'));
  await cdp.click(lastToggle);
  await Bun.sleep(250);
  const linesCollapsed = await cdp.count(byTestId('log-line'));
  check('run section collapses', linesCollapsed < linesOpen, `${linesOpen} -> ${linesCollapsed} lines`);
  await cdp.click(lastToggle);
  await Bun.sleep(250);

  // Force a small viewport on the terminal, add more logs and confirm autoscroll.
  await cdp.eval(`(() => {
    const el = document.querySelector('[data-testid="log-scroll"]');
    if (el) { el.style.minHeight = '0'; el.style.maxHeight = '100px'; }
  })()`);
  await cdp.click(byTestId('logs-run-now'));
  await Bun.sleep(1600);
  const autoscrolled = await cdp.eval<boolean>(`(() => {
    const el = document.querySelector('[data-testid="log-scroll"]');
    if (!el) return false;
    return el.scrollHeight > el.clientHeight && el.scrollTop + el.clientHeight >= el.scrollHeight - 2;
  })()`);
  check('terminal autoscrolls to the newest line', autoscrolled);
  await cdp.screenshot(`${SHOTS}\\04-logs-1440.png`);

  // ------------------------------------------------------------ responsive
  await cdp.click(byTestId('nav-jobs'));
  await Bun.sleep(300);
  await setViewport(1024, 768);
  await Bun.sleep(500);
  const overflow1024 = await cdp.eval<boolean>(
    'document.documentElement.scrollWidth > document.documentElement.clientWidth + 1'
  );
  check('no horizontal overflow at 1024', !overflow1024);
  await cdp.screenshot(`${SHOTS}\\05-jobs-1024.png`);

  await setViewport(1440, 900);
  await Bun.sleep(300);
  const overflow1440 = await cdp.eval<boolean>(
    'document.documentElement.scrollWidth > document.documentElement.clientWidth + 1'
  );
  check('no horizontal overflow at 1440', !overflow1440);

  // ------------------------------------------------------------- navigation
  for (const view of ['profile', 'settings', 'logs', 'jobs'] as const) {
    if (!(await cdp.click(byTestId(`nav-${view}`)))) problems.push(`nav: ${view} missing`);
    await Bun.sleep(200);
  }
  check(
    'headline follows the active tab',
    ((await cdp.text('h1')) ?? '').toUpperCase().includes('POSITIONS')
  );

  // Danger zone: typed confirmation wipes the stored jobs.
  await cdp.click(byTestId('nav-settings'));
  await Bun.sleep(400);
  await cdp.fill(byTestId('delete-jobs-confirm'), 'DELETE');
  await Bun.sleep(150);
  await cdp.click(byTestId('delete-jobs'));
  await Bun.sleep(900);
  await cdp.click(byTestId('nav-jobs'));
  await Bun.sleep(500);
  check('danger zone deletes all jobs', (await cdp.count(byTestId('jobs-empty'))) === 1);

  await cdp.click(byTestId('nav-logs'));
  await Bun.sleep(900);
  const workerJobs = ((await cdp.text(byTestId('worker-total-jobs'))) ?? '').trim();
  const cycleJobs = ((await cdp.text(byTestId('cycle-total-jobs'))) ?? '').trim();
  check(
    'logs total jobs zeroes after deleting jobs',
    workerJobs === '0' && cycleJobs === '0',
    `worker=${workerJobs} cycle=${cycleJobs}`
  );
} catch (err) {
  problems.push(`script error: ${err instanceof Error ? err.message : String(err)}`);
} finally {
  const noise = /favicon|Failed to load resource|net::ERR/i;
  const consoleIssues = cdp.console.filter((c) => !noise.test(c.text));
  const pageIssues = cdp.errors.filter((e) => !noise.test(e.text));

  console.log('\n--- console errors/warnings ---');
  console.log(consoleIssues.length ? consoleIssues.map((c) => `${c.type}: ${c.text}`).join('\n') : '(none)');
  console.log('\n--- page errors ---');
  console.log(pageIssues.length ? pageIssues.map((e) => e.text).join('\n') : '(none)');

  if (consoleIssues.length) problems.push(`${consoleIssues.length} console error/warning`);
  if (pageIssues.length) problems.push(`${pageIssues.length} page error`);

  await cdp.close();
  killTree(server);
  killTree(browserProc);

  console.log(`\n=== ${problems.length ? `${problems.length} issue(s)` : 'all good'} ===`);
  for (const p of problems) console.log(`- ${p}`);
  process.exit(problems.length ? 1 : 0);
}
