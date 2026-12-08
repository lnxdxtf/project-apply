<script setup lang="ts">
import { computed } from 'vue';

import FilterBar from '../components/FilterBar.vue';
import JobRow from '../components/JobRow.vue';
import StatsStrip from '../components/StatsStrip.vue';
import { fmtNumber, runCycleNow, setView, state, timeAgo } from '../lib/store';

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
    })[state.query.sort ?? 'score_desc'] ?? 'SCORE ↓'
);
</script>

<template>
  <section aria-label="Jobs" data-testid="view-jobs">
    <div class="flex items-end justify-between gap-8 border-b border-white/8 pb-[22px] max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <div class="dk-eyebrow">PROJECT APPLY // INBOUND MANIFEST</div>
        <h1 class="dk-h1">OPEN<br />POSITIONS</h1>
        <p class="dk-sub" data-testid="jobs-subtitle">
          {{ fmtNumber(stats?.total ?? 0) }} TRACKED · {{ fmtNumber(stats?.new ?? 0) }} NEW ·
          {{ fmtNumber(stats?.shortlisted ?? 0) }} SHORTLISTED · UPDATED {{ lastRun }}
        </p>
      </div>
      <div class="shrink-0 pb-1.5 text-right">
        <div class="dk-lbl">AVG SCORE</div>
        <div class="font-mono text-[44px] font-bold leading-none tracking-[-0.03em] text-lime" data-testid="avg-score">
          {{ (stats?.avg_score ?? 0).toFixed(1) }}<span class="text-[13px] tracking-normal text-dim">/10</span>
        </div>
      </div>
    </div>

    <StatsStrip />

    <FilterBar />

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
      <JobRow v-for="job in jobs" :key="job.id" :job="job" />
    </div>

    <div
      class="flex items-center justify-between gap-4 border-t border-white/8 py-4 font-mono text-[9.5px] uppercase tracking-[0.14em] text-dim max-[900px]:flex-col max-[900px]:items-start"
    >
      <span>{{ fmtNumber(jobs.length) }} SHOWN · SORT: {{ sortLabel }}</span>
      <span>RUN #{{ runId }} · {{ lastRun }} · LOCAL DB</span>
    </div>
  </section>
</template>
