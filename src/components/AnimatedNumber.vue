<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';

const props = withDefaults(
  defineProps<{
    value: number;
    decimals?: number;
    duration?: number;
    animate?: boolean;
  }>(),
  { decimals: 0, duration: 400, animate: true }
);

const display = ref(Number.isFinite(props.value) ? props.value : 0);
let frame = 0;

const formatter = new Intl.NumberFormat('en-US', {
  minimumFractionDigits: props.decimals,
  maximumFractionDigits: props.decimals,
});

const reducedMotion =
  typeof window !== 'undefined' &&
  window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

function animate(to: number) {
  if (!Number.isFinite(to)) to = 0;
  if (reducedMotion || props.duration <= 0) {
    display.value = to;
    return;
  }
  cancelAnimationFrame(frame);
  const from = display.value;
  const start = performance.now();
  const step = (now: number) => {
    const t = Math.min(1, (now - start) / props.duration);
    const eased = 1 - Math.pow(1 - t, 3);
    display.value = from + (to - from) * eased;
    if (t < 1) frame = requestAnimationFrame(step);
    else display.value = to;
  };
  frame = requestAnimationFrame(step);
}

watch(
  () => props.value,
  (value) => {
    if (!props.animate) {
      cancelAnimationFrame(frame);
      display.value = Number.isFinite(value) ? value : 0;
      return;
    }
    animate(value);
  }
);

onBeforeUnmount(() => cancelAnimationFrame(frame));

const formatted = computed(() => formatter.format(display.value));
</script>

<template>
  <span :data-value="value">{{ formatted }}</span>
</template>
