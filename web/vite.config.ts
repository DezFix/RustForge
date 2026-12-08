import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// В режиме разработки игроки открывают vite (5173), а WebSocket уходит на сервер мастера.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    // Контент правил (systems/dnd5e/content/srd) лежит рядом с web — его читают и сервер, и интерфейс.
    fs: { allow: ['..'] },
    proxy: {
      '/ws': { target: 'ws://127.0.0.1:7777', ws: true },
      // Отладка окна мастера в браузере (npm run gate, ?master=dev).
      '/dev': { target: 'http://127.0.0.1:7777', ws: true },
      '/media': 'http://127.0.0.1:7777',
      '/upload': 'http://127.0.0.1:7777',
      '/room': 'http://127.0.0.1:7777',
      '/plugins': 'http://127.0.0.1:7777',
    },
  },
})
