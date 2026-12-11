<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';

import { clock, state } from '../lib/store';
import type { LogEntry } from '../lib/types';
import BarcodeMark from './BarcodeMark.vue';

const SPINNER = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
const MAX_RUNS = 20;

const scrollArea = ref<HTMLElement | null>(null);
const frame = ref(0);
const collapsed = ref<Set<string>>(new Set());
const touched = ref<Set<string>>(new Set());
let spinnerTimer: ReturnType<typeof setInterval> | null = null;

interface RunGroup {
  key: string;
  runId: number | null;
  header: LogEntry | null;
  lines: LogEntry[];
  status: string;
  time: string;
}

const hasRunning = computed(() => state.logs.some((log) => log.level === 'running'));

const groups = computed<RunGroup[]>(() => {
  const map = new Map<string, RunGroup>();
  for (const log of state.logs) {
    if (state.logLevel !== 'all' && log.level !== state.logLevel) continue;
    const key = log.run_id === null ? 'system' : `run-${log.run_id}`;
    let group = map.get(key);
    if (!group) {
      group = {
        key,
        runId: log.run_id,
        header: null,
        lines: [],
        status: 'ok',
        time: log.updated_at ?? log.ts,
      };
      map.set(key, group);
    }
    if (log.scope === 'worker') {
      group.header = log;
      group.status = log.level;
      group.time = log.updated_at ?? log.ts;
    } else {
      group.lines.push(log);
    }
  }
  return [...map.values()]
    .sort((a, b) => (a.runId ?? 0) - (b.runId ?? 0))
    .slice(-MAX_RUNS);
});

const lastKey = computed(() => groups.value.at(-1)?.key ?? '');

function isCollapsed(key: string): boolean {
  if (touched.value.has(key)) return collapsed.value.has(key);
  return key !== lastKey.value;
}

function toggle(key: string) {
  touched.value.add(key);
  if (collapsed.value.has(key)) collapsed.value.delete(key);
  else collapsed.value.add(key);
}

function icon(level: string): string {
  if (level === 'running') return SPINNER[frame.value % SPINNER.length];
  if (level === 'ok') return '✓';
  if (level === 'warn') return '!';
  if (level === 'error') return '✕';
  return '·';
}

function tone(level: string): string {
  switch (level) {
    case 'ok':
      return 'text-lime';
    case 'warn':
      return 'text-[#FFC24D]';
    case 'error':
      return 'text-err';
    case 'running':
      return 'text-muted';
    default:
      return 'text-[#C9C9D0]';
  }
}

async function scrollToBottom() {
  await nextTick();
  const element = scrollArea.value;
  if (element) element.scrollTop = element.scrollHeight;
}

watch(
  () => state.logs.length,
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

onMounted(() => {
  spinnerTimer = setInterval(() => {
    if (hasRunning.value) frame.value = (frame.value + 1) % SPINNER.length;
  }, 110);
  if (state.logAutoscroll) void scrollToBottom();
});

onUnmounted(() => {
  if (spinnerTimer) clearInterval(spinnerTimer);
});
</script>

<template>
  <div class="flex h-full min-h-0 flex-col border border-white/8 bg-[#040405]" data-testid="log-terminal">
    <div
      class="flex shrink-0 items-center justify-between border-b border-white/8 px-3 py-1.5 font-mono text-[9px] uppercase tracking-[0.18em] text-dim"
    >
      <span>TAIL -F</span>
      <span>{{ state.logs.length }} LINES · {{ groups.length }} RUNS</span>
    </div>

    <div
      v-if="!groups.length"
      class="grid flex-1 place-items-center px-4 py-10 text-center font-mono text-[11px] uppercase tracking-[0.1em] text-dim"
      data-testid="logs-empty"
    >
      NO LOGS IN THIS VIEW — RUN THE WORKER
    </div>

    <div
      v-else
      ref="scrollArea"
      class="dk-scroll min-h-0 flex-1 overflow-y-auto py-1.5 font-mono text-[11px] leading-[1.45]"
      data-testid="log-scroll"
    >
      <section v-for="group in groups" :key="group.key" :data-testid="`log-group-${group.key}`">
        <button
          type="button"
          class="flex w-full items-center gap-2 border-0 bg-transparent px-3 py-1 text-left transition-colors hover:bg-white/[0.03]"
          :data-testid="`log-group-toggle-${group.key}`"
          @click="toggle(group.key)"
        >
          <span :class="['w-3 shrink-0 text-center', tone(group.status)]">{{ icon(group.status) }}</span>
          <span class="text-[9px] text-dim">{{ isCollapsed(group.key) ? '▸' : '▾' }}</span>
          <span class="font-mono text-[10px] uppercase tracking-[0.12em] text-paper">
            {{ group.runId !== null ? `RUN #${group.runId}` : 'SYSTEM' }}
          </span>
          <BarcodeMark
            :seed="`run:${group.runId ?? 'system'}`"
            testid="barcode"
            tone="text-white/15"
            class="hidden min-[900px]:flex"
          />
          <span class="text-[9.5px] text-dim">{{ clock(group.time) }}</span>
          <span class="min-w-0 flex-1 truncate text-right text-[10px] text-muted">
            {{ group.header?.message ?? 'system messages' }}
          </span>
        </button>

        <div v-if="!isCollapsed(group.key)" class="pb-1">
          <div v-for="log in group.lines" :key="log.id" :data-testid="'log-line'">
            <div class="grid grid-cols-[14px_140px_minmax(0,1fr)] items-start gap-2 px-3 py-0.5 max-[900px]:grid-cols-[14px_minmax(0,1fr)]">
              <span :class="['text-center text-[10px]', tone(log.level)]">{{ icon(log.level) }}</span>
              <span class="truncate text-[9.5px] uppercase tracking-[0.08em] text-dim max-[900px]:hidden">{{ log.scope }}</span>
              <span :class="['break-words', tone(log.level)]">{{ log.message }}</span>
            </div>
            <div
              v-if="log.error"
              class="grid grid-cols-[14px_140px_minmax(0,1fr)] gap-2 px-3 py-0.5 max-[900px]:grid-cols-[14px_minmax(0,1fr)]"
            >
              <span class="text-center text-[10px] text-err">↳</span>
              <span class="max-[900px]:hidden"></span>
              <span class="break-words text-[10.5px] text-err">{{ log.error }}</span>
            </div>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>
