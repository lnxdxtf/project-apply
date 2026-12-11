<script setup lang="ts">
import type { ScoreBreakdown } from '../lib/types';
import AnimatedNumber from './AnimatedNumber.vue';

const props = defineProps<{ match: ScoreBreakdown }>();

const rawRows = [
  { key: 'title', label: 'ROLE', max: 2.5 },
  { key: 'seniority', label: 'SENIORITY', max: 1.5 },
  { key: 'remote', label: 'REMOTE', max: 1 },
  { key: 'recency', label: 'RECENCY', max: 1 },
] as const;

function pct(value: number | undefined): number {
  return Math.round(Math.min(1, Math.max(0, value ?? 0)) * 100);
}

function barPct(key: (typeof rawRows)[number]['key'], max: number): string {
  const value = props.match[key] as number;
  return `${Math.min(100, Math.max(0, (value / max) * 100))}%`;
}
</script>

<template>
  <div class="flex flex-col gap-2.5" data-testid="match-breakdown">
    <div
      class="grid grid-cols-[74px_minmax(0,1fr)_50px] items-center gap-2.5 font-mono text-[10px] tracking-[0.06em] text-muted"
      title="Weighted stack: 25% dev floor + 75% of the posting's requested-skill coverage"
    >
      <span>STACK</span>
      <span class="dk-bar">
        <i :style="{ width: `${pct(match.stack)}%` }"></i>
      </span>
      <b class="text-right font-normal tabular text-paper"><AnimatedNumber :value="pct(match.stack)" />%</b>
    </div>

    <div
      class="grid grid-cols-[74px_minmax(0,1fr)_50px] items-center gap-2.5 font-mono text-[10px] tracking-[0.06em] text-muted"
      title="Role, seniority, remote and recency alignment"
    >
      <span>FIT</span>
      <span class="dk-bar">
        <i :style="{ width: `${pct(match.fit)}%`, background: 'var(--color-blue)' }"></i>
      </span>
      <b class="text-right font-normal tabular text-paper"><AnimatedNumber :value="pct(match.fit)" />%</b>
    </div>

    <div
      v-for="row in rawRows"
      :key="row.key"
      class="grid grid-cols-[74px_minmax(0,1fr)_50px] items-center gap-2.5 font-mono text-[10px] tracking-[0.06em] text-dim"
    >
      <span>{{ row.label }}</span>
      <span class="dk-bar">
        <i :style="{ width: barPct(row.key, row.max) }"></i>
      </span>
      <b class="text-right font-normal tabular text-muted"
        ><AnimatedNumber :value="(match[row.key] as number)" :decimals="1" />/{{ row.max.toFixed(1) }}</b
      >
    </div>

    <p class="m-0 font-mono text-[9px] uppercase tracking-[0.06em] text-dim">
      SCORE = FIT × STACK
    </p>
  </div>
</template>
