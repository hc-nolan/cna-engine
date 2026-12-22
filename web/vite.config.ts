import { defineConfig, loadEnv } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig(({ command, mode }) => {
  // The repository's .env, which cna-server reads too.
  const addr = loadEnv(mode, '..', 'CNA_').CNA_ADDR;
  if (command === 'serve' && !addr) throw new Error('CNA_ADDR is not set; add it to .env (see .env.example)');
  return {
    plugins: [react()],
    server: {
      proxy: {
        '/api': `http://${addr}`,
        '/ws': { target: `ws://${addr}`, ws: true },
      },
    },
  };
});
