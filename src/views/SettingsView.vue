<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from 'vue';

import SettingsSection from '../components/SettingsSection.vue';
import BarcodeMark from '../components/BarcodeMark.vue';

import { clearJobs, clearLogs, detectCompany, previewSourceTerms, rescoreAll, resetSettings, purgeOutsideTerms, runDiscovery, saveSettings, splitList, state, testNotification, clearSerpapiKey, saveSerpapiKey, serpapiKeyStatus, testSerpapiKey, notify, checkForUpdates, installUpdate, restartApp } from '../lib/store';
import {
  BOARD_PRESETS,
  BOARD_URL_PATTERNS,
  isAtsSource,
  isPreset,
  presetSlug,
  type AtsSource,
} from '../lib/boardPresets';
import type { Settings, SourceTermsPreview } from '../lib/types';

const deleteConfirm = ref('');
const deletingJobs = ref(false);
const resetConfirm = ref('');
const resettingSettings = ref(false);

async function handleResetSettings() {
  if (resetConfirm.value.trim().toUpperCase() !== 'RESET') return;
  resettingSettings.value = true;
  try {
    await resetSettings();
    reset();
    resetConfirm.value = '';
  } finally {
    resettingSettings.value = false;
  }
}

const purgeConfirm = ref('');
const purgingOutside = ref(false);

async function handlePurgeOutside() {
  if (purgeConfirm.value.trim().toUpperCase() !== 'PURGE') return;
  purgingOutside.value = true;
  try {
    await purgeOutsideTerms();
    purgeConfirm.value = '';
  } finally {
    purgingOutside.value = false;
  }
}

async function handleClearJobs() {
  if (deleteConfirm.value.trim().toUpperCase() !== 'DELETE') return;
  deletingJobs.value = true;
  try {
    await clearJobs();
    deleteConfirm.value = '';
  } finally {
    deletingJobs.value = false;
  }
}

const draft = reactive<Settings>({
  sources: {
    ashby: [],
    ashby_enabled: true,
    greenhouse: [],
    greenhouse_enabled: true,
    lever: [],
    lever_enabled: true,
    workable: [],
    workable_enabled: true,
    wellfound: true,
    gupy: true,
    remoteok: true,
    remotive: true,
    weworkremotely: true,
    jobicy: true,
    programathor: true,
    himalayas: true,
  },
  schedule: { interval_minutes: 120, run_on_start: true, max_jobs_per_source: 250 },
  filters: {
    remote_only: false,
    keywords_required: [],
    keywords_blocked: [],
    locations_allowed: [],
    min_score: 0,
    title_blocked: [],
  },
  search: {
    enabled: true,
    run_with_worker: false,
    terms: [],
    locations: [],
    query_domains: [],
    advanced_queries: [],
    domains: [],
    max_pages_per_cycle: 8,
  },
  scoring: {
    weight_role: 2.5,
    weight_seniority: 1.5,
    weight_remote: 1,
    weight_recency: 1,
    stack_curve: 0.85,
    avoid_stacks: [],
    unleveled_mid: true,
  },
  notifications: {
    enabled: false,
    min_score: 7,
    min_coverage_pct: 0,
    max_per_day: 6,
  },
  system: {
    autostart: true,
  },
  mcp: {
    enabled: false,
    allow_writes: true,
    max_upsert: 50,
    notify: true,
  },
});

const addInput = ref<Record<string, string>>({});
const saving = ref(false);
const autosave = ref<'idle' | 'saving' | 'saved'>('idle');
const hydrated = ref(false);
let hydrating = false;
let saveTimer: ReturnType<typeof setTimeout> | null = null;
let editVersion = 0;
const companyInput = ref('');
const findingBoard = ref(false);
const serpapiKey = ref('');
const serpapiConfigured = ref(false);
const serpapiStatus = ref<string>('');

async function refreshSerpapiStatus() {
  serpapiConfigured.value = await serpapiKeyStatus();
}

async function saveKey() {
  if (await saveSerpapiKey(serpapiKey.value)) {
    serpapiKey.value = '';
    await refreshSerpapiStatus();
    serpapiStatus.value = '';
  }
}

async function removeKey() {
  if (await clearSerpapiKey()) {
    serpapiKey.value = '';
    await refreshSerpapiStatus();
    serpapiStatus.value = '';
  }
}

async function testKey() {
  const status = await testSerpapiKey();
  serpapiStatus.value = status
    ? `${status.plan ?? 'plan'} · ${status.remaining ?? '?'} searches left`
    : 'test failed';
}

const sourcePreview = ref<SourceTermsPreview | null>(null);
let previewTimer: ReturnType<typeof setTimeout> | null = null;
function schedulePreview() {
  if (previewTimer) clearTimeout(previewTimer);
  previewTimer = setTimeout(async () => {
    sourcePreview.value = await previewSourceTerms(draft.search.terms);
  }, 200);
}
watch(() => [...draft.search.terms], schedulePreview, { immediate: true });

const generatedQueries = computed(() => {
  if (draft.search.advanced_queries.length) return draft.search.advanced_queries;
  const terms = (sourcePreview.value?.search ?? draft.search.terms)
    .map((term) => term.trim())
    .filter(Boolean);
  if (!terms.length) return [];
  const quote = (items: string[]) =>
    items.map((item) => `"${item.replace(/"/g, '')}"`).join(' OR ');
  const locations = draft.search.locations.map((l) => l.trim()).filter(Boolean);
  return draft.search.query_domains
    .map((domain) => domain.trim())
    .filter(Boolean)
    .map(
      (domain) =>
        `site:${domain} (${quote(terms)})${locations.length ? ` (${quote(locations)})` : ''}`
    );
});

refreshSerpapiStatus();

async function findBoard() {
  const name = companyInput.value.trim();
  if (!name) return;
  findingBoard.value = true;
  try {
    const board = await detectCompany(name);
    if (!board) return;
    const list = draft.sources[board.source];
    const slug = presetSlug(board.source, board.slug) ?? board.slug;
    if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,119}$/.test(slug)) {
      notify('error', `The detected board slug "${slug}" is invalid.`);
      return;
    }
    if (!list.some((entry) => entry.toLowerCase() === slug.toLowerCase())) {
      list.push(slug);
    }
    companyInput.value = '';
  } finally {
    findingBoard.value = false;
  }
}

function snapshot(): Settings {
  return JSON.parse(JSON.stringify(state.settings ?? draft)) as Settings;
}

function reset() {
  hydrating = true;
  const source = snapshot();
  Object.assign(draft, source);
  draft.sources = {
    ...source.sources,
    ashby: [...source.sources.ashby],
    greenhouse: [...source.sources.greenhouse],
    lever: [...source.sources.lever],
    workable: [...source.sources.workable],
  };
  draft.schedule = { ...source.schedule };
  draft.filters = {
    ...source.filters,
    keywords_required: [...source.filters.keywords_required],
    keywords_blocked: [...source.filters.keywords_blocked],
    locations_allowed: [...source.filters.locations_allowed],
    title_blocked: [...source.filters.title_blocked],
  };
  draft.search = {
    ...source.search,
    terms: [...source.search.terms],
    locations: [...source.search.locations],
    query_domains: [...source.search.query_domains],
    advanced_queries: [...source.search.advanced_queries],
    domains: [...source.search.domains],
  };
  draft.scoring = {
    ...source.scoring,
    avoid_stacks: [...source.scoring.avoid_stacks],
  };
  draft.notifications = { ...source.notifications };
  draft.system = { ...source.system };
  draft.mcp = { ...source.mcp };
  addInput.value = {};
  autosave.value = 'idle';
  void nextTick(() => {
    hydrating = false;
  });
}

watch(
  () => state.settings,
  (value) => {
    if (!hydrated.value && value) {
      reset();
      hydrated.value = true;
    }
  },
  { immediate: true }
);

const minScore = computed(() => draft.filters.min_score);

const weightTotal = computed(
  () =>
    draft.scoring.weight_role +
    draft.scoring.weight_seniority +
    draft.scoring.weight_remote +
    draft.scoring.weight_recency
);

const stackPresets = [
  { value: 0.7, label: 'SOFT' },
  { value: 0.85, label: 'BALANCED' },
  { value: 1, label: 'STRICT' },
] as const;

const atsCards: { source: AtsSource; enabledKey: `${AtsSource}_enabled`; title: string }[] = [
  { source: 'ashby', enabledKey: 'ashby_enabled', title: 'Ashby slugs' },
  { source: 'greenhouse', enabledKey: 'greenhouse_enabled', title: 'Greenhouse tokens' },
  { source: 'lever', enabledKey: 'lever_enabled', title: 'Lever slugs' },
  { source: 'workable', enabledKey: 'workable_enabled', title: 'Workable accounts' },
];

const fitWeights = [
  { key: 'weight_role', label: 'ROLE' },
  { key: 'weight_seniority', label: 'SENIORITY' },
  { key: 'weight_remote', label: 'REMOTE' },
  { key: 'weight_recency', label: 'RECENCY' },
] as const;

function setStackCurve(value: number) {
  draft.scoring.stack_curve = value;
}

function isStackCurve(value: number) {
  return Math.abs(draft.scoring.stack_curve - value) < 0.001;
}

function setMinScore(value: number) {
  draft.filters.min_score = minScore.value === value ? 0 : value;
}

function addItem(key: string, list: string[]) {
  const value = (addInput.value[key] ?? '').trim();
  if (!value) return;
  for (const item of splitList(value)) {
    const normalized = isAtsSource(key) ? presetSlug(key, item) ?? item : item;
    if (isAtsSource(key) && !/^[A-Za-z0-9][A-Za-z0-9._-]{0,119}$/.test(normalized)) {
      notify('error', `Invalid board slug "${item}". Use letters, numbers, . _ - only.`);
      continue;
    }
    if (!list.some((existing) => existing.toLowerCase() === normalized.toLowerCase())) {
      list.push(normalized);
    }
  }
  addInput.value[key] = '';
}

function removeItem(list: string[], item: string) {
  const index = list.indexOf(item);
  if (index >= 0) list.splice(index, 1);
}

function boardIsOn(source: AtsSource, slug: string) {
  return draft.sources[source].some(
    (entry) => entry.toLowerCase() === slug.toLowerCase()
  );
}

function toggleBoard(source: AtsSource, slug: string) {
  const list = draft.sources[source];
  const index = list.findIndex(
    (entry) => entry.toLowerCase() === slug.toLowerCase()
  );
  if (index >= 0) list.splice(index, 1);
  else list.push(slug);
}

function customBoards(source: AtsSource) {
  return draft.sources[source].filter((entry) => !isPreset(source, entry));
}

function enabledPresetCount(source: AtsSource) {
  return BOARD_PRESETS[source].filter((slug) => boardIsOn(source, slug)).length;
}

async function flushSave() {
  if (!hydrated.value) return;
  if (saving.value) {
    scheduleSave();
    return;
  }
  const version = editVersion;
  const snapshot = JSON.parse(JSON.stringify(draft)) as Settings;
  saving.value = true;
  autosave.value = 'saving';
  await saveSettings(snapshot, { silent: true });
  saving.value = false;
  autosave.value = 'saved';
  if (editVersion !== version) scheduleSave();
}

function scheduleSave() {
  if (!hydrated.value || hydrating) return;
  if (saveTimer) clearTimeout(saveTimer);
  autosave.value = 'idle';
  saveTimer = setTimeout(() => {
    saveTimer = null;
    void flushSave();
  }, 800);
}

watch(
  draft,
  () => {
    if (!hydrated.value || hydrating) return;
    editVersion += 1;
    scheduleSave();
  },
  { deep: true }
);
</script>

<template>
  <section aria-label="Settings" data-testid="view-settings">
    <div class="flex items-end justify-between gap-8 border-b border-white/8 pb-[22px] max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <div class="dk-eyebrow">MACHINE CONFIG // LOCAL</div>
        <h1 class="dk-h1">SETTINGS</h1>
        <p class="dk-sub">STORED IN SQLITE · AUTO-SAVED</p>
        <BarcodeMark seed="view:settings" testid="barcode" tone="text-white/15" class="mt-3" />
      </div>
      <div class="flex shrink-0 items-center gap-3 pb-1.5">
        <span
          class="font-mono text-[9.5px] uppercase tracking-[0.12em]"
          :class="autosave === 'saving' ? 'text-blue' : autosave === 'saved' ? 'text-lime' : 'text-dim'"
          data-testid="settings-autosave"
        >
          {{ autosave === 'saving' ? 'SAVING…' : autosave === 'saved' ? 'SAVED' : 'AUTO-SAVE' }}
        </span>
        <button type="button" class="dk-btn" data-testid="settings-reset" @click="reset">RESET</button>
      </div>
    </div>

    <!-- 01 SOURCES -->
    <SettingsSection index="01" title="SOURCES" accent="var(--color-lime)" testid="section-sources">

    <div class="grid grid-cols-2 gap-3 max-[1100px]:grid-cols-1">
      <div class="dk-group-label col-span-2 max-[1100px]:col-span-1">DISCOVERY QUERY</div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Search terms</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >ONE LIST · TRANSLATED PER SOURCE · ALSO FILTERS EVERY SOURCE</small
          >
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="term in draft.search.terms"
            :key="term"
            type="button"
            class="dk-chip dk-chip-lime"
            :data-testid="`search-term-${term}`"
            @click="removeItem(draft.search.terms, term)"
          >
            {{ term }} ×
          </button>
          <input
            v-model="addInput.term"
            class="dk-input w-[130px]"
            placeholder="+ TERM"
            data-testid="search-term-add"
            @keyup.enter="addItem('term', draft.search.terms)"
          />
        </div>
        <div class="flex flex-col gap-1 border-t border-white/8 pt-2" data-testid="source-terms-preview">
          <div v-if="sourcePreview" class="flex flex-col gap-1">
            <div class="flex gap-2 font-mono text-[10px]">
              <span class="w-[150px] shrink-0 uppercase tracking-[0.06em] text-dim">GUPY (PT)</span>
              <span class="min-w-0 break-words text-muted" data-testid="preview-gupy">{{
                sourcePreview.gupy.join(' · ') || '—'
              }}</span>
            </div>
            <div class="flex gap-2 font-mono text-[10px]">
              <span class="w-[150px] shrink-0 uppercase tracking-[0.06em] text-dim">WELLFOUND (ROLES)</span>
              <span class="min-w-0 break-words text-muted" data-testid="preview-wellfound">{{
                sourcePreview.wellfound.join(' · ') || '—'
              }}</span>
            </div>
            <div class="flex gap-2 font-mono text-[10px]">
              <span class="w-[150px] shrink-0 uppercase tracking-[0.06em] text-dim">REMOTEOK (TAGS)</span>
              <span class="min-w-0 break-words text-muted" data-testid="preview-remoteok">{{
                sourcePreview.remoteok.join(' · ') || '—'
              }}</span>
            </div>
          </div>
          <p v-else class="m-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
            TRANSLATION PREVIEW AVAILABLE IN THE DESKTOP APP
          </p>
        </div>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Query locations</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >OR-ED INTO EVERY GENERATED QUERY</small
          >
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="location in draft.search.locations"
            :key="location"
            type="button"
            class="dk-chip"
            :data-testid="`search-location-${location}`"
            @click="removeItem(draft.search.locations, location)"
          >
            {{ location }} ×
          </button>
          <input
            v-model="addInput.queryLocation"
            class="dk-input w-[130px]"
            placeholder="+ LOCATION"
            data-testid="search-location-add"
            @keyup.enter="addItem('queryLocation', draft.search.locations)"
          />
        </div>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Site filters</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >ONE QUERY PER DOMAIN · BECOMES site: IN THE SEARCH</small
          >
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="domain in draft.search.query_domains"
            :key="domain"
            type="button"
            class="dk-chip"
            :data-testid="`search-query-domain-${domain}`"
            @click="removeItem(draft.search.query_domains, domain)"
          >
            {{ domain }} ×
          </button>
          <input
            v-model="addInput.queryDomain"
            class="dk-input w-[170px]"
            placeholder="+ jobs.lever.co"
            data-testid="search-query-domain-add"
            @keyup.enter="addItem('queryDomain', draft.search.query_domains)"
          />
        </div>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Advanced queries</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >OPTIONAL · REPLACE THE GENERATED ONES</small
          >
        </div>
        <div class="flex flex-col gap-1.5">
          <div v-for="query in draft.search.advanced_queries" :key="query" class="flex items-start gap-2">
            <code class="min-w-0 flex-1 break-all font-mono text-[10.5px] text-muted">{{ query }}</code>
            <button
              type="button"
              class="dk-chip shrink-0 cursor-pointer"
              :data-testid="`search-advanced-remove-${draft.search.advanced_queries.indexOf(query)}`"
              @click="removeItem(draft.search.advanced_queries, query)"
            >
              ×
            </button>
          </div>
          <input
            v-model="addInput.advanced"
            class="dk-input"
            placeholder="+ QUERY"
            data-testid="search-advanced-add"
            @keyup.enter="addItem('advanced', draft.search.advanced_queries)"
          />
        </div>
      </div>

      <div class="col-span-2 flex flex-col gap-2 border border-white/8 bg-surface p-4 max-[1100px]:col-span-1">
        <div>
          <b class="block text-[13px] font-medium">Generated queries</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >PREVIEW · SENT TO SERPAPI</small
          >
        </div>
        <code
          v-for="query in generatedQueries"
          :key="query"
          class="break-all font-mono text-[10.5px] text-muted"
          data-testid="generated-query"
          >{{ query }}</code
        >
        <p v-if="!generatedQueries.length" class="m-0 font-mono text-[10px] uppercase tracking-[0.06em] text-dim">
          ADD AT LEAST ONE TERM AND ONE QUERY DOMAIN
        </p>
      </div>


      <div class="dk-group-label col-span-2 max-[1100px]:col-span-1">ATS BOARDS</div>

      <div class="col-span-2 flex flex-col gap-2 border border-white/8 bg-surface p-4 max-[1100px]:col-span-1">
        <div>
          <b class="block text-[13px] font-medium">Add a company</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >DETECTS ASHBY / GREENHOUSE / LEVER / WORKABLE FROM THE NAME</small
          >
        </div>
        <div class="flex gap-2">
          <input
            v-model="companyInput"
            class="dk-input flex-1"
            placeholder="COMPANY NAME"
            data-testid="company-input"
            @keyup.enter="findBoard"
          />
          <button
            type="button"
            class="dk-btn shrink-0"
            :disabled="findingBoard"
            data-testid="company-detect"
            @click="findBoard"
          >
            {{ findingBoard ? 'SEARCHING…' : 'FIND BOARD' }}
          </button>
        </div>
      </div>

      <div
        v-for="card in atsCards"
        :key="card.source"
        class="flex flex-col gap-2 border border-white/8 bg-surface p-4"
      >
        <div>
          <b class="block text-[13px] font-medium">{{ card.title }}</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">{{ BOARD_URL_PATTERNS[card.source] }}</small>
        </div>
        <div class="flex items-center justify-between gap-4">
          <small class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
            {{ BOARD_PRESETS[card.source].length }} PRESETS · {{ enabledPresetCount(card.source) }} ON
          </small>
          <button
            type="button"
            class="dk-toggle"
            :class="{ on: draft.sources[card.enabledKey] }"
            :aria-pressed="draft.sources[card.enabledKey]"
            :aria-label="`${card.title} enabled`"
            :data-testid="`${card.source}-toggle`"
            @click="draft.sources[card.enabledKey] = !draft.sources[card.enabledKey]"
          ></button>
        </div>
        <small class="font-mono text-[9px] uppercase tracking-[0.06em] text-dim">
          CLICK A PRESET TO ENABLE / DISABLE · PRESETS ARE NEVER REMOVED
        </small>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="slug in BOARD_PRESETS[card.source]"
            :key="slug"
            type="button"
            class="dk-chip"
            :class="{ 'dk-chip-lime': boardIsOn(card.source, slug), 'dk-chip-off': !boardIsOn(card.source, slug) }"
            :aria-pressed="boardIsOn(card.source, slug)"
            :data-testid="`${card.source}-${slug}`"
            @click="toggleBoard(card.source, slug)"
          >
            {{ slug }}
          </button>
        </div>
        <div
          v-if="customBoards(card.source).length"
          class="flex flex-col gap-1.5 border-t border-white/8 pt-2"
        >
          <small class="font-mono text-[9px] uppercase tracking-[0.06em] text-dim">CUSTOM</small>
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              v-for="slug in customBoards(card.source)"
              :key="slug"
              type="button"
              class="dk-chip dk-chip-lime"
              :data-testid="`${card.source}-${slug}`"
              @click="removeItem(draft.sources[card.source], slug)"
            >
              {{ slug }} ×
            </button>
          </div>
        </div>
        <input
          v-model="addInput[card.source]"
          class="dk-input w-[130px]"
          placeholder="+ CUSTOM"
          :data-testid="`${card.source}-add`"
          @keyup.enter="addItem(card.source, draft.sources[card.source])"
        />
      </div>

      <div class="dk-group-label col-span-2 max-[1100px]:col-span-1">TERM-DRIVEN SOURCES</div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Gupy</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">PUBLIC PORTAL · PT TERMS DERIVED FROM SEARCH TERMS</small>
        </div>
        <div class="flex items-center justify-between gap-4">
          <small class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">ENABLED</small>
          <button
            type="button"
            class="dk-toggle"
            :class="{ on: draft.sources.gupy }"
            :aria-pressed="draft.sources.gupy"
            aria-label="Gupy"
            data-testid="gupy-toggle"
            @click="draft.sources.gupy = !draft.sources.gupy"
          ></button>
        </div>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">RemoteOK</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">TAGS FROM SEARCH TERMS · FALLS BACK TO FULL FEED</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.sources.remoteok }"
          :aria-pressed="draft.sources.remoteok"
          aria-label="RemoteOK"
          data-testid="remoteok-toggle"
          @click="draft.sources.remoteok = !draft.sources.remoteok"
        ></button>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Wellfound</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">ROLE PAGES + JSON-LD · ROLES COME FROM SEARCH TERMS</small>
        </div>
        <div class="flex items-center justify-between gap-4">
          <small class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">ENABLED</small>
          <button
            type="button"
            class="dk-toggle"
            :class="{ on: draft.sources.wellfound }"
            :aria-pressed="draft.sources.wellfound"
            aria-label="Wellfound"
            data-testid="wellfound-toggle"
            @click="draft.sources.wellfound = !draft.sources.wellfound"
          ></button>
        </div>
      </div>

      <div class="dk-group-label col-span-2 max-[1100px]:col-span-1">GLOBAL FEEDS</div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Remotive feed</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">KEYLESS · REMOTE-ONLY API</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.sources.remotive }"
          :aria-pressed="draft.sources.remotive"
          aria-label="Remotive feed"
          data-testid="remotive-toggle"
          @click="draft.sources.remotive = !draft.sources.remotive"
        ></button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">We Work Remotely RSS</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">KEYLESS · PROGRAMMING FEED</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.sources.weworkremotely }"
          :aria-pressed="draft.sources.weworkremotely"
          aria-label="We Work Remotely feed"
          data-testid="weworkremotely-toggle"
          @click="draft.sources.weworkremotely = !draft.sources.weworkremotely"
        ></button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Jobicy feed</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">KEYLESS · REMOTE API</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.sources.jobicy }"
          :aria-pressed="draft.sources.jobicy"
          aria-label="Jobicy feed"
          data-testid="jobicy-toggle"
          @click="draft.sources.jobicy = !draft.sources.jobicy"
        ></button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Programathor</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">BRAZILIAN BOARD · LISTING + DETAIL PAGES</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.sources.programathor }"
          :aria-pressed="draft.sources.programathor"
          aria-label="Programathor"
          data-testid="programathor-toggle"
          @click="draft.sources.programathor = !draft.sources.programathor"
        ></button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Himalayas</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">GLOBAL REMOTE · KEEPS ROLES OPEN TO BRAZIL/LATAM/WORLDWIDE</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.sources.himalayas }"
          :aria-pressed="draft.sources.himalayas"
          aria-label="Himalayas"
          data-testid="himalayas-toggle"
          @click="draft.sources.himalayas = !draft.sources.himalayas"
        ></button>
      </div>
    </div>

    </SettingsSection>

    <!-- 02 SCHEDULE -->
    <SettingsSection index="02" title="SCHEDULE" accent="var(--color-blue)" testid="section-schedule">

    <div class="grid grid-cols-2 gap-3 max-[1100px]:grid-cols-1">
      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Interval</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">MINUTES BETWEEN CYCLES · 0 DISABLES</small>
        </div>
        <input
          v-model.number="draft.schedule.interval_minutes"
          type="number"
          min="0"
          step="5"
          class="w-[92px] border border-white/18 bg-transparent px-2.5 py-[7px] text-right font-mono text-[11px] outline-none focus:border-blue"
          data-testid="interval-input"
        />
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Run on start</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">TRIGGER A CYCLE WHEN THE APP OPENS</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.schedule.run_on_start }"
          :aria-pressed="draft.schedule.run_on_start"
          aria-label="Run on start"
          data-testid="run-on-start-toggle"
          @click="draft.schedule.run_on_start = !draft.schedule.run_on_start"
        ></button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Max per source</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">HARD CAP FOR EACH FETCH</small>
        </div>
        <input
          v-model.number="draft.schedule.max_jobs_per_source"
          type="number"
          min="1"
          max="1000"
          class="w-[92px] border border-white/18 bg-transparent px-2.5 py-[7px] text-right font-mono text-[11px] outline-none focus:border-blue"
          data-testid="max-per-source-input"
        />
      </div>
    </div>

    </SettingsSection>

    <!-- 03 FILTERS -->
    <SettingsSection index="03" title="FILTER RULES" accent="var(--color-amber)" testid="section-filters">
      <template #note>
        <span class="ml-auto hidden font-mono text-[9px] uppercase tracking-[0.06em] text-dim min-[700px]:inline"
          >PERSISTED · RESCORES EVERY STORED ROLE ON CHANGE</span
        >
      </template>

    <div class="grid grid-cols-2 gap-3 max-[1100px]:grid-cols-1">
      <div class="col-span-2 flex flex-col gap-1.5 border border-white/8 bg-surface p-4 max-[1100px]:col-span-1">
        <b class="block text-[13px] font-medium">What this does</b>
        <small class="block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
          THESE RULES ARE PERSISTED AND RESCORE EVERY STORED ROLE ON CHANGE. FAILING ROLES STAY STORED AS
          FILTERED_OUT. THE FILTER BAR ON THE JOBS VIEW ONLY CHANGES WHAT YOU SEE.
        </small>
      </div>
      <div class="dk-group-label col-span-2 max-[1100px]:col-span-1">ELIGIBILITY</div>
      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Remote only</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">DISCARD ONSITE AND HYBRID ROLES</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.filters.remote_only }"
          :aria-pressed="draft.filters.remote_only"
          aria-label="Remote only"
          data-testid="settings-remote-only"
          @click="draft.filters.remote_only = !draft.filters.remote_only"
        ></button>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Required keywords</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">MUST APPEAR IN TITLE OR DESCRIPTION</small>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="keyword in draft.filters.keywords_required"
            :key="keyword"
            type="button"
            class="dk-chip dk-chip-lime"
            @click="removeItem(draft.filters.keywords_required, keyword)"
          >
            {{ keyword }} ×
          </button>
          <input
            v-model="addInput.required"
            class="dk-input w-[110px]"
            placeholder="+ ADD"
            data-testid="required-add"
            @keyup.enter="addItem('required', draft.filters.keywords_required)"
          />
        </div>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Blocked keywords</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">ANY MATCH FILTERS THE ROLE OUT</small>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="keyword in draft.filters.keywords_blocked"
            :key="keyword"
            type="button"
            class="dk-chip dk-chip-err"
            :data-testid="`settings-blocked-${keyword.toLowerCase()}`"
            @click="removeItem(draft.filters.keywords_blocked, keyword)"
          >
            {{ keyword }} ×
          </button>
          <input
            v-model="addInput.blocked"
            class="dk-input w-[110px]"
            placeholder="+ ADD"
            data-testid="blocked-add"
            @keyup.enter="addItem('blocked', draft.filters.keywords_blocked)"
          />
        </div>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Allowed locations</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">EMPTY MEANS ANY LOCATION</small>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="location in draft.filters.locations_allowed"
            :key="location"
            type="button"
            class="dk-chip"
            @click="removeItem(draft.filters.locations_allowed, location)"
          >
            {{ location }} ×
          </button>
          <input
            v-model="addInput.locations"
            class="dk-input w-[110px]"
            placeholder="+ ADD"
            data-testid="locations-add"
            @keyup.enter="addItem('locations', draft.filters.locations_allowed)"
          />
        </div>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Blocked titles</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">ROLES WITH THESE WORDS IN THE TITLE ARE FILTERED</small>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="title in draft.filters.title_blocked"
            :key="title"
            type="button"
            class="dk-chip"
            @click="removeItem(draft.filters.title_blocked, title)"
          >
            {{ title }} ×
          </button>
          <input
            v-model="addInput.titles"
            class="dk-input w-[110px]"
            placeholder="+ ADD"
            data-testid="titles-add"
            @keyup.enter="addItem('titles', draft.filters.title_blocked)"
          />
        </div>
      </div>

      <div class="dk-group-label col-span-2 max-[1100px]:col-span-1">SCORE GATE</div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Minimum score</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">BELOW THIS THE ROLE IS MARKED FILTERED (STILL STORED)</small>
        </div>
        <div class="flex items-center gap-3">
          <span class="font-mono text-[10.5px] tabular text-paper" data-testid="settings-min-score">{{ minScore.toFixed(1) }}</span>
          <span class="dk-ticks" role="group" aria-label="Minimum score">
            <button
              v-for="tick in 10"
              :key="tick"
              type="button"
              class="dk-tick"
              :class="{ on: minScore >= tick }"
              :data-testid="`settings-min-score-tick-${tick}`"
              :aria-label="`Minimum score ${tick}`"
              :aria-pressed="minScore >= tick"
              @click="setMinScore(tick)"
            ></button>
          </span>
        </div>
      </div>

    </div>

    </SettingsSection>

    <!-- 04 DISCOVERY -->
    <SettingsSection index="04" title="DISCOVERY" accent="var(--color-blue)" testid="section-search">
      <template #note>
        <span class="ml-auto hidden font-mono text-[9px] uppercase tracking-[0.06em] text-dim min-[700px]:inline"
          >QUERIES ARE BUILT IN 01 SOURCES</span
        >
      </template>

    <div class="grid grid-cols-2 gap-3 max-[1100px]:grid-cols-1">
      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Search discovery</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">SERPAPI · ATS BOARDS ONLY</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.search.enabled }"
          :aria-pressed="draft.search.enabled"
          aria-label="Search discovery"
          data-testid="search-toggle"
          @click="draft.search.enabled = !draft.search.enabled"
        ></button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Max pages per cycle</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">HOW MANY RESULT PAGES ARE OPENED</small>
        </div>
        <input
          v-model.number="draft.search.max_pages_per_cycle"
          type="number"
          min="1"
          max="40"
          class="w-[92px] border border-white/18 bg-transparent px-2.5 py-[7px] text-right font-mono text-[11px] outline-none focus:border-blue"
          data-testid="search-max-pages"
        />
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Run with worker</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">INCLUDE DISCOVERY IN SCHEDULED CYCLES</small>
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.search.run_with_worker }"
          :aria-pressed="draft.search.run_with_worker"
          aria-label="Run discovery with worker"
          data-testid="search-run-with-worker"
          @click="draft.search.run_with_worker = !draft.search.run_with_worker"
        ></button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Manual discovery</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">RUNS ONLY THE SEARCH, WITH ITS OWN LOG SECTION</small>
        </div>
        <button type="button" class="dk-btn" :disabled="!draft.search.enabled" data-testid="run-discovery" @click="runDiscovery">
          RUN DISCOVERY NOW
        </button>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">SerpAPI key</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >WINDOWS KEYCHAIN · {{ serpapiConfigured ? 'CONFIGURED' : 'NOT SET' }} · ONLY PROVIDER</small
          >
        </div>
        <div class="flex gap-2">
          <input
            v-model="serpapiKey"
            type="password"
            class="dk-input flex-1"
            placeholder="PASTE API KEY"
            data-testid="serpapi-key"
          />
          <button type="button" class="dk-btn" data-testid="serpapi-save" @click="saveKey">
            SAVE
          </button>
        </div>
        <div class="flex flex-wrap gap-2">
          <button type="button" class="dk-btn" data-testid="serpapi-test" @click="testKey">
            TEST KEY
          </button>
          <button type="button" class="dk-btn dk-btn-danger" data-testid="serpapi-clear" @click="removeKey">
            CLEAR
          </button>
        </div>
        <p v-if="serpapiStatus" class="m-0 font-mono text-[9.5px] uppercase tracking-[0.06em] text-blue">
          {{ serpapiStatus }}
        </p>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Open allowlist</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">ONLY THESE ATS DOMAINS ARE OPENED</small>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="domain in draft.search.domains"
            :key="domain"
            type="button"
            class="dk-chip"
            :data-testid="`search-domain-${domain}`"
            @click="removeItem(draft.search.domains, domain)"
          >
            {{ domain }} ×
          </button>
          <input
            v-model="addInput.domain"
            class="dk-input w-[130px]"
            placeholder="+ DOMAIN"
            data-testid="search-domain-add"
            @keyup.enter="addItem('domain', draft.search.domains)"
          />
        </div>
      </div>
    </div>

    </SettingsSection>

    <!-- 05 SCORING -->
    <SettingsSection index="05" title="SCORING" accent="var(--color-lime)" testid="section-scoring">

    <p class="mt-3 mb-3 font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
      SCORE = 10 × FIT × STACK^CURVE · SAVING RESCORES EVERY STORED ROLE
    </p>

    <div class="grid grid-cols-2 gap-3 max-[1100px]:grid-cols-1">
      <div class="flex flex-col gap-3 border border-white/8 bg-surface p-4">
        <div class="flex items-baseline justify-between gap-3">
          <b class="block text-[13px] font-medium">Fit weights</b>
          <span class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >TOTAL {{ weightTotal.toFixed(1) }}</span
          >
        </div>
        <div class="grid grid-cols-2 gap-2">
          <label
            v-for="row in fitWeights"
            :key="row.key"
            class="flex items-center justify-between gap-2 border border-white/8 px-2.5 py-1.5"
          >
            <span class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">{{ row.label }}</span>
            <input
              v-model.number="draft.scoring[row.key]"
              type="number"
              min="0"
              max="10"
              step="0.1"
              class="w-[58px] border border-white/18 bg-transparent px-1.5 py-[3px] text-right font-mono text-[11px] outline-none focus:border-blue"
              :data-testid="`${row.key.replace('_', '-')}`"
            />
          </label>
        </div>
      </div>

      <div class="flex flex-col gap-3 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Stack strictness</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >HOW HARD A LOW STACK COVERAGE SINKS THE SCORE</small
          >
        </div>
        <div class="flex flex-wrap gap-2">
          <button
            v-for="preset in stackPresets"
            :key="preset.label"
            type="button"
            class="dk-btn"
            :class="{ 'dk-btn-primary': isStackCurve(preset.value) }"
            :aria-pressed="isStackCurve(preset.value)"
            :data-testid="`stack-${preset.label.toLowerCase()}`"
            @click="setStackCurve(preset.value)"
          >
            {{ preset.label }}
          </button>
        </div>
        <p class="m-0 font-mono text-[9px] uppercase tracking-[0.06em] text-dim">
          SOFT 0.70 · BALANCED 0.85 · STRICT 1.00
        </p>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Unleveled roles count as mid</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >TITLES WITHOUT A LEVEL ("SOFTWARE ENGINEER")</small
          >
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.scoring.unleveled_mid }"
          :aria-pressed="draft.scoring.unleveled_mid"
          aria-label="Unleveled roles count as mid"
          data-testid="unleveled-mid"
          @click="draft.scoring.unleveled_mid = !draft.scoring.unleveled_mid"
        ></button>
      </div>

      <div class="flex flex-col gap-2 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Avoid stacks</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >TITLE HIT = ZERO STACK · BODY HIT = −30%</small
          >
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            v-for="stack in draft.scoring.avoid_stacks"
            :key="stack"
            type="button"
            class="dk-chip dk-chip-err"
            :data-testid="`avoid-stack-${stack}`"
            @click="removeItem(draft.scoring.avoid_stacks, stack)"
          >
            {{ stack }} ×
          </button>
          <input
            v-model="addInput.avoid"
            class="dk-input w-[130px]"
            placeholder="+ STACK"
            data-testid="avoid-stack-add"
            @keyup.enter="addItem('avoid', draft.scoring.avoid_stacks)"
          />
        </div>
      </div>
    </div>

    </SettingsSection>

    <!-- 06 BACKGROUND -->
    <SettingsSection index="06" title="BACKGROUND" accent="var(--color-muted)" testid="section-background">

    <p class="mt-3 mb-3 font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
      CLOSING THE WINDOW KEEPS THE WORKER IN THE TRAY · QUIT FROM THE TRAY MENU
    </p>

    <div class="grid grid-cols-2 gap-3 max-[1100px]:grid-cols-1">
      <div class="flex flex-col gap-3 border border-white/8 bg-surface p-4">
        <div class="flex items-center justify-between gap-4">
          <div>
            <b class="block text-[13px] font-medium">Desktop notifications</b>
            <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
              >NEW ROLES ABOVE THE THRESHOLD</small
            >
          </div>
          <button
            type="button"
            class="dk-toggle"
            :class="{ on: draft.notifications.enabled }"
            :aria-pressed="draft.notifications.enabled"
            aria-label="Desktop notifications"
            data-testid="notifications-toggle"
            @click="draft.notifications.enabled = !draft.notifications.enabled"
          ></button>
        </div>
        <div class="grid grid-cols-2 gap-2">
          <label class="flex items-center justify-between gap-2 border border-white/8 px-2.5 py-1.5">
            <span class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim" title="Notifications start at this score (independent from filter rules)">NOTIFY FROM</span>
            <input
              v-model.number="draft.notifications.min_score"
              type="number"
              min="0"
              max="10"
              step="0.1"
              class="w-[58px] border border-white/18 bg-transparent px-1.5 py-[3px] text-right font-mono text-[11px] outline-none focus:border-blue"
              data-testid="notify-min-score"
            />
          </label>
          <label class="flex items-center justify-between gap-2 border border-white/8 px-2.5 py-1.5">
            <span class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">COVERAGE ≥ %</span>
            <input
              v-model.number="draft.notifications.min_coverage_pct"
              type="number"
              min="0"
              max="100"
              step="5"
              class="w-[58px] border border-white/18 bg-transparent px-1.5 py-[3px] text-right font-mono text-[11px] outline-none focus:border-blue"
              data-testid="notify-min-coverage"
            />
          </label>
          <label class="flex items-center justify-between gap-2 border border-white/8 px-2.5 py-1.5">
            <span class="font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim" title="0 = unlimited">MAX/DAY</span>
            <input
              v-model.number="draft.notifications.max_per_day"
              type="number"
              min="0"
              max="50"
              step="1"
              class="w-[58px] border border-white/18 bg-transparent px-1.5 py-[3px] text-right font-mono text-[11px] outline-none focus:border-blue"
              data-testid="notify-max-day"
            />
          </label>
        </div>
        <button
          type="button"
          class="dk-btn self-start"
          data-testid="test-notification"
          @click="testNotification"
        >
          TEST NOTIFICATION
        </button>
      </div>

      <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Launch at login</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >STARTS HIDDEN IN THE TRAY</small
          >
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.system.autostart }"
          :aria-pressed="draft.system.autostart"
          aria-label="Launch at login"
          data-testid="autostart-toggle"
          @click="draft.system.autostart = !draft.system.autostart"
        ></button>
      </div>
    </div>

    <div class="mt-3 flex flex-col gap-3 border border-white/8 bg-surface p-4">
      <div class="flex items-center justify-between gap-4">
        <div>
          <b class="block text-[13px] font-medium">Agent access (MCP)</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >LOCAL STDIO SERVER FOR OPENCODE AND OTHER MCP CLIENTS · NO API KEY</small
          >
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.mcp.enabled }"
          :aria-pressed="draft.mcp.enabled"
          aria-label="Agent access (MCP)"
          data-testid="mcp-enabled-toggle"
          @click="draft.mcp.enabled = !draft.mcp.enabled"
        ></button>
      </div>
      <div class="flex items-center justify-between gap-4 border-t border-white/8 pt-3">
        <div>
          <b class="block text-[12px] font-medium">Allow writes</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >UPSERT JOBS, STATUS AND NOTES · READ TOOLS STAY ON</small
          >
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.mcp.allow_writes }"
          :aria-pressed="draft.mcp.allow_writes"
          aria-label="Allow MCP writes"
          data-testid="mcp-writes-toggle"
          :disabled="!draft.mcp.enabled"
          @click="draft.mcp.allow_writes = !draft.mcp.allow_writes"
        ></button>
      </div>
      <div class="flex items-center justify-between gap-4 border-t border-white/8 pt-3">
        <div>
          <b class="block text-[12px] font-medium">Notify when agents add or apply to jobs</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >WINDOWS TOAST + NOTIFICATION SOUND FOR NEW AND APPLIED JOBS</small
          >
        </div>
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: draft.mcp.notify }"
          :aria-pressed="draft.mcp.notify"
          aria-label="Notify when agents add or apply to jobs"
          data-testid="mcp-notify-toggle"
          :disabled="!draft.mcp.enabled"
          @click="draft.mcp.notify = !draft.mcp.notify"
        ></button>
      </div>
      <div class="flex items-center justify-between gap-4 border-t border-white/8 pt-3">
        <div>
          <b class="block text-[12px] font-medium">Max jobs per upsert</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim"
            >UPPER LIMIT FOR A SINGLE upsert_jobs CALL (1–200)</small
          >
        </div>
        <input
          v-model.number="draft.mcp.max_upsert"
          type="number"
          min="1"
          max="200"
          step="1"
          class="w-[70px] border border-white/18 bg-transparent px-1.5 py-[3px] text-right font-mono text-[11px] outline-none focus:border-blue"
          data-testid="mcp-max-upsert"
        />
      </div>
      <code class="block overflow-x-auto font-mono text-[10px] text-dim">project-apply.exe mcp</code>
    </div>

    </SettingsSection>

    <!-- 07 MAINTENANCE -->
    <SettingsSection index="07" title="MAINTENANCE" accent="var(--color-blue)" testid="section-danger">

    <div class="flex items-center justify-between gap-4 border border-white/8 bg-surface p-4 max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <b class="block text-[13px] font-medium">Rescore all jobs</b>
        <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">RECOMPUTES SCORE AND FILTERS FOR EVERY STORED ROLE · KEEPS YOUR STATUSES</small>
      </div>
      <button type="button" class="dk-btn dk-btn-danger" :disabled="state.busy" data-testid="rescore-all" @click="rescoreAll">
        RESCORE NOW
      </button>
    </div>

    <div class="mt-3 flex items-center justify-between gap-4 border border-white/8 bg-surface p-4 max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <b class="block text-[13px] font-medium">Updates</b>
        <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
          CURRENT {{ state.appVersion }} · GITHUB RELEASES · UNSIGNED BUILD
        </small>
        <p v-if="state.update" class="mt-1 font-mono text-[9.5px] uppercase tracking-[0.06em] text-lime">
          v{{ state.update.version }} available
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          class="dk-btn"
          :disabled="state.updating"
          data-testid="check-updates"
          @click="checkForUpdates()"
        >
          CHECK FOR UPDATES
        </button>
        <button
          v-if="state.update"
          type="button"
          class="dk-btn dk-btn-primary"
          :disabled="state.updating"
          data-testid="install-update"
          @click="installUpdate()"
        >
          {{ state.updating ? 'INSTALLING.' : 'INSTALL UPDATE' }}
        </button>
        <button
          v-if="state.update"
          type="button"
          class="dk-btn"
          data-testid="restart-update"
          @click="restartApp()"
        >
          RESTART NOW
        </button>
      </div>
    </div>

    <div class="mt-3 flex items-center justify-between gap-4 border border-white/8 bg-surface p-4 max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <b class="block text-[13px] font-medium">Reset to dev defaults</b>
        <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
          KEEPS JOBS · RESCORES · ENABLES ALL PRESETS · SERPAPI KEY STAYS
        </small>
      </div>
      <div class="flex items-center gap-2">
        <input
          v-model="resetConfirm"
          class="dk-input w-[120px]"
          placeholder="TYPE RESET"
          data-testid="reset-settings-confirm"
        />
        <button
          type="button"
          class="dk-btn shrink-0"
          :disabled="resettingSettings || resetConfirm.trim().toUpperCase() !== 'RESET'"
          data-testid="reset-settings"
          @click="handleResetSettings"
        >
          {{ resettingSettings ? 'RESETTING.' : 'RESET SETTINGS' }}
        </button>
      </div>
    </div>

    <div class="mt-3 flex items-center justify-between gap-4 border border-err/30 bg-surface p-4 max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <b class="block text-[13px] font-medium">Purge outside-search-term jobs</b>
        <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
          EXPLICIT DELETE · PRESERVES APPLIED/SHORTLISTED/DISMISSED
        </small>
      </div>
      <div class="flex items-center gap-2">
        <input
          v-model="purgeConfirm"
          class="dk-input w-[120px]"
          placeholder="TYPE PURGE"
          data-testid="purge-outside-confirm"
        />
        <button
          type="button"
          class="dk-btn dk-btn-danger shrink-0"
          :disabled="purgingOutside || purgeConfirm.trim().toUpperCase() !== 'PURGE'"
          data-testid="purge-outside"
          @click="handlePurgeOutside"
        >
          {{ purgingOutside ? 'PURGING.' : 'PURGE OUTSIDE TERMS' }}
        </button>
      </div>
    </div>

    </SettingsSection>

    <!-- 08 DANGER ZONE -->
    <SettingsSection index="08" title="DANGER ZONE" accent="var(--color-err)" testid="section-danger-zone">

    <div class="grid grid-cols-2 gap-3 max-[1100px]:grid-cols-1">
      <div class="flex flex-col gap-3 border border-err/40 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Delete all jobs</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
            REMOVES {{ state.stats?.total ?? 0 }} STORED ROLE(S) · PROFILE AND SETTINGS ARE KEPT
          </small>
        </div>
        <div class="flex items-center gap-2">
          <input
            v-model="deleteConfirm"
            class="dk-input"
            placeholder="TYPE DELETE"
            data-testid="delete-jobs-confirm"
          />
          <button
            type="button"
            class="dk-btn dk-btn-danger shrink-0"
            :disabled="deletingJobs || deleteConfirm.trim().toUpperCase() !== 'DELETE'"
            data-testid="delete-jobs"
            @click="handleClearJobs"
          >
            {{ deletingJobs ? 'DELETING…' : 'DELETE ALL JOBS' }}
          </button>
        </div>
      </div>

      <div class="flex items-center justify-between gap-4 border border-err/40 bg-surface p-4">
        <div>
          <b class="block text-[13px] font-medium">Delete all logs</b>
          <small class="mt-1 block font-mono text-[9.5px] uppercase tracking-[0.06em] text-dim">
            CLEARS THE RUN HISTORY · {{ state.status?.total_logs ?? 0 }} LINE(S)
          </small>
        </div>
        <button type="button" class="dk-btn dk-btn-danger" data-testid="delete-logs" @click="clearLogs">
          DELETE LOGS
        </button>
      </div>
    </div>

    <div class="mt-4 flex items-center justify-between gap-4 border-t border-white/8 py-4 font-mono text-[9.5px] uppercase tracking-[0.14em] text-dim max-[900px]:flex-col max-[900px]:items-start">
      <span class="truncate" :title="state.status?.db_path">DATABASE · {{ state.status?.db_path ?? '—' }}</span>
      <span
        class="font-mono text-[9.5px] uppercase tracking-[0.12em]"
        :class="autosave === 'saving' ? 'text-blue' : autosave === 'saved' ? 'text-lime' : 'text-dim'"
        data-testid="settings-autosave-footer"
      >
        {{ autosave === 'saving' ? 'SAVING…' : autosave === 'saved' ? 'SAVED' : 'AUTO-SAVE' }}
      </span>
    </div>
    </SettingsSection>
  </section>
</template>
