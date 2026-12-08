<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue';

import { clock, state } from '../lib/store';

const scrollArea = ref<HTMLElement | null>(null);

const logs = computed(() =>
  state.logLevel === 'all' ? state.logs : state.logs.filter((log) => log.level === state.logLevel)
);

async function scrollToBottom() {
  await nextTick();
  const el = scrollArea.value;
  if (el) el.scrollTop = el.scrollHeight;
}

// Start at the newest line as soon as the view mounts.
onMounted(() => {
  if (state.logAutoscroll) void scrollToBottom();
});

watch(
  () => logs.value.length,
  () => {
    if (state.logAutoscroll) void scrollToBottom();
  }
);

watch(
  () => state.logAutoscroll,
  (enabled) => {
    if (enabled) void scrollToBottom();
  }
);

watch(
  () => state.logLevel,
  () => {
    if (state.logAutoscroll) void scrollToBottom();
  }
);

function levelClass(level: string): string {
  switch (level) {
    case 'success':
    case 'job':
      return 'text-lime';
    case 'warn':
      return 'text-[#FFC24D]';
    case 'error':
      return 'text-err';
    default:
      return 'text-[#C9C9D0]';
  }
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-col border border-white/8 bg-[#040405]" data-testid="log-terminal">
    <div
      v-if="!logs.length"
      class="grid flex-1 place-items-center px-4 py-10 text-center font-mono text-[11px] uppercase tracking-[0.1em] text-dim"
      data-testid="logs-empty"
    >
      NO LOGS IN THIS VIEW — RUN THE WORKER
    </div>
    <div
      v-else
      ref="scrollArea"
      class="dk-scroll min-h-0 flex-1 overflow-y-auto py-3"
      data-testid="log-scroll"
    >
      <div
        v-for="log in logs"
        :key="`${log.id}-${log.ts}`"
        class="grid grid-cols-[62px_118px_minmax(0,1fr)] gap-3 px-4 py-0.5 font-mono text-[11.5px] leading-[1.95] hover:bg-white/[0.028] max-[900px]:grid-cols-[52px_minmax(0,1fr)]"
        data-testid="log-line"
      >
        <span class="tabular text-dim">{{ clock(log.ts) }}</span>
        <span class="truncate text-muted max-[900px]:hidden">{{ log.scope }}</span>
        <span :class="['break-words', levelClass(log.level)]">{{ log.message }}</span>
      </div>
    </div>
  </div>
</template>
