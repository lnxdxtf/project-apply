<script setup lang="ts">
import { computed } from 'vue';

const props = withDefaults(
  defineProps<{ seed: string; tone?: string; testid?: string }>(),
  { testid: 'barcode' }
);

/** Deterministic bar widths from the seed — every placement gets its own code. */
const bars = computed(() => {
  let hash = 2166136261;
  for (let index = 0; index < props.seed.length; index++) {
    hash ^= props.seed.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  const widths: number[] = [];
  for (let index = 0; index < 18; index++) {
    hash = Math.imul(hash ^ (hash >>> 13), 1274126177);
    widths.push(1 + ((hash >>> (index % 16)) & 1) + ((hash >>> 5) & 1));
  }
  return widths;
});
</script>

<template>
  <span
    :class="['flex h-[10px] items-stretch gap-[1px]', tone ?? 'text-white/25']"
    aria-hidden="true"
    :data-testid="testid"
    :data-seed="seed"
  >
    <i
      v-for="(width, index) in bars"
      :key="index"
      class="block bg-current"
      :style="{ width: `${width}px` }"
    ></i>
  </span>
</template>
