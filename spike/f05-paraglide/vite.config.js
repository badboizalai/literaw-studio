import { svelte } from '@sveltejs/vite-plugin-svelte';
export default {
  plugins: [svelte()],
  resolve: { conditions: ['browser'] }, // client build of svelte so $effect runs
  test: { environment: 'jsdom', include: ['src/**/*.test.js'] },
};
