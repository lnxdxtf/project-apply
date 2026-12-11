<script setup lang="ts">
import { computed } from 'vue';

import { latestLogRunId, state, timeAgo } from '../lib/store';
import AnimatedNumber from './AnimatedNumber.vue';
import BarcodeMark from './BarcodeMark.vue';

const status = computed(() => state.status);
const running = computed(() => status.value?.running ?? false);
const summary = computed(() => status.value?.last_summary ?? null);

const interval = computed(() => state.settings?.schedule.interval_minutes ?? 0);

const nextRun = computed(() => {
  if (running.value) return 'RUNNING';
  if (!interval.value) return 'MANUAL';
  if (!status.value?.last_run_at) return 'ON START';
  const next = new Date(status.value.last_run_at).getTime() + interval.value * 60_000;
  const minutes = Math.max(0, Math.round((next - Date.now()) / 60_000));
  return `${minutes} MIN`;
});

const lastRun = computed(() => (status.value?.last_run_at ? timeAgo(status.value.last_run_at) : '—'));
</script>

<template>
  <div class="dk-card" data-testid="worker-card">
    <div class="dk-card-h">
      WORKER
      <BarcodeMark seed="worker:card" testid="barcode" tone="text-white/15" class="ml-auto" />
      <span class="dk-chip" :class="running ? 'dk-chip-lime' : ''">{{ running ? 'RUNNING' : 'IDLE' }}</span>
    </div>
    <div class="dk-card-b">
      <div class="flex items-center gap-3">
        <span class="relative block h-[30px] w-[30px] shrink-0 rounded-full border border-white/18">
          <span
            :class="[
              'absolute inset-[7px] rounded-full',
              running ? 'bg-lime pulse-dot' : 'bg-dim',
            ]"
            aria-hidden="true"
          ></span>
        </span>
        <div>
          <b class="text-[15px]">{{ running ? 'ACTIVE' : 'IDLE' }}</b>
          <div class="dk-lbl">STATE · RUN #{{ latestLogRunId() ?? summary?.run_id ?? '—' }}</div>
        </div>
      </div>

      <div class="mt-3">
        <div class="dk-kv"><span>LAST RUN</span><b>{{ lastRun }}</b></div>
        <div class="dk-kv"><span>NEXT RUN</span><b>{{ nextRun }}</b></div>
        <div class="dk-kv"><span>TOTAL JOBS</span><b data-testid="worker-total-jobs"><AnimatedNumber :value="status?.total_jobs ?? 0" /></b></div>
        <div class="dk-kv"><span>TOTAL LOGS</span><b data-testid="worker-total-logs"><AnimatedNumber :value="status?.total_logs ?? 0" /></b></div>
        <div class="dk-kv"><span>DB PATH</span><b class="max-w-[190px] truncate" :title="status?.db_path">{{ status?.db_path ?? '—' }}</b></div>
      </div>
    </div>
  </div>
</template>
