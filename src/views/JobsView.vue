<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';

import FilterBar from '../components/FilterBar.vue';
import AnimatedNumber from '../components/AnimatedNumber.vue';
import BarcodeMark from '../components/BarcodeMark.vue';
import JobRow from '../components/JobRow.vue';
import StatsStrip from '../components/StatsStrip.vue';
import { loadMoreJobs, markNewSinceSeen, runCycleNow, scoreTone, setView, state, timeAgo, toggleNewSince } from '../lib/store';

const jobs = computed(() => state.jobs);
const stats = computed(() => state.stats);
const hasProfile = computed(() => !!state.profile);
const lastRun = computed(() => (state.status?.last_run_at ? timeAgo(state.status.last_run_at) : '—'));
const runId = computed(() => state.status?.last_summary?.run_id ?? '—');
const sortLabel = computed(
  () =>
    ({
      score_desc: 'SCORE ↓',
      score_asc: 'SCORE ↑',
      newest: 'NEWEST',
      oldest: 'OLDEST',
      coverage: 'COVERAGE ↓',
    })[state.query.sort ?? 'score_desc'] ?? 'SCORE ↓'
);

const sentinel = ref<HTMLElement | null>(null);
let observer: IntersectionObserver | null = null;

const loadedPct = computed(() => {
  if (!state.viewCount) return 0;
  return Math.min(100, Math.round((jobs.value.length / state.viewCount) * 100));
});
const hasMore = computed(() => jobs.value.length < state.viewCount);

function nearBottom() {
  const el = sentinel.value;
  return !!el && el.getBoundingClientRect().top < window.innerHeight + 600;
}

function maybeLoadMore() {
  if (nearBottom()) void loadMoreJobs();
}

onMounted(() => {
  observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((entry) => entry.isIntersecting)) void loadMoreJobs();
    },
    { rootMargin: '600px 0px' }
  );
  if (sentinel.value) observer.observe(sentinel.value);
});

onUnmounted(() => {
  observer?.disconnect();
  observer = null;
});

// A short page can still leave the sentinel on screen; keep filling the viewport.
watch(
  () => jobs.value.length,
  async () => {
    await nextTick();
    maybeLoadMore();
  },
  { flush: 'post' }
);

// Filter/search changes start a new list: back to the top.
watch(
  () => JSON.stringify(state.query),
  () => window.scrollTo({ top: 0 })
);
</script>

<template>
  <section aria-label="Jobs" data-testid="view-jobs">
    <div class="flex items-end justify-between gap-8 border-b border-white/8 pb-[22px] max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <div class="dk-eyebrow">PROJECT APPLY // INBOUND MANIFEST</div>
        <h1 class="dk-h1">OPEN<br />POSITIONS</h1>
        <p class="dk-sub" data-testid="jobs-subtitle">
          <AnimatedNumber :value="stats?.total ?? 0" /> TRACKED ·
          <AnimatedNumber :value="stats?.new ?? 0" /> NEW ·
          <AnimatedNumber :value="stats?.shortlisted ?? 0" /> SHORTLISTED · UPDATED {{ lastRun }}
        </p>
        <BarcodeMark seed="view:jobs" testid="barcode" tone="text-white/15" class="mt-3" />
      </div>
      <div class="shrink-0 pb-1.5 text-right">
        <div class="dk-lbl">AVG SCORE</div>
        <div
          class="font-mono text-[44px] font-bold leading-none tracking-[-0.03em]"
          :class="scoreTone(stats?.avg_score ?? 0)"
          data-testid="avg-score"
        >
          <AnimatedNumber :value="stats?.avg_score ?? 0" :decimals="1" /><span class="text-[13px] tracking-normal text-dim">/10</span>
        </div>
      </div>
    </div>

    <StatsStrip />

    <FilterBar />

    <div
      v-if="state.newSinceCount"
      class="mt-3 flex flex-wrap items-center justify-between gap-3 border border-lime/25 px-4 py-2"
      data-testid="new-since-banner"
    >
      <span class="flex items-center gap-2 font-mono text-[10px] uppercase tracking-[0.1em] text-lime">
        <span class="pulse-dot" aria-hidden="true"></span>
        +<AnimatedNumber :value="state.newSinceCount" /> ROLES DISCOVERED SINCE YOUR LAST VISIT
        <BarcodeMark seed="banner:new-since" testid="barcode" tone="text-lime/40" class="max-[900px]:hidden" />
      </span>
      <span class="flex gap-2">
        <button type="button" class="dk-btn" data-testid="new-since-toggle" @click="toggleNewSince">
          {{ state.query.new_since ? 'CLEAR' : 'SHOW' }}
        </button>
        <button type="button" class="dk-btn" data-testid="new-since-seen" @click="markNewSinceSeen">
          MARK SEEN
        </button>
      </span>
    </div>

    <div
      v-if="!hasProfile"
      class="mt-4 flex flex-wrap items-center justify-between gap-4 border border-white/18 px-4 py-3"
      data-testid="no-profile-banner"
    >
      <span class="font-mono text-[10.5px] uppercase tracking-[0.08em] text-muted">
        NO RESUME IMPORTED — EVERY ROLE IS SCORED NEUTRAL 5.0 UNTIL YOU IMPORT ONE
      </span>
      <button type="button" class="dk-btn" @click="setView('profile')">IMPORT RESUME</button>
    </div>

    <div
      v-if="!jobs.length"
      class="flex flex-col items-center gap-4 border border-dashed border-white/18 px-6 py-16 text-center"
      data-testid="jobs-empty"
    >
      <p class="font-mono text-[11px] uppercase tracking-[0.1em] text-muted">NO ROLES IN THIS VIEW</p>
      <div class="flex gap-2">
        <button type="button" class="dk-btn dk-btn-primary" @click="runCycleNow">RUN WORKER NOW</button>
        <button type="button" class="dk-btn" @click="setView('settings')">REVIEW SOURCES</button>
      </div>
    </div>

    <div v-else class="border-t border-white/8" data-testid="job-list">
      <JobRow
        v-for="job in jobs"
        :key="job.id"
        v-memo="[job.id, job.score, job.status, job.match_data]"
        :job="job"
      />
    </div>

    <div ref="sentinel" class="h-px w-full" aria-hidden="true"></div>

    <div v-if="jobs.length && hasMore" class="py-3" data-testid="load-progress">
      <span
        class="dk-bar"
        role="progressbar"
        :aria-valuenow="loadedPct"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-label="`${jobs.length} of ${state.viewCount} loaded`"
      >
        <i :style="{ width: `${loadedPct}%`, transition: 'width 0.2s ease' }"></i>
      </span>
    </div>
    <p
      v-else-if="jobs.length"
      class="m-0 py-3 text-center font-mono text-[9px] uppercase tracking-[0.14em] text-dim"
      data-testid="list-end"
    >
      END OF LIST · <AnimatedNumber :value="jobs.length" /> ROLES
    </p>

    <div
      class="flex items-center justify-between gap-4 border-t border-white/8 py-4 font-mono text-[9.5px] uppercase tracking-[0.14em] text-dim max-[900px]:flex-col max-[900px]:items-start"
    >
      <span><AnimatedNumber :value="jobs.length" /> LOADED OF <AnimatedNumber :value="state.viewCount" /> · SORT: {{ sortLabel }}</span>
      <span>RUN #{{ runId }} · {{ lastRun }} · LOCAL DB</span>
    </div>
  </section>
</template>
