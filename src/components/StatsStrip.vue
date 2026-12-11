<script setup lang="ts">
import { computed } from 'vue';

import { scoreTone, state } from '../lib/store';
import AnimatedNumber from './AnimatedNumber.vue';
import BarcodeMark from './BarcodeMark.vue';

const items = computed(() => {
  const stats = state.stats;
  if (!stats) return [];
  return [
    { label: 'TOTAL', value: stats.total, decimals: 0, tone: '', title: '', hintValue: undefined },
    { label: 'NEW', value: stats.new, decimals: 0, tone: '', title: '', hintValue: undefined },
    {
      label: 'SHORTLISTED',
      value: stats.shortlisted,
      decimals: 0,
      tone: '',
      title: '',
      hintValue: undefined,
    },
    { label: 'APPLIED', value: stats.applied, decimals: 0, tone: '', title: '', hintValue: undefined },
    {
      label: 'IN VIEW',
      value: state.viewCount,
      decimals: 0,
      tone: '',
      hintValue: stats.total,
      title: 'Jobs matching the current list filters',
    },
    {
      label: 'AVG SCORE',
      value: stats.avg_score,
      decimals: 1,
      tone: scoreTone(stats.avg_score),
      title: 'Average score of active jobs (excludes filtered out/dismissed)',
      hintValue: undefined,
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
        ><AnimatedNumber :value="item.value" :decimals="item.decimals" /></b
      >
      <span
        v-if="item.hintValue !== undefined"
        class="mt-0.5 block font-mono text-[8.5px] uppercase tracking-[0.08em] text-dim"
        >OF <AnimatedNumber :value="item.hintValue" /></span
      >
      <BarcodeMark
        :seed="`stat:${item.label.toLowerCase().replace(' ', '-')}`"
        testid="barcode"
        tone="text-white/12"
        class="mt-1.5"
      />
    </div>
  </div>
</template>
