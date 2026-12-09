// Встроенный эмбиент: зацикленные фоновые дорожки из `web/public/ambient/<id>.ogg`.
// В сцене они хранятся как `ambient:<id>` и у игроков грузятся с сервера стола.

export const AMBIENT_PREFIX = 'ambient:'

export const ambientTracks = [
  { id: 'tavern', name: 'Таверна' },
  { id: 'town', name: 'Город и рынок' },
  { id: 'travel', name: 'Дорога и путешествие' },
  { id: 'forest', name: 'Лес днём' },
  { id: 'night-camp', name: 'Ночной привал' },
  { id: 'dungeon', name: 'Подземелье' },
  { id: 'mystery', name: 'Тайна и напряжение' },
  { id: 'storm', name: 'Дождь и гроза' },
  { id: 'battle', name: 'Бой' },
  { id: 'boss', name: 'Бой с главарём' },
] as const

export const isAmbient = (asset: string) => asset.startsWith(AMBIENT_PREFIX)

/** Адрес файла встроенной дорожки относительно страницы. */
export const ambientUrl = (asset: string) => `${import.meta.env.BASE_URL}ambient/${asset.slice(AMBIENT_PREFIX.length)}.ogg`
