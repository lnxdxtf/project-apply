<script setup lang="ts">
import { computed } from 'vue';

import { openJob, scoreBand, setOpenJob, setView, state, timeAgo, updateJobStatus } from '../lib/store';
import type { Job } from '../lib/types';
import AnimatedNumber from './AnimatedNumber.vue';
import BarcodeMark from './BarcodeMark.vue';
import MatchBreakdown from './MatchBreakdown.vue';

const props = defineProps<{ job: Job }>();

const BOARD_HOSTS: Array<[string, string]> = [
  ['lever.co', 'lever'],
  ['greenhouse.io', 'greenhouse'],
  ['ashbyhq.com', 'ashby'],
  ['workable.com', 'workable'],
  ['smartrecruiters.com', 'smartrecruiters'],
  ['recruitee.com', 'recruitee'],
  ['teamtailor.com', 'teamtailor'],
  ['breezy.hr', 'breezy'],
  ['jobvite.com', 'jobvite'],
  ['bamboohr.com', 'bamboohr'],
  ['personio.', 'personio'],
  ['pinpointhq.com', 'pinpoint'],
];
const BOARD_SOURCES = new Set(BOARD_HOSTS.map(([, name]) => name));

/** Direct board jobs already carry the ATS in `source`; web jobs expose it in the URL. */
const board = computed(() => {
  const source = props.job.source.toLowerCase();
  if (source !== 'web') return source;
  const url = props.job.url.toLowerCase();
  const match = BOARD_HOSTS.find(([host]) => url.includes(host));
  return match ? match[1] : 'web';
});

const showCompany = computed(() => {
  const company = props.job.company.trim();
  return company.length > 0 && company.toLowerCase() !== 'unknown';
});

const isBoard = computed(() => BOARD_SOURCES.has(board.value));

/** Where an agent found the posting (linkedin, gupy, company domain). */
const origin = computed(() => (props.job.origin ?? '').trim().toLowerCase());

const hasAgent = computed(() => props.job.source.toLowerCase() === 'agent');

/** MCP client name shown on the reserved first line. */
const agentLabel = computed(() => {
  const value = hasAgent.value ? (props.job.agent ?? 'agent') : 'agent';
  return value.trim().toLowerCase() || 'agent';
});

/** Line 2: agent origin (LinkedIn...) or the normal board. */
const sourceLabel = computed(() =>
  hasAgent.value ? origin.value || 'agent' : board.value
);

const band = computed(() => scoreBand(props.job.score));
const scoreClass = computed(() => {
  if (props.job.status === 'filtered_out') return 'text-paper';
  return {
    high: 'text-lime',
    mid: 'text-blue',
    low: 'text-muted',
  }[band.value];
});

const meta = computed(() => {
  const parts: string[] = [];
  if (!showCompany.value) parts.push(props.job.company.toUpperCase());
  if (props.job.location) parts.push(props.job.location.toUpperCase());
  if (props.job.remote) parts.push('REMOTE');
  if (props.job.salary) parts.push(props.job.salary.toUpperCase());
  return parts.join(' · ');
});

const description = computed(() => {
  const text = props.job.description ?? '';
  if (!text) return null;
  return text.length > 2200 ? `${text.slice(0, 2200)}…` : text;
});

/** Matched skills when there is a profile; otherwise scan the posting for known stack terms. */
const stackTags = computed(() => {
  const usable = (skill: string) => skill.trim().length >= 2;
  return (props.job.match_data?.matched_skills ?? []).filter(usable).slice(0, 3);
});

const SKILL_LIMITS = { matched: 12, gaps: 10, other: 8 } as const;

function clip<T>(items: readonly T[], limit: number) {
  return { shown: items.slice(0, limit), hidden: Math.max(0, items.length - limit) };
}

const gapSkills = computed(() => props.job.match_data?.gap_skills ?? []);

/**
 * Skills the posting asks for. The gaps are the requested skills that are not
 * on the CV, so `matched + gaps` is the denominator shown in the row.
 */
const matchedSkills = computed(() => props.job.match_data?.matched_skills ?? []);
const otherSkills = computed(() => props.job.match_data?.missing_skills ?? []);
const jobTotal = computed(() => {
  const stored = props.job.match_data?.job_total;
  if (typeof stored === 'number') return stored;
  return matchedSkills.value.length + gapSkills.value.length;
});
const matchedView = computed(() => clip(matchedSkills.value, SKILL_LIMITS.matched));
const gapView = computed(() => clip(gapSkills.value, SKILL_LIMITS.gaps));
const otherView = computed(() => clip(otherSkills.value, SKILL_LIMITS.other));

/** Share of the posting's requested skills that are on the CV. */
const coverage = computed<number | null>(() => {
  const total = jobTotal.value;
  if (!total) return null;
  const stored = props.job.match_data?.coverage;
  const value = typeof stored === 'number' ? stored : matchedSkills.value.length / total;
  return Math.min(1, Math.max(0, value));
});

const coveragePct = computed(() =>
  coverage.value === null ? null : Math.round(coverage.value * 100)
);

const coverageClass = computed(() => {
  if (coverage.value === null) return 'text-dim';
  if (coverage.value >= 0.7) return 'text-lime';
  if (coverage.value >= 0.4) return 'text-blue';
  return 'text-muted';
});

const coverageColor = computed(() => {
  if (coverage.value === null) return 'var(--color-muted)';
  if (coverage.value >= 0.7) return 'var(--color-lime)';
  if (coverage.value >= 0.4) return 'var(--color-blue)';
  return 'var(--color-muted)';
});

const statusDetail = computed(() => {
  switch (props.job.status) {
    case 'applied':
      return props.job.applied_at ? `APPLIED ${timeAgo(props.job.applied_at)} AGO` : 'APPLIED';
    case 'shortlisted':
      return 'SHORTLISTED — NOT APPLIED YET';
    case 'dismissed':
      return 'DISMISSED';
    case 'filtered_out':
      return props.job.filter_reason ? `FILTERED: ${props.job.filter_reason}` : 'FILTERED';
    default:
      return 'NOT APPLIED';
  }
});

/** Visible status: just the word; details live in the tooltip. */
const statusLabel = computed(() => {
  switch (props.job.status) {
    case 'applied':
      return 'APPLIED';
    case 'shortlisted':
      return 'SHORTLISTED';
    case 'dismissed':
      return 'DISMISSED';
    default:
      return 'NOT APPLIED';
  }
});

const isFiltered = computed(() => props.job.status === 'filtered_out');

const ageClass = computed(() => {
  const raw = props.job.posted_at ?? props.job.first_seen_at;
  const timestamp = new Date(raw).getTime();
  if (!Number.isFinite(timestamp)) return 'text-dim';
  const hours = (Date.now() - timestamp) / 3_600_000;
  if (hours <= 24) return 'text-lime';
  if (hours <= 24 * 7) return 'text-blue';
  if (hours <= 24 * 21) return 'text-amber';
  return 'text-err';
});

interface FilterBadge {
  label: string;
  reason: string;
}

const FILTER_BADGE_ORDER = [
  'OUT-LOCATION',
  'OUT-SCORE',
  'OUT-REMOTE',
  'OUT-ROLE',
  'OUT-KEYWORD',
  'OUT-TITLE',
  'OUT-OTHER',
] as const;

function filterLabel(reason: string): string {
  const lower = reason.toLowerCase();
  if (lower.startsWith('location not in')) return 'OUT-LOCATION';
  if (lower.startsWith('score ')) return 'OUT-SCORE';
  if (lower.startsWith('remote only')) return 'OUT-REMOTE';
  if (lower.startsWith('role outside your area')) return 'OUT-ROLE';
  if (lower.startsWith('blocked title')) return 'OUT-TITLE';
  if (lower.startsWith('blocked keyword') || lower.startsWith('missing a required keyword')) {
    return 'OUT-KEYWORD';
  }
  return 'OUT-OTHER';
}

/** One badge per rule, deduped and ordered; the corner shows up to three. */
const filterBadges = computed<FilterBadge[]>(() => {
  const reasons = props.job.filter_reasons?.length
    ? props.job.filter_reasons
    : props.job.filter_reason
      ? [props.job.filter_reason]
      : [];
  const seen = new Set<string>();
  const badges: FilterBadge[] = [];
  for (const reason of reasons) {
    const label = filterLabel(reason);
    if (seen.has(label)) continue;
    seen.add(label);
    badges.push({ label, reason });
  }
  const order = new Map<string, number>(
    FILTER_BADGE_ORDER.map((label, index) => [label, index])
  );
  badges.sort((a, b) => (order.get(a.label) ?? 99) - (order.get(b.label) ?? 99));
  return badges;
});

const visibleBadges = computed(() => filterBadges.value.slice(0, 3));
const hiddenBadges = computed(() => Math.max(0, filterBadges.value.length - 3));
const hiddenBadgeTitle = computed(() =>
  filterBadges.value
    .slice(3)
    .map((badge) => `FILTERED: ${badge.reason}`)
    .join(' · ')
);

const statusDetailClass = computed(() => {
  switch (props.job.status) {
    case 'applied':
      return 'text-paper';
    case 'shortlisted':
      return 'text-blue';
    case 'filtered_out':
      return 'text-white/90';
    default:
      return 'text-dim';
  }
});

function restore() {
  void updateJobStatus(props.job, 'new');
}

function onToggle(event: Event) {
  const element = event.currentTarget as HTMLDetailsElement | null;
  if (!element) return;
  if (element.open) setOpenJob(props.job.id);
  else if (state.openJobId === props.job.id) setOpenJob(null);
}
</script>

<template>
  <details
    class="group border-b border-white/8 [content-visibility:auto] [contain-intrinsic-size:120px] open:shadow-[inset_2px_0_0_var(--color-lime)]"
    name="jobs"
    :open="state.openJobId === job.id"
    :data-testid="`job-row-${job.id}`"
    @toggle="onToggle"
  >
    <summary
      class="dk-sum relative max-[900px]:grid-cols-[48px_minmax(0,1fr)_14px] max-[900px]:gap-3"
      :class="{ 'is-filtered': isFiltered }"
    >
      <span :class="['dk-score', scoreClass]" data-testid="job-score"
        ><AnimatedNumber :value="job.score" :decimals="1"
      /></span>

      <span class="min-w-0">
        <b class="block text-[15px] font-semibold leading-tight tracking-[0.005em]">{{
          job.title
        }}</b>
        <small
          class="mt-[5px] block truncate font-mono text-[10.5px] tracking-[0.03em]"
          :class="isFiltered ? 'text-white/80' : 'text-dim'"
        >
          <template v-if="showCompany">
            <span class="min-[900px]:hidden">{{ job.company.toUpperCase() }}</span>
            <span v-if="meta" class="min-[900px]:hidden"> · </span>
          </template>
          {{ meta }}
        </small>

        <span class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1.5">
          <span v-if="stackTags.length" class="flex flex-wrap gap-1" data-testid="job-stacks">
            <span
              v-for="tag in stackTags"
              :key="tag"
              class="border px-1.5 py-[1px] font-mono text-[9px] uppercase tracking-[0.08em]"
              :class="isFiltered ? 'border-white/25 text-white/80' : 'border-white/8 text-muted'"
              >{{ tag }}</span
            >
          </span>

          <span
            v-if="coveragePct !== null"
            class="flex items-center gap-2 font-mono text-[9px] uppercase tracking-[0.06em]"
            :class="isFiltered ? 'text-white/80' : 'text-dim'"
            data-testid="job-coverage"
            :title="`${matchedSkills.length} of ${jobTotal} requested skills are on your CV`"
          >
            <span
              class="hidden h-[3px] w-[40px] min-[1100px]:block"
              :class="isFiltered ? 'bg-white/25' : 'bg-white/10'"
              aria-hidden="true"
            >
              <i
                class="block h-full"
                :style="{ width: `${coveragePct}%`, background: coverageColor }"
              ></i>
            </span>
            <b
              :class="[
                'font-mono text-[10.5px] font-normal tabular',
                isFiltered ? 'text-white' : coverageClass,
              ]"
              ><AnimatedNumber :value="coveragePct ?? 0" />%</b
            >
            <span aria-hidden="true">·</span>
            <span
              ><AnimatedNumber :value="matchedSkills.length" :animate="false" />/<AnimatedNumber
                :value="jobTotal"
                :animate="false"
              />
              MATCHED</span
            >
            <span aria-hidden="true">·</span>
            <span><AnimatedNumber :value="gapSkills.length" :animate="false" /> GAPS</span>
          </span>
        </span>
      </span>

      <span
        class="flex w-full min-w-0 max-w-[140px] flex-col font-mono text-[12px] uppercase leading-[1.3] tracking-[0.08em] max-[900px]:hidden"
        data-testid="job-source"
      >
        <span
          class="min-w-0 truncate"
          :class="hasAgent ? 'text-lime' : 'invisible'"
          :aria-hidden="!hasAgent"
          data-testid="job-agent"
          >{{ agentLabel }}</span
        >
        <span
          class="min-w-0 truncate"
          :class="hasAgent ? 'text-blue' : isBoard ? 'text-lime' : 'text-blue'"
          :title="hasAgent ? `via ${sourceLabel}` : sourceLabel"
          data-testid="job-board"
          >{{ sourceLabel }}</span
        >
        <span
          class="truncate normal-case text-[11px] tracking-[0.03em] text-amber"
          :title="job.company"
          data-testid="job-company"
          >{{ job.company || '—' }}</span
        >
      </span>

      <!-- Status on the right; the filter badge lives in the bottom-right corner. -->
      <span
        class="truncate font-mono text-[9.5px] uppercase leading-[1.35] tracking-[0.06em] max-[900px]:hidden"
        :class="statusDetailClass"
        :title="statusDetail"
        data-testid="job-status-detail"
        >{{ statusLabel }}</span
      >
      <span
        class="text-right font-mono text-[10.5px] max-[900px]:hidden"
        :class="ageClass"
        data-testid="job-age"
        >{{ timeAgo(job.posted_at ?? job.first_seen_at) }}</span
      >
      <span class="dk-chev" :class="isFiltered ? 'border-white/70' : ''" aria-hidden="true"></span>

      <span
        class="absolute bottom-1.5 right-3 flex items-center gap-2 max-[900px]:hidden"
        data-testid="job-corner"
      >
        <span
          v-for="badge in visibleBadges"
          :key="badge.label"
          class="dk-chip border-white/25 px-1.5 py-[1px] text-[8.5px] tracking-[0.08em] text-paper/80"
          :title="`FILTERED: ${badge.reason}`"
          data-testid="job-filter-badge"
          >{{ badge.label }}</span
        >
        <span
          v-if="hiddenBadges"
          class="dk-chip border-white/25 px-1.5 py-[1px] text-[8.5px] tracking-[0.08em] text-paper/80"
          :title="hiddenBadgeTitle"
          data-testid="job-filter-overflow"
          >+{{ hiddenBadges }}</span
        >
        <BarcodeMark :seed="`job:${job.id}`" testid="job-barcode" :tone="isFiltered ? 'text-white/45' : undefined" />
      </span>
    </summary>

    <div
      class="grid grid-cols-[minmax(0,1fr)_320px] gap-10 px-1.5 pb-[30px] pl-[72px] pt-1.5 max-[1100px]:grid-cols-1 max-[1100px]:pl-1.5"
    >
      <div>
        <p v-if="description" class="dk-p">{{ description }}</p>
        <p v-else class="dk-p text-dim">No description on this posting.</p>

        <div v-if="job.match_data && !job.match_data.no_profile" class="mt-[18px]">
          <div class="dk-lbl">WHY THIS MATCH</div>
          <ul class="mt-2 grid list-none gap-1.5 p-0">
            <li
              v-for="reason in job.match_data.reasons"
              :key="reason"
              class="relative pl-3.5 font-mono text-[10.5px] uppercase tracking-[0.03em] text-muted"
            >
              <span class="absolute left-0 top-1.5 block h-[5px] w-[5px] bg-lime" aria-hidden="true"></span>
              {{ reason }}
            </li>
          </ul>
        </div>

        <p v-if="job.match_data?.no_profile" class="mt-4 font-mono text-[10.5px] uppercase tracking-[0.06em] text-muted">
          NEUTRAL SCORE 5.0 — IMPORT YOUR RESUME TO SCORE THIS ROLE ·
          <button type="button" class="link-quiet underline" @click="setView('profile')">PROFILE</button>
        </p>
      </div>

      <div class="border-l border-white/8 pl-6 max-[1100px]:border-l-0 max-[1100px]:border-t max-[1100px]:border-white/8 max-[1100px]:pl-0 max-[1100px]:pt-4">
        <template v-if="job.match_data && !job.match_data.no_profile">
          <div class="dk-lbl">MATCH BREAKDOWN</div>
          <div class="mt-2">
            <MatchBreakdown :match="job.match_data" />
          </div>

          <template v-if="coveragePct !== null">
            <div
              class="mt-[18px] flex items-baseline justify-between gap-3"
              title="Share of the posting's requested skills that are on your CV. The score uses the weighted STACK above."
            >
              <div class="dk-lbl">SKILL COVERAGE</div>
              <b
                :class="['font-mono text-[15px] font-bold tabular', coverageClass]"
                data-testid="coverage-value"
                ><AnimatedNumber :value="coveragePct ?? 0" />%</b
              >
            </div>
            <span class="dk-bar mt-1.5" aria-hidden="true">
              <i :style="{ width: `${coveragePct}%`, background: coverageColor }"></i>
            </span>
            <p class="mt-1 font-mono text-[9px] uppercase tracking-[0.06em] text-dim">
              <AnimatedNumber :value="matchedSkills.length" :animate="false" /> OF
              <AnimatedNumber :value="jobTotal" :animate="false" /> REQUESTED SKILLS ON YOUR CV
            </p>
          </template>

          <template v-if="matchedSkills.length">
            <div class="dk-lbl mt-[18px]">
              MATCHED · <AnimatedNumber :value="matchedSkills.length" :animate="false" />
            </div>
            <p class="mt-1 font-mono text-[9px] uppercase tracking-[0.06em] text-dim">
              IN THE POSTING AND ON YOUR CV
            </p>
            <div class="mt-2 flex flex-wrap gap-1.5" data-testid="skills-matched">
              <span
                v-for="skill in matchedView.shown"
                :key="skill"
                class="dk-chip dk-chip-lime"
                >{{ skill }}</span
              >
              <span v-if="matchedView.hidden" class="dk-chip text-dim"
                >+{{ matchedView.hidden }} MORE</span
              >
            </div>
          </template>

          <template v-if="gapSkills.length">
            <div class="dk-lbl mt-4">GAPS · <AnimatedNumber :value="gapSkills.length" :animate="false" /></div>
            <p class="mt-1 font-mono text-[9px] uppercase tracking-[0.06em] text-dim">
              MENTIONED IN THE POSTING, NOT ON YOUR CV
            </p>
            <div class="mt-2 flex flex-wrap gap-1.5" data-testid="skills-gaps">
              <span v-for="skill in gapView.shown" :key="skill" class="dk-chip">{{ skill }}</span>
              <span v-if="gapView.hidden" class="dk-chip text-dim">+{{ gapView.hidden }} MORE</span>
            </div>
          </template>

          <template v-if="otherSkills.length">
            <div class="dk-lbl mt-4">
              YOUR OTHER SKILLS · <AnimatedNumber :value="otherSkills.length" :animate="false" />
            </div>
            <p class="mt-1 font-mono text-[9px] uppercase tracking-[0.06em] text-dim">
              ON YOUR CV, NOT MENTIONED IN THE POSTING
            </p>
            <div class="mt-2 flex flex-wrap gap-1.5" data-testid="skills-other">
              <span v-for="skill in otherView.shown" :key="skill" class="dk-chip text-dim">{{
                skill
              }}</span>
              <span v-if="otherView.hidden" class="dk-chip text-dim">+{{ otherView.hidden }} MORE</span>
            </div>
          </template>
        </template>
        <p v-else class="dk-lbl">NEUTRAL SCORE — NO RESUME</p>

        <div class="mt-3.5 flex flex-wrap gap-2">
          <button type="button" class="dk-btn dk-btn-primary" @click="openJob(job)">OPEN ROLE</button>
          <button
            v-if="job.status !== 'shortlisted' && job.status !== 'filtered_out'"
            type="button"
            class="dk-btn"
            @click="updateJobStatus(job, 'shortlisted')"
          >
            SHORTLIST
          </button>
          <button
            v-if="job.status !== 'applied'"
            type="button"
            class="dk-btn"
            @click="updateJobStatus(job, 'applied')"
          >
            APPLIED
          </button>
          <button
            v-if="job.status === 'dismissed' || job.status === 'filtered_out'"
            type="button"
            class="dk-btn"
            @click="restore"
          >
            RESTORE
          </button>
          <button
            v-else
            type="button"
            class="dk-btn"
            @click="updateJobStatus(job, 'dismissed')"
          >
            DISMISS
          </button>
        </div>
      </div>
    </div>
  </details>
</template>
