// Состояния SRD для токенов: название и линейная иконка 24×24 (тот же стиль, что Icon.svelte).

export interface ConditionInfo {
  id: string
  name: string
  /** Путь SVG (stroke, без заливки). */
  path: string
  color: number
}

export const CONDITIONS: ConditionInfo[] = [
  { id: 'blinded', name: 'Ослеплён', path: 'M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12zM4 20L20 4', color: 0xb0a090 },
  { id: 'charmed', name: 'Очарован', path: 'M12 20s-7.5-4.6-7.5-10A4.3 4.3 0 0 1 12 7.4 4.3 4.3 0 0 1 19.5 10c0 5.4-7.5 10-7.5 10z', color: 0xe07ab0 },
  { id: 'deafened', name: 'Оглох', path: 'M7 9h3l5-4v14l-5-4H7zM4 4l16 16', color: 0xb0a090 },
  { id: 'exhaustion', name: 'Истощение', path: 'M6 3h12M6 21h12M7 3c0 5 10 5 10 9s-10 4-10 9M17 3c0 5-10 5-10 9s10 4 10 9', color: 0xc9a23a },
  { id: 'frightened', name: 'Испуган', path: 'M12 3a9 9 0 1 0 0.01 0zM12 7v6M12 16.5v.5', color: 0xd2a03a },
  { id: 'grappled', name: 'Схвачен', path: 'M8 13V5.5a1.5 1.5 0 0 1 3 0V11M11 10V4a1.5 1.5 0 0 1 3 0v7M14 10.5V6a1.5 1.5 0 0 1 3 0v7c0 4.5-2.5 8-6.5 8-2.5 0-4-1.2-5.5-3.5L3.5 14a1.6 1.6 0 0 1 2.5-2l2 2', color: 0xc97a3a },
  { id: 'incapacitated', name: 'Недееспособен', path: 'M12 3a9 9 0 1 0 0.01 0zM8 8l8 8M16 8l-8 8', color: 0xd24a3a },
  { id: 'invisible', name: 'Невидим', path: 'M12 3a9 9 0 1 0 0.01 0z', color: 0x9b7fe0 },
  { id: 'paralyzed', name: 'Парализован', path: 'M13 2L5 13h6l-1 9 8-11h-6z', color: 0xf0d388 },
  { id: 'petrified', name: 'Окаменел', path: 'M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9', color: 0x9a9a9a },
  { id: 'poisoned', name: 'Отравлен', path: 'M12 3c3.5 4.5 6 8 6 11a6 6 0 0 1-12 0c0-3 2.5-6.5 6-11z', color: 0x6fbf5a },
  { id: 'prone', name: 'Сбит с ног', path: 'M12 4v15M6 13l6 6 6-6', color: 0xd24a3a },
  { id: 'restrained', name: 'Опутан', path: 'M5 11h14v10H5zM8 11V8a4 4 0 0 1 8 0v3', color: 0xc97a3a },
  { id: 'stunned', name: 'Ошеломлён', path: 'M12 3l2.6 6 6.4.6-4.8 4.3 1.4 6.3L12 17l-5.6 3.2 1.4-6.3L3 9.6l6.4-.6z', color: 0xf0d388 },
  { id: 'unconscious', name: 'Без сознания', path: 'M6 6h6l-6 6h6M13 13h5l-5 5h5', color: 0x8aa0c9 },
]

export const conditionInfo = (id: string) => CONDITIONS.find((c) => c.id === id)

export const hex = (n: number) => `#${n.toString(16).padStart(6, '0')}`
