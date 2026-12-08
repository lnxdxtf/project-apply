<script setup lang="ts">
import WindowControls from './WindowControls.vue';
</script>

<template>
  <!--
    "deep" faz o Tauri arrastar a janela por qualquer ponto da subárvore que não seja
    um elemento clicável (buttons, links, inputs...). O duplo-clique para maximizar já
    é tratado pelo próprio Tauri (drag.js), então não adicionamos handler aqui.
  -->
  <header
    data-tauri-drag-region="deep"
    data-testid="app-titlebar"
    class="flex h-[30px] select-none items-stretch border-b border-white/8 bg-ink max-[900px]:h-[28px]"
  >
    <div
      class="flex flex-1 items-center gap-2 px-4 font-mono text-[8.5px] uppercase tracking-[0.22em] text-dim"
    >
      <span class="block h-[5px] w-[5px] bg-lime" aria-hidden="true"></span>
      <span>Project Apply</span>
      <span class="text-white/18" aria-hidden="true">/</span>
      <span>Desktop</span>
    </div>

    <WindowControls />
  </header>
</template>
