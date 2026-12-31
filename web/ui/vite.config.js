// 配置控制台构建、静态帮助生成和开发代理。
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import helpPlugin from './help/plugin.js';

export default defineConfig({
  plugins: [react(), helpPlugin()],
  build: { outDir: '../dist', emptyOutDir: true },
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:28652',
    },
  },
});
