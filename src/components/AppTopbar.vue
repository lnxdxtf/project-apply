<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';

import { runCycleNow, setView, state, utcClock, type ViewKey } from '../lib/store';
import BarcodeMark from './BarcodeMark.vue';
import TopbarSourceLog from './TopbarSourceLog.vue';

const tabs: { key: ViewKey; index: string; label: string }[] = [
  { key: 'jobs', index: '01', label: 'JOBS' },
  { key: 'profile', index: '02', label: 'PROFILE' },
  { key: 'settings', index: '03', label: 'SETTINGS' },
  { key: 'logs', index: '04', label: 'LOGS' },
];

const running = computed(() => state.status?.running ?? false);
const now = ref(utcClock());
let timer: ReturnType<typeof setInterval> | null = null;

onMounted(() => {
  timer = setInterval(() => {
    now.value = utcClock();
  }, 30_000);
});

onUnmounted(() => {
  if (timer) clearInterval(timer);
});
</script>

<template>
  <header
    data-tauri-drag-region="deep"
    data-testid="app-topbar"
    class="flex h-[62px] items-stretch border-b border-white/8 bg-ink/94 backdrop-blur-[10px] max-[900px]:h-auto max-[900px]:flex-wrap"
  >
    <div
      class="flex items-center gap-3 border-r border-white/8 px-5 max-[900px]:border-r-0"
    >
      <span
        class="pointer-events-none relative block h-[26px] w-[26px] border border-white/18"
        aria-hidden="true"
      >
        <span class="absolute inset-[6px] bg-lime"></span>
        <span class="absolute left-0 right-0 top-1/2 h-px bg-white/18"></span>
      </span>
      <div class="pointer-events-none">
        <b
          class="block font-display text-[17px] font-extrabold uppercase leading-none tracking-[0.06em]"
          style="font-variation-settings: 'wdth' 72"
          >PROJECT APPLY</b
        >
        <small class="mt-[3px] block font-mono text-[8.5px] uppercase tracking-[0.2em] text-dim"
          >LOCAL-FIRST</small
        >
        <BarcodeMark seed="app:topbar" testid="barcode" tone="text-white/15" class="mt-1" />
      </div>
    </div>

    <nav class="flex min-w-0 flex-1 items-stretch max-[900px]:flex-wrap" aria-label="Sections">
      <button
        v-for="tab in tabs"
        :key="tab.key"
        type="button"
        :data-testid="`nav-${tab.key}`"
        :aria-current="state.view === tab.key ? 'page' : undefined"
        :class="[
          'flex items-center gap-2 border-0 bg-transparent px-5 font-mono text-[10.5px] uppercase tracking-[0.14em] transition-colors max-[900px]:px-3.5 max-[900px]:py-2.5',
          state.view === tab.key
            ? 'text-paper shadow-[inset_0_-2px_0_var(--color-lime)]'
            : 'text-muted hover:bg-white/[0.02] hover:text-paper',
        ]"
        @click="setView(tab.key)"
      >
        <span class="text-[9px] text-dim">{{ tab.index }}</span>
        {{ tab.label }}
      </button>
    </nav>

    <div
      class="ml-auto flex items-center gap-[18px] whitespace-nowrap border-l border-white/8 px-5 font-mono text-[10.5px] text-muted max-[900px]:w-full max-[900px]:justify-between max-[900px]:border-l-0 max-[900px]:border-t max-[900px]:border-white/8"
    >
      <TopbarSourceLog class="max-[1150px]:hidden" />
      <span class="inline-flex items-center gap-[7px] text-lime" data-testid="local-db">
        <i class="block h-1.5 w-1.5 rounded-full bg-lime" aria-hidden="true"></i>
        LOCAL DB
      </span>
      <span class="tabular">{{ now }}</span>
      <button
        type="button"
        class="dk-btn dk-btn-primary py-2"
        data-testid="run-now"
        :disabled="running"
        @click="runCycleNow"
      >
        {{ running ? 'RUNNING…' : 'RUN NOW' }}
      </button>
    </div>
  </header>
</template>
