<script setup lang="ts">
import BarcodeMark from './BarcodeMark.vue';

defineProps<{
  index: string;
  title: string;
  accent: string;
  testid: string;
}>();
</script>

<template>
  <section class="dk-section" :style="{ '--accent': accent }" :data-testid="testid">
    <header class="dk-section-head">
      <b class="dk-section-index">{{ index }}</b>
      <h2 class="m-0 text-[16px] font-semibold uppercase tracking-[0.04em]">{{ title }}</h2>
      <BarcodeMark :seed="`section:${testid}`" testid="barcode" tone="text-white/15" class="ml-1 hidden min-[900px]:flex" />
      <slot name="note" />
    </header>
    <slot />
  </section>
</template>
