<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import { refreshJobs, state } from '../lib/store';

const statusFilters = [
  { value: 'all', label: 'ALL' },
  { value: 'new', label: 'NEW' },
  { value: 'shortlisted', label: 'SHORTLISTED' },
  { value: 'applied', label: 'APPLIED' },
  { value: 'filtered_out', label: 'FILTERED' },
  { value: 'dismissed', label: 'DISMISSED' },
];

const sources = ['ashby', 'greenhouse', 'lever', 'workable', 'wellfound', 'remoteok', 'remotive', 'weworkremotely', 'jobicy', 'gupy', 'programathor', 'himalayas', 'web', 'agent'] as const;

const sortOptions = [
  { value: 'score_desc', label: 'SCORE ↓' },
  { value: 'score_asc', label: 'SCORE ↑' },
  { value: 'newest', label: 'NEWEST' },
  { value: 'oldest', label: 'OLDEST' },
  { value: 'coverage', label: 'COVERAGE ↓' },
] as const;

const datePresets = [
  { label: 'ALL', value: null },
  { label: '24H', value: 1 },
  { label: '7D', value: 7 },
  { label: '30D', value: 30 },
] as const;

const searchTimer = ref<ReturnType<typeof setTimeout> | null>(null);
const keywordInput = ref('');

const minScore = computed(() => state.query.min_score ?? 0);
const minCoverage = computed(() => state.query.min_coverage ?? 0);
const maxGaps = computed(() => state.query.max_gaps ?? null);
const activeSources = computed(() => state.query.sources ?? []);
const allSources = computed(() => activeSources.value.length === 0);
const remoteOnly = computed(() => state.query.remote_only ?? false);
const sort = computed(() => state.query.sort ?? 'score_desc');

/** Why jobs landed in `filtered_out` (shown as a tooltip on the FILTERED tab). */
const filteredBreakdown = computed(() => {
  const stats = state.stats;
  if (!stats || !stats.filtered_out) return '';
  const raw: Array<[string, number]> = [
    ['location', stats.filtered_location],
    ['remote', stats.filtered_remote],
    ['keywords', stats.filtered_keywords],
    ['title', stats.filtered_title],
    ['score', stats.filtered_score],
    ['other', stats.filtered_other],
  ];
  const entries = raw.filter(([, count]) => count > 0);
  return entries.length
    ? `Excluded by saved rules: ${entries.map(([label, count]) => `${label} ${count}`).join(' · ')}`
    : '';
});

/** Keywords and the free-text search share one query string; chips mirror its tokens. */
const terms = computed(() => (state.query.search ?? '').split(/\s+/).filter(Boolean));
const activeTerms = computed(() => new Set(terms.value.map((t) => t.toLowerCase())));

/**
 * Profile skills are sampled (first 3) and every keyword added through the
 * input stays as a chip, in the order it appeared. Clicking only toggles the
 * active state — nothing is reordered or removed. Free-text searches do not
 * create chips.
 */
const pinnedKeywords = ref<string[]>([]);

/** Blocked keywords live in the view only; Settings remains the persisted list. */
const blockedKeywords = ref<string[]>([]);
const blockedInput = ref('');
const blockedTouched = ref(false);
let gateSnapshot: { min_score: number; remote_only: boolean } | null = null;
let blockedSnapshot: string[] | null = null;

function syncBlockedQuery() {
  const list = blockedKeywords.value.map((k) => k.trim()).filter(Boolean);
  state.query.blocked_keywords = list.length ? [...list] : undefined;
  void refreshJobs();
}

/** Seed from Settings until the user edits the local list. */
function seedBlocked() {
  if (blockedTouched.value) return;
  blockedKeywords.value = [...(state.settings?.filters.keywords_blocked ?? [])];
  const current = (state.query.blocked_keywords ?? []).join('|').toLowerCase();
  const next = blockedKeywords.value.join('|').toLowerCase();
  if (current !== next) {
    state.query.blocked_keywords = blockedKeywords.value.length ? [...blockedKeywords.value] : undefined;
    void refreshJobs();
  }
}

watch(() => state.settings?.filters.keywords_blocked, seedBlocked, { immediate: true, deep: true });

function addBlocked(value: string) {
  const term = value.trim();
  if (!term) return;
  blockedTouched.value = true;
  if (state.query.status === 'filtered_out') blockedSnapshot = null;
  if (!blockedKeywords.value.some((k) => k.toLowerCase() === term.toLowerCase())) {
    blockedKeywords.value.push(term);
  }
  blockedInput.value = '';
  syncBlockedQuery();
}

function removeBlocked(term: string) {
  blockedTouched.value = true;
  if (state.query.status === 'filtered_out') blockedSnapshot = null;
  blockedKeywords.value = blockedKeywords.value.filter(
    (k) => k.toLowerCase() !== term.toLowerCase()
  );
  syncBlockedQuery();
}

function pinKeyword(value: string) {
  const term = value.trim();
  if (!term) return;
  if (!pinnedKeywords.value.some((p) => p.toLowerCase() === term.toLowerCase())) {
    pinnedKeywords.value.push(term);
  }
}

const keywordPool = computed(() => {
  const pool: string[] = [];
  const seen = new Set<string>();
  const push = (value: string) => {
    const key = value.toLowerCase();
    if (seen.has(key)) return;
    seen.add(key);
    pool.push(value);
  };
  for (const skill of (state.profile?.skills ?? []).slice(0, 3)) push(skill);
  for (const keyword of pinnedKeywords.value) push(keyword);
  return pool;
});

function commitSearch(value: string) {
  state.query.search = value;
  if (searchTimer.value) clearTimeout(searchTimer.value);
  searchTimer.value = setTimeout(() => {
    void refreshJobs();
  }, 300);
}

function onSearchInput(event: Event) {
  commitSearch((event.target as HTMLInputElement).value);
}

function addKeyword(value: string) {
  const term = value.trim();
  if (!term) return;
  pinKeyword(term);
  if (!activeTerms.value.has(term.toLowerCase())) {
    commitSearch([...terms.value, term].join(' '));
  }
  keywordInput.value = '';
}

function removeKeyword(term: string) {
  commitSearch(
    terms.value.filter((t) => t.toLowerCase() !== term.toLowerCase()).join(' ')
  );
}

function toggleKeyword(term: string) {
  if (activeTerms.value.has(term.toLowerCase())) removeKeyword(term);
  else addKeyword(term);
}

async function setStatus(value: string) {
  const previous = state.query.status;
  if (value === 'filtered_out' && previous !== 'filtered_out') {
    gateSnapshot = {
      min_score: state.query.min_score ?? 0,
      remote_only: Boolean(state.query.remote_only),
    };
    blockedSnapshot = [...blockedKeywords.value];
    state.query.min_score = 0;
    state.query.remote_only = false;
    blockedKeywords.value = [];
    state.query.blocked_keywords = undefined;
  } else if (value !== 'filtered_out' && previous === 'filtered_out') {
    if (gateSnapshot) {
      state.query.min_score = gateSnapshot.min_score;
      state.query.remote_only = gateSnapshot.remote_only;
      gateSnapshot = null;
    }
    if (blockedSnapshot) {
      blockedKeywords.value = [...blockedSnapshot];
      state.query.blocked_keywords = blockedKeywords.value.length
        ? [...blockedKeywords.value]
        : undefined;
      blockedSnapshot = null;
    }
  }
  state.query.status = value;
  await refreshJobs();
}

async function setMinScore(value: number) {
  if (state.query.status === 'filtered_out') gateSnapshot = null;
  state.query.min_score = minScore.value === value ? 0 : value;
  await refreshJobs();
}

async function setDays(value: number | null) {
  state.query.days = value;
  await refreshJobs();
}

async function setMaxGaps(event: Event) {
  const raw = (event.target as HTMLInputElement).value.trim();
  const value = raw ? Number.parseInt(raw, 10) : Number.NaN;
  if (!Number.isFinite(value) || value < 0) delete state.query.max_gaps;
  else state.query.max_gaps = value;
  await refreshJobs();
}

async function setMinCoverage(event: Event) {
  const raw = (event.target as HTMLInputElement).value.trim();
  const pct = raw ? Number.parseFloat(raw) : 0;
  if (!Number.isFinite(pct) || pct <= 0) delete state.query.min_coverage;
  else state.query.min_coverage = Math.min(100, pct) / 100;
  await refreshJobs();
}

async function setSort(value: string) {
  state.query.sort = value;
  await refreshJobs();
}

/**
 * Sources work as an explicit selection:
 * - nothing selected = all sources (ALL chip active)
 * - clicking a source selects only it
 * - clicking a selected source removes it (empty again = all)
 */
function toggleSource(source: string) {
  const current = activeSources.value;
  let next: string[];
  if (current.length === 0) next = [source];
  else if (current.includes(source)) next = current.filter((s) => s !== source);
  else next = [...current, source];
  state.query.sources = next;
  void refreshJobs();
}

function clearSources() {
  state.query.sources = [];
  void refreshJobs();
}

async function toggleRemoteOnly() {
  // View filter only: the saved rule lives in Settings and keeps classifying jobs.
  if (state.query.status === 'filtered_out') gateSnapshot = null;
  state.query.remote_only = !remoteOnly.value;
  await refreshJobs();
}
</script>

<template>
  <div class="flex flex-col gap-3 border-b border-white/8 py-3.5" data-testid="filter-bar">
    <!-- row 1: status + sort + search -->
    <div class="flex flex-wrap items-center gap-4">
      <div class="flex flex-wrap items-center gap-4">
        <button
          v-for="filter in statusFilters"
          :key="filter.value"
          type="button"
          :data-testid="`filter-${filter.value}`"
          :title="filter.value === 'filtered_out' ? filteredBreakdown || undefined : undefined"
          :class="[
            'border-0 bg-transparent px-0 py-1 font-mono text-[10.5px] uppercase tracking-[0.1em] transition-colors',
            state.query.status === filter.value
              ? 'text-lime shadow-[inset_0_-1px_0_var(--color-lime)]'
              : 'text-muted hover:text-paper',
          ]"
          @click="setStatus(filter.value)"
        >
          {{ filter.label }}
        </button>
      </div>

      <div class="ml-auto flex items-center gap-2" data-testid="sort-filter">
        <span class="dk-lbl">SORT</span>
        <button
          v-for="option in sortOptions"
          :key="option.value"
          type="button"
          class="dk-chip cursor-pointer"
          :class="sort === option.value ? 'dk-chip-lime' : ''"
          :aria-pressed="sort === option.value"
          :data-testid="`sort-${option.value}`"
          @click="setSort(option.value)"
        >
          {{ option.label }}
        </button>
      </div>

      <div class="max-[1100px]:w-full">
        <input
          class="dk-input w-[260px] max-[1100px]:w-full"
          type="search"
          placeholder="SEARCH ROLE, COMPANY OR TEXT…"
          data-testid="search-input"
          :value="state.query.search"
          @input="onSearchInput"
        />
      </div>
    </div>

    <!-- row 2: score + date + sources + remote -->
    <div class="flex flex-wrap items-center gap-5">
      <div class="flex items-center gap-3" data-testid="min-score-control">
        <span class="dk-lbl" title="View filter: hides rows in this list, it does not change job statuses or saved filter rules"
          >MIN SCORE · VIEW</span
        >
        <span class="font-mono text-[10.5px] tabular text-paper" data-testid="min-score-value">{{
          minScore.toFixed(1)
        }}</span>
        <span class="dk-ticks" role="group" aria-label="Minimum score">
          <button
            v-for="tick in 10"
            :key="tick"
            type="button"
            class="dk-tick"
            :class="{ on: minScore >= tick }"
            :data-testid="`min-score-tick-${tick}`"
            :aria-label="`Minimum score ${tick}`"
            :aria-pressed="minScore >= tick"
            @click="setMinScore(tick)"
          ></button>
        </span>
      </div>

      <span class="h-4 w-px bg-white/8" aria-hidden="true"></span>

      <div class="flex items-center gap-2" data-testid="gap-filter">
        <span class="dk-lbl" title="Hide jobs with more missing role skills">GAPS ≤</span>
        <input
          type="number"
          min="0"
          max="20"
          class="w-[52px] border border-white/18 bg-transparent px-1.5 py-[3px] text-right font-mono text-[11px] outline-none focus:border-blue"
          :value="maxGaps ?? ''"
          data-testid="max-gaps-input"
          @change="setMaxGaps"
        />
      </div>

      <div class="flex items-center gap-2" data-testid="coverage-filter">
        <span class="dk-lbl" title="Hide jobs below this stack coverage">COVERAGE ≥</span>
        <input
          type="number"
          min="0"
          max="100"
          step="5"
          class="w-[56px] border border-white/18 bg-transparent px-1.5 py-[3px] text-right font-mono text-[11px] outline-none focus:border-blue"
          :value="minCoverage > 0 ? Math.round(minCoverage * 100) : ''"
          data-testid="min-coverage-input"
          @change="setMinCoverage"
        />
        <span class="font-mono text-[10px] text-dim">%</span>
      </div>

      <span class="h-4 w-px bg-white/8" aria-hidden="true"></span>

      <div class="flex items-center gap-2" data-testid="date-filter">
        <span class="dk-lbl">POSTED</span>
        <button
          v-for="preset in datePresets"
          :key="preset.label"
          type="button"
          class="dk-chip cursor-pointer"
          :class="(state.query.days ?? null) === preset.value ? 'dk-chip-lime' : ''"
          :data-testid="`date-${preset.label.toLowerCase()}`"
          @click="setDays(preset.value)"
        >
          {{ preset.label }}
        </button>
      </div>

      <span class="h-4 w-px bg-white/8" aria-hidden="true"></span>

      <div class="flex flex-wrap items-center gap-2" data-testid="source-filter">
        <span class="dk-lbl">SOURCES</span>
        <button
          type="button"
          class="dk-chip cursor-pointer"
          :class="allSources ? 'dk-chip-lime' : ''"
          :aria-pressed="allSources"
          title="Show every source"
          data-testid="source-all"
          @click="clearSources"
        >
          ALL
        </button>
        <button
          v-for="source in sources"
          :key="source"
          type="button"
          class="dk-chip cursor-pointer uppercase"
          :class="activeSources.includes(source) ? 'dk-chip-lime' : ''"
          :aria-pressed="activeSources.includes(source)"
          :title="
            source === 'web'
              ? 'All company boards (Lever, Ashby, Greenhouse, Workable) + web discovery'
              : activeSources.includes(source)
                ? `Remove ${source}`
                : `Only ${source}`
          "
          :data-testid="`source-${source}`"
          @click="toggleSource(source)"
        >
          {{ source }}
        </button>
      </div>

      <span class="h-4 w-px bg-white/8" aria-hidden="true"></span>

      <div class="flex items-center gap-3">
        <span
          class="dk-lbl"
          title="View filter: hides rows in this list. The saved rule is in Settings → Filters."
          >REMOTE ONLY · VIEW</span
        >
        <button
          type="button"
          class="dk-toggle"
          :class="{ on: remoteOnly }"
          :aria-pressed="remoteOnly"
          aria-label="Remote only"
          data-testid="remote-only-toggle"
          @click="toggleRemoteOnly"
        ></button>
      </div>
    </div>

    <!-- row 3: keywords (stable order, click toggles) -->
    <div class="flex flex-wrap items-center gap-2" data-testid="keyword-filter">
      <span class="dk-lbl">KEYWORDS</span>

      <button
        v-for="keyword in keywordPool"
        :key="keyword"
        type="button"
        class="dk-chip cursor-pointer uppercase"
        :class="activeTerms.has(keyword.toLowerCase()) ? 'dk-chip-lime' : ''"
        :aria-pressed="activeTerms.has(keyword.toLowerCase())"
        :data-testid="`keyword-chip-${keyword.toLowerCase()}`"
        @click="toggleKeyword(keyword)"
      >
        {{ keyword }}
      </button>

      <span v-if="!keywordPool.length" class="font-mono text-[10px] uppercase tracking-[0.08em] text-dim">
        IMPORT A RESUME TO GET KEYWORD SUGGESTIONS
      </span>

      <input
        v-model="keywordInput"
        class="dk-input w-[140px]"
        placeholder="+ KEYWORD"
        data-testid="keyword-input"
        @keyup.enter="addKeyword(keywordInput)"
      />
      <button type="button" class="dk-chip cursor-pointer" data-testid="keyword-add" @click="addKeyword(keywordInput)">
        ADD
      </button>
    </div>

    <!-- row 4: blocked keywords (local view gates, seeded from Settings) -->
    <div class="flex flex-wrap items-center gap-2" data-testid="blocked-filter">
      <span
        class="dk-lbl"
        title="View only. Add or remove here without saving; the persisted list lives in Settings → 03 FILTER RULES."
        >BLOCKED</span
      >

      <button
        v-for="keyword in blockedKeywords"
        :key="keyword"
        type="button"
        class="dk-chip dk-chip-err cursor-pointer uppercase"
        :title="`Remove ${keyword} from this view`"
        :data-testid="`blocked-chip-${keyword.toLowerCase()}`"
        @click="removeBlocked(keyword)"
      >
        {{ keyword }} ×
      </button>

      <span v-if="!blockedKeywords.length" class="font-mono text-[10px] uppercase tracking-[0.08em] text-dim">
        NONE · ADD A TEMPORARY BLOCK
      </span>

      <input
        v-model="blockedInput"
        class="dk-input w-[150px]"
        placeholder="+ BLOCKED"
        data-testid="blocked-input"
        @keyup.enter="addBlocked(blockedInput)"
      />
      <button type="button" class="dk-chip cursor-pointer" data-testid="blocked-add" @click="addBlocked(blockedInput)">
        ADD
      </button>
      <span class="font-mono text-[9px] uppercase tracking-[0.06em] text-dim">VIEW ONLY</span>
    </div>
  </div>
</template>
