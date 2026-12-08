<script setup lang="ts">
import { computed, onMounted, onUnmounted } from 'vue';

import AppTitlebar from './components/AppTitlebar.vue';
import AppTopbar from './components/AppTopbar.vue';
import { dispose, init, state } from './lib/store';
import { initWindowControls } from './lib/window';
import JobsView from './views/JobsView.vue';
import LogsView from './views/LogsView.vue';
import ProfileView from './views/ProfileView.vue';
import SettingsView from './views/SettingsView.vue';

const booting = computed(() => !state.ready);
const bootDb = computed(() => state.status?.db_path ?? 'project-apply.sqlite3');

function dismissToast() {
  state.toast = null;
}

onMounted(() => {
  initWindowControls();
  void init();
});
onUnmounted(dispose);
</script>

<template>
  <div class="min-h-screen bg-ink text-paper">
    <div class="sticky top-0 z-50">
      <AppTitlebar />
      <AppTopbar />
    </div>

    <main class="mx-auto max-w-[1480px] px-7 py-8 max-[900px]:px-4 max-[900px]:py-5">
      <JobsView v-if="state.view === 'jobs'" />
      <ProfileView v-else-if="state.view === 'profile'" />
      <SettingsView v-else-if="state.view === 'settings'" />
      <LogsView v-else-if="state.view === 'logs'" />
    </main>

    <div v-if="booting" class="fixed inset-0 z-40 grid place-items-center bg-ink/90 backdrop-blur-[3px]">
      <div class="flex flex-col items-center gap-3 border border-white/8 bg-surface px-9 py-7 text-center" data-testid="boot-overlay">
        <div class="h-[22px] w-[22px] animate-spin rounded-full border-2 border-white/8 border-t-lime" aria-hidden="true"></div>
        <p class="m-0 font-mono text-[10.5px] uppercase tracking-[0.16em] text-muted">CONNECTING TO LOCAL DB…</p>
        <small class="max-w-[420px] truncate font-mono text-[10px] text-dim" :title="bootDb">{{ bootDb }}</small>
      </div>
    </div>

    <transition name="toast">
      <button
        v-if="state.toast"
        type="button"
        :class="[
          'fixed bottom-6 right-6 z-50 max-w-[440px] border bg-raised px-4 py-3 text-left font-mono text-[11px] tracking-[0.04em] shadow-[0_14px_40px_rgba(0,0,0,0.45)]',
          state.toast.kind === 'error'
            ? 'border-err/50 text-err'
            : state.toast.kind === 'success'
              ? 'border-lime/40 text-lime'
              : 'border-white/18 text-paper',
        ]"
        data-testid="toast"
        @click="dismissToast"
      >
        {{ state.toast.text }}
      </button>
    </transition>
  </div>
</template>
