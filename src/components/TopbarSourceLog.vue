<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

import { setView, state, timeAgo } from '../lib/store';

const tick = ref(Date.now());
let timer: ReturnType<typeof setInterval> | null = null;

onMounted(() => {
  timer = setInterval(() => {
    tick.value = Date.now();
  }, 30_000);
});

onBeforeUnmount(() => {
  if (timer) clearInterval(timer);
});

const entries = computed(() => {
  void tick.value;
  return state.sourceLog.slice(0, 3).map((entry) => ({
    ...entry,
    age: timeAgo(entry.at),
  }));
});
const placeholders = computed(() => Math.max(0, 3 - entries.value.length));

function openLogs() {
  state.logLevel = 'all';
  setView('logs');
}
</script>

<template>
  <div
    class="flex w-[230px] shrink-0 flex-col gap-[1px] border-r border-white/8 pr-4 font-mono text-[8.5px] uppercase leading-[11px] tracking-[0.06em] text-dim max-[1100px]:w-[170px] max-[900px]:w-full max-[900px]:border-r-0 max-[900px]:pr-0"
    data-testid="topbar-source-log"
    title="Latest sources processed — click to open Logs"
  >
    <button
      v-for="(entry, index) in entries"
      :key="`${entry.source}-${entry.at}`"
      type="button"
      class="flex w-full items-center gap-2 overflow-hidden text-left transition-colors hover:text-paper"
      :class="{ 'max-[1100px]:hidden': index > 0 }"
      :data-testid="`topbar-source-log-${index}`"
      :title="`${entry.source} · ${entry.inserted} inserted · ${entry.updated} updated · ${entry.filtered} filtered${entry.error ? ` · ${entry.error}` : ''}`"
      @click="openLogs"
    >
      <span class="min-w-0 flex-1 truncate">{{ entry.source }}</span>
      <span v-if="!entry.ok" class="shrink-0 text-err">ERR</span>
      <span v-else class="shrink-0 text-lime">+{{ entry.inserted }}</span>
      <span class="w-[28px] shrink-0 text-right text-dim">{{ entry.age }}</span>
    </button>

    <button
      v-for="index in placeholders"
      :key="`placeholder-${index}`"
      type="button"
      class="flex w-full items-center text-left text-dim/60 transition-colors hover:text-muted"
      :class="{ 'max-[1100px]:hidden': entries.length + index > 1 }"
      :data-testid="`topbar-source-log-${entries.length + index - 1}`"
      @click="openLogs"
    >
      WAITING FOR SOURCE
    </button>
  </div>
</template>
