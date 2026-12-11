<script setup lang="ts">
import { computed } from 'vue';

import LogTerminal from '../components/LogTerminal.vue';
import AnimatedNumber from '../components/AnimatedNumber.vue';
import WorkerCard from '../components/WorkerCard.vue';
import BarcodeMark from '../components/BarcodeMark.vue';
import { clearLogs, latestLogRunId, runCycleNow, state } from '../lib/store';

const levels = [
  { value: 'all', label: 'ALL' },
  { value: 'running', label: 'RUNNING' },
  { value: 'warn', label: 'WARN' },
  { value: 'error', label: 'ERROR' },
];

const running = computed(() => state.status?.running ?? false);
const summary = computed(() => state.status?.last_summary ?? null);

const cells = computed(() => [
  { label: 'FETCHED', value: summary.value?.fetched ?? 0, decimals: 0, tone: '', testid: 'cycle-fetched' },
  {
    label: 'INSERTED',
    value: summary.value?.inserted ?? 0,
    decimals: 0,
    tone: 'text-lime',
    testid: 'cycle-inserted',
  },
  {
    label: 'UPDATED',
    value: summary.value?.updated ?? 0,
    decimals: 0,
    tone: '',
    testid: 'cycle-updated',
  },
  {
    label: 'FILTERED',
    value: summary.value?.filtered_out ?? 0,
    decimals: 0,
    tone: '',
    testid: 'cycle-filtered',
  },
  {
    label: 'ERRORS',
    value: summary.value?.errors ?? 0,
    decimals: 0,
    tone: summary.value?.errors ? 'text-err' : 'text-lime',
    testid: 'cycle-errors',
  },
  {
    label: 'TOTAL JOBS',
    value: state.stats?.total ?? state.status?.total_jobs ?? 0,
    decimals: 0,
    tone: '',
    testid: 'cycle-total-jobs',
  },
]);
</script>

<template>
  <section
    aria-label="Logs"
    data-testid="view-logs"
    class="flex h-[calc(100vh-156px)] min-h-[560px] flex-col max-[1100px]:h-auto max-[1100px]:min-h-0"
  >
    <div class="flex shrink-0 items-end justify-between gap-8 border-b border-white/8 pb-[22px] max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <div class="dk-eyebrow">WORKER TELEMETRY // TAIL -F</div>
        <h1 class="dk-h1">LOGS</h1>
        <p class="dk-sub">
          LIVE FEED · RUN #{{ latestLogRunId() ?? summary?.run_id ?? '—' }} · {{ (summary?.trigger ?? 'manual').toUpperCase() }}
          <span v-if="summary?.finished_at"> · <AnimatedNumber :value="summary?.fetched ?? 0" /> FETCHED</span>
        </p>
        <BarcodeMark seed="view:logs" testid="barcode" tone="text-white/15" class="mt-3" />
      </div>
      <div class="shrink-0 pb-1.5">
        <span class="inline-flex items-center gap-2 font-mono text-[11px] uppercase tracking-[0.14em] text-lime" data-testid="live-badge">
          <i :class="['block h-1.5 w-1.5 rounded-full bg-lime', running ? 'pulse-dot' : '']" aria-hidden="true"></i>
          {{ running ? 'RUNNING' : 'LIVE' }}
        </span>
      </div>
    </div>

    <div class="mt-6 flex items-center justify-between font-mono text-[9px] uppercase tracking-[0.14em] text-dim">
      <span>LAST RUN</span>
      <span>TOTAL JOBS IS CURRENT</span>
    </div>
    <div class="mt-2 grid shrink-0 grid-cols-6 border border-white/8 max-[900px]:grid-cols-3" data-testid="cycle-strip">
      <div v-for="cell in cells" :key="cell.label" class="border-r border-white/8 px-4 py-3.5 last:border-r-0 max-[900px]:border-b max-[900px]:border-white/8">
        <span class="block font-mono text-[9px] uppercase tracking-[0.16em] text-dim">{{ cell.label }}</span>
        <b :data-testid="cell.testid" :class="['mt-1 block font-mono text-xl font-bold tabular', cell.tone]"><AnimatedNumber :value="cell.value" :decimals="cell.decimals" /></b>
      </div>
    </div>

    <div class="mt-6 grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_320px] gap-7 max-[1100px]:grid-cols-1">
      <LogTerminal />

      <aside class="dk-scroll min-h-0 overflow-y-auto pr-1 max-[1100px]:overflow-visible max-[1100px]:pr-0">
        <WorkerCard />

        <div class="dk-card mt-5">
          <div class="dk-card-h">LEVELS</div>
          <div class="dk-card-b">
            <div class="flex flex-wrap gap-1.5">
              <button
                v-for="level in levels"
                :key="level.value"
                type="button"
                class="dk-chip cursor-pointer"
                :class="state.logLevel === level.value ? (level.value === 'error' ? 'dk-chip-err' : 'dk-chip-lime') : ''"
                :data-testid="`log-level-${level.value}`"
                @click="state.logLevel = level.value"
              >
                {{ level.label }}
              </button>
            </div>

            <div class="mt-3 flex flex-wrap gap-1.5">
              <button
                type="button"
                class="dk-btn px-2 py-1 text-[9.5px]"
                :aria-pressed="state.logAutoscroll"
                data-testid="autoscroll-toggle"
                @click="state.logAutoscroll = !state.logAutoscroll"
              >
                AUTOSCROLL {{ state.logAutoscroll ? 'ON' : 'OFF' }}
              </button>
              <button type="button" class="dk-btn px-2 py-1 text-[9.5px]" data-testid="clear-logs" @click="clearLogs">
                CLEAR
              </button>
              <button type="button" class="dk-btn dk-btn-primary px-2 py-1 text-[9.5px]" data-testid="logs-run-now" @click="runCycleNow">
                RUN NOW
              </button>
            </div>
          </div>
        </div>
      </aside>
    </div>
  </section>
</template>
