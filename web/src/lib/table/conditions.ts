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

/** Не состояния SRD, но тоже отметки на токене, которые учитывает сервер. */
const MARKS: ConditionInfo[] = [
  { id: 'half-cover', name: 'Укрытие наполовину', path: 'M12 2l9 4v7l-9 9-9-9V6zM3 13h18', color: 0x8fb7ef },
  { id: 'three-quarters-cover', name: 'Укрытие на три четверти', path: 'M12 2l9 4v7l-9 9-9-9V6zM3 8h18M3 13h18', color: 0x8fb7ef },
  { id: 'dodging', name: 'Уклоняется', path: 'M4 12a8 8 0 0 1 14-5l2 2M20 4v5h-5M20 12a8 8 0 0 1-14 5l-2-2M4 20v-5h5', color: 0x6fbf5a },
  { id: 'burning', name: 'Горит', path: 'M12 2c1 4 6 6 6 12a6 6 0 0 1-12 0c0-3 2-4 3-7 1 1 2 2 2 4 1-2 1-5 1-9z', color: 0xf07a2a },
]

/** Всё, что мастер включает на токене. */
export const TOKEN_STATES: ConditionInfo[] = [...CONDITIONS, ...MARKS]

const spellEffects: ConditionInfo[] = [
  ['bless', 'Благословение', 'M12 2v20M2 12h20M5 5l14 14M5 19L19 5'],
  ['bane', 'Порча', 'M3 5l9 7 9-7M3 12l9 7 9-7'],
  ['shield-of-faith', 'Щит веры', 'M12 2l9 4v7l-9 9-9-9V6zM12 7v9M8 11h8'],
  ['rage', 'Ярость', 'M12 2c1 4 6 6 6 12a6 6 0 0 1-12 0c0-3 2-4 3-7 1 1 2 2 2 4 1-2 1-5 1-9z'],
  ['haste', 'Ускорение', 'M4 4l8 8-8 8M12 4l8 8-8 8'],
  ['haste-fatigue', 'Усталость после ускорения', 'M3 5l9 7 9-7M3 12l9 7 9-7'],
  ['slow', 'Замедление', 'M4 3h16M4 21h16M6 3v5l12 8v5M18 3v5L6 16v5'],
  ['longstrider', 'Скороход', 'M2 12h18M13 5l7 7-7 7'],
  ['mage-hand', 'Волшебная рука', 'M5 11V6a1 1 0 0 1 2 0v5M7 6V3a1 1 0 0 1 3 0v8M10 5a1 1 0 0 1 3 0v6M13 7a1 1 0 0 1 3 0v7l3-3 2 2-6 8H8L3 11z'],
  ['divine-favor', 'Божественное благоволение', 'M12 2l3 7 7 1-5 5 1 7-6-4-6 4 1-7-5-5 7-1z'],
  ['heroism', 'Героизм', 'M12 2l3 7 7 1-5 5 1 7-6-4-6 4 1-7-5-5 7-1z'],
  ['blur', 'Размытость', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['darkvision', 'Тёмное зрение', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['see-invisibility', 'Видение невидимого', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['mirror-image-3', 'Иллюзорные копии ×3', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['mirror-image-2', 'Иллюзорные копии ×2', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['mirror-image-1', 'Иллюзорная копия', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['stoneskin', 'Каменная кожа', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['hunters-mark', 'Метка охотника', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['hex', 'Сглаз', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['protection-from-poison', 'Защита от яда', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['barkskin', 'Дубовая кора', 'M12 22V4M3 12l9-9 9 9M3 19l9-9 9 9'],
  ['fly', 'Полёт', 'M12 20V5M6 11l6-6 6 6M5 21h14'],
  ['dragon-wings', 'Драконьи крылья', 'M12 20V9M12 9C9 4 5 4 2 6c1 5 4 7 10 7M12 9c3-5 7-5 10-3-1 5-4 7-10 7'],
  ['disengaged', 'Отход', 'M19 5l-9 9M10 8v6h6M5 20h14'],
  ['power-word-stop', 'Скорость 0', 'M4 4l16 16M20 4L4 20'],
  ['distracted', 'Отвлечён: следующая атака по нему — с преимуществом', 'M12 3a9 9 0 1 0 0.01 0zM12 8a4 4 0 1 0 0.01 0z'],
  ['reckless', 'Безрассудная атака', 'M5 19L19 5M14 5h5v5M5 5l5 5M14 14l5 5'],
  ['sacred-weapon', 'Священное оружие', 'M12 2v14M8 12h8M12 16v5M5 5l2 2M19 5l-2 2'],
  ['holy-nimbus', 'Святой нимб', 'M12 3a9 9 0 1 0 0.01 0zM12 8a4 4 0 1 0 0.01 0z'],
  ['superior-defense', 'Превосходная защита', 'M12 2l9 4v7l-9 9-9-9V6zM12 7v9M8 11h8'],
  ['innate-sorcery', 'Врождённое чародейство', 'M12 2l3 7 7 1-5 5 1 7-6-4-6 4 1-7-5-5 7-1z'],
  ['dazed', 'Дезориентирован', 'M12 3a9 9 0 1 0 0.01 0zM8 9h.01M16 9h.01M8 16l2-2 2 2 2-2 2 2'],
  ['hurled', 'Брошен в ад', 'M12 2c1 4 6 6 6 12a6 6 0 0 1-12 0c0-3 2-4 3-7 1 1 2 2 2 4 1-2 1-5 1-9z'],
  ['large-form', 'Большая форма', 'M4 10V4h6M20 14v6h-6M4 4l7 7M20 20l-7-7'],
  ['mastery-vex', 'Изматывание: следующая атака по нему — с преимуществом', 'M12 2l9 10-9 10L3 12zM8 12h8M12 8v8'],
  ['mastery-sap', 'Ослабление: помеха на следующую атаку', 'M3 5l9 7 9-7M3 12l9 7 9-7'],
  ['mastery-slow', 'Замедление оружием: скорость −10 фт', 'M4 3h16M4 21h16M6 3v5l12 8v5M18 3v5L6 16v5'],
].map(([id, name, path]) => ({ id, name, path, color: ['bane','power-word-stop','slow','haste-fatigue','mastery-sap','mastery-slow','dazed','hurled'].includes(id) ? 0xe78c98 : 0xf1c16e }))
export const conditionInfo = (id: string) => TOKEN_STATES.find((c) => c.id === id) ?? spellEffects.find((c) => c.id === id)

export const hex = (n: number) => `#${n.toString(16).padStart(6, '0')}`
