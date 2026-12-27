// Язык интерфейса — у каждого свой, запоминается в этом браузере или в окне
// мастера. Меняется с перезагрузкой страницы: надписи берутся при загрузке.
export type Lang = 'ru' | 'en'

const KEY = 'rustforge.lang'

function read(): Lang {
  try {
    return localStorage.getItem(KEY) === 'en' ? 'en' : 'ru'
  } catch {
    return 'ru'
  }
}

export const lang: Lang = read()

/** Даты и числа — на языке интерфейса; часы у обоих 24-часовые, как в календаре кампании. */
export const locale = lang === 'ru' ? 'ru' : 'en-GB'

/** Выбрать язык и показать его. */
export function setLang(next: Lang) {
  if (next === lang) return
  localStorage.setItem(KEY, next)
  location.reload()
}
