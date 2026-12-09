<script setup lang="ts">
import { computed } from 'vue';

import { fmtNumber, state } from '../lib/store';

/** Dominant rule that produced the filtered_out rows, plus the full breakdown. */
const filtered = computed(() => {
  const stats = state.stats;
  if (!stats) return null;
  const entries = [
    { label: 'LOCATION', value: stats.filtered_location },
    { label: 'REMOTE', value: stats.filtered_remote },
    { label: 'KEYWORDS', value: stats.filtered_keywords },
    { label: 'TITLE', value: stats.filtered_title },
    { label: 'SCORE', value: stats.filtered_score },
    { label: 'OTHER', value: stats.filtered_other },
  ]
    .filter((entry) => entry.value > 0)
    .sort((a, b) => b.value - a.value);
  if (!entries.length) return null;
  return {
    hint: `${entries[0].label} · ${fmtNumber(entries[0].value)}`,
    title: `Excluded by your saved rules: ${entries
      .map((entry) => `${entry.label.toLowerCase()} ${fmtNumber(entry.value)}`)
      .join(' · ')}`,
  };
});

const items = computed(() => {
  const stats = state.stats;
  if (!stats) return [];
  return [
    { label: 'TOTAL', value: fmtNumber(stats.total), tone: '' },
    { label: 'NEW', value: fmtNumber(stats.new), tone: '' },
    { label: 'SHORTLISTED', value: fmtNumber(stats.shortlisted), tone: '' },
    { label: 'APPLIED', value: fmtNumber(stats.applied), tone: '' },
    {
      label: 'FILTERED OUT',
      value: fmtNumber(stats.filtered_out),
      tone: '',
      hint: filtered.value?.hint ?? '',
      title: filtered.value?.title ?? '',
    },
    {
      label: 'AVG SCORE',
      value: stats.avg_score.toFixed(1),
      tone: 'text-lime',
    },
  ];
});
</script>

<template>
  <div
    class="grid grid-cols-6 border-b border-white/8 max-[900px]:grid-cols-3"
    data-testid="stats-strip"
  >
    <div
      v-for="item in items"
      :key="item.label"
      class="border-r border-white/8 py-[18px] pr-[18px] last:border-r-0 max-[900px]:px-3 max-[900px]:py-3"
      :data-testid="`stat-${item.label.toLowerCase().replace(' ', '-')}`"
      :title="item.title"
    >
      <span class="block font-mono text-[9.5px] uppercase tracking-[0.18em] text-dim">{{
        item.label
      }}</span>
      <b
        :class="[
          'mt-1.5 block font-mono text-2xl font-bold tracking-[-0.02em] tabular max-[900px]:text-xl',
          item.tone,
        ]"
        >{{ item.value }}</b
      >
      <span
        v-if="item.hint"
        class="mt-0.5 block font-mono text-[8.5px] uppercase tracking-[0.08em] text-dim"
        >{{ item.hint }}</span
      >
    </div>
  </div>
</template>
