/** Отладка окна мастера в обычном браузере: только `npm run dev` и адрес с `?master=dev`. */
export const isDevMaster =
  import.meta.env.DEV && typeof location !== 'undefined' && new URLSearchParams(location.search).get('master') === 'dev'

/** Запущены внутри приложения мастера (Tauri), а не в браузере игрока. */
export const isMasterApp =
  isDevMaster || (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window)
