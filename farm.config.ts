import { defineConfig } from '@farmfe/core';
import vue from '@farmfe/js-plugin-vue';
import postcss from '@farmfe/js-plugin-postcss';

export default defineConfig({
  // Official Vue compiler (@vue/compiler-sfc). The Rust plugin
  // (@farmfe/plugin-vue / fervid) drops patchFlags on some nodes, which left
  // parts of the UI static until a reload.
  plugins: [vue(), postcss()],
  server: {
    port: 1420,
    strictPort: true,
  },
  compilation: {
    output: {
      path: 'dist',
    },
    define: {
      __VUE_OPTIONS_API__: 'true',
      __VUE_PROD_DEVTOOLS__: 'false',
      __VUE_PROD_HYDRATION_MISMATCH_DETAILS__: 'false',
    },
  },
});
