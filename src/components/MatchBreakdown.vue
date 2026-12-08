<script setup lang="ts">
import type { ScoreBreakdown } from '../lib/types';

const props = defineProps<{ match: ScoreBreakdown }>();

const rows = [
  { key: 'skills', label: 'SKILLS', max: 4, blue: false },
  { key: 'title', label: 'ROLE', max: 2.5, blue: true },
  { key: 'seniority', label: 'SENIORITY', max: 1.5, blue: false },
  { key: 'remote', label: 'REMOTE', max: 1, blue: false },
  { key: 'recency', label: 'RECENCY', max: 1, blue: false },
] as const;

function pct(key: (typeof rows)[number]['key'], max: number): string {
  const value = props.match[key] as number;
  return `${Math.min(100, Math.max(0, (value / max) * 100))}%`;
}
</script>

<template>
  <div class="flex flex-col gap-2.5" data-testid="match-breakdown">
    <div
      v-for="row in rows"
      :key="row.key"
      class="grid grid-cols-[74px_minmax(0,1fr)_50px] items-center gap-2.5 font-mono text-[10px] tracking-[0.06em] text-muted"
    >
      <span>{{ row.label }}</span>
      <span class="dk-bar">
        <i :style="{ width: pct(row.key, row.max), background: row.blue ? 'var(--color-blue)' : undefined }"></i>
      </span>
      <b class="text-right font-normal tabular text-paper"
        >{{ (match[row.key] as number).toFixed(1) }}/{{ row.max.toFixed(1) }}</b
      >
    </div>
  </div>
</template>
