<script setup lang="ts">
import { closeWindow, minimizeWindow, toggleMaximizeWindow, windowState } from '../lib/window';

const btnClass =
  'grid w-[46px] place-items-center text-muted transition-colors duration-100 hover:bg-white/[0.05] hover:text-paper focus-visible:outline focus-visible:outline-1 focus-visible:-outline-offset-3 focus-visible:outline-blue';
</script>

<template>
  <div
    v-if="windowState.available"
    class="flex shrink-0 items-stretch border-l border-white/8"
    data-testid="window-controls"
    @dblclick.stop
  >
    <button
      type="button"
      :class="btnClass"
      aria-label="Minimize window"
      title="Minimize"
      data-testid="window-minimize"
      @click="minimizeWindow"
    >
      <svg width="11" height="11" viewBox="0 0 11 11" aria-hidden="true">
        <path d="M1.5 6.5h8" stroke="currentColor" stroke-width="1.1" fill="none" />
      </svg>
    </button>

    <button
      type="button"
      :class="btnClass"
      :aria-label="windowState.maximized ? 'Restore window' : 'Maximize window'"
      :title="windowState.maximized ? 'Restore' : 'Maximize'"
      data-testid="window-maximize"
      @click="toggleMaximizeWindow"
    >
      <svg
        v-if="windowState.maximized"
        width="11"
        height="11"
        viewBox="0 0 11 11"
        aria-hidden="true"
      >
        <rect x="1.5" y="3.5" width="6" height="6" stroke="currentColor" stroke-width="1.1" fill="none" />
        <path d="M3.5 3.5V1.5h6v6h-2" stroke="currentColor" stroke-width="1.1" fill="none" />
      </svg>
      <svg v-else width="11" height="11" viewBox="0 0 11 11" aria-hidden="true">
        <rect x="1.5" y="1.5" width="8" height="8" stroke="currentColor" stroke-width="1.1" fill="none" />
      </svg>
    </button>

    <button
      type="button"
      :class="[btnClass, 'hover:text-err']"
      aria-label="Close window"
      title="Close"
      data-testid="window-close"
      @click="closeWindow"
    >
      <svg width="11" height="11" viewBox="0 0 11 11" aria-hidden="true">
        <path d="M2 2l7 7M9 2l-7 7" stroke="currentColor" stroke-width="1.1" fill="none" />
      </svg>
    </button>
  </div>
</template>
