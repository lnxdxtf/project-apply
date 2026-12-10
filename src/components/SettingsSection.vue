<script setup lang="ts">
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
      <slot name="note" />
    </header>
    <slot />
  </section>
</template>
