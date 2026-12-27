// Английский интерфейс: надписи переводятся по мере появления на странице,
// до того как их нарисует браузер. То, что написали люди (чат, заметки,
// свои статьи), лежит под `translate="no"` и не меняется.
import { lang } from './lang'
import { translator, type Translate } from './translate'
import { loadWiki } from './wiki'

const ATTRS = ['title', 'aria-label', 'placeholder', 'alt', 'data-tip']
const CYR = /[А-Яа-яЁё]/

let line: Translate = Object.assign((text: string) => text, { phrase: (text: string) => text, keep: () => {} })

/** Перевести надпись, которая рисуется не в разметке (карта, запросы браузера). */
export const tr = (text: string): string => line(text)

/** Написанное человеком: переводится только готовая фраза целиком («Прикройте меня!»). */
export const phrase = (text: string): string => line.phrase(text)

/** Имена людей и героев остаются такими, как их написали. */
export const keepNames = (names: string[]) => {
  people = new Set(names)
  line.keep(names)
}
let people = new Set<string>()
/** Имя героя или игрока за этим столом. */
export const named = (text: string): boolean => people.has(text)

/** Выбрано ли это название: на любом из двух языков. */
export const same = (name: string, typed: string): boolean => {
  const q = typed.trim().toLowerCase()
  return name.toLowerCase() === q || line(name).toLowerCase() === q
}

/** По чему искать: своё название и то, что видно на экране. */
export const both = (text: string): string => (lang === 'ru' ? text : `${text} ${line(text)}`)

/** Названия, которые дало само приложение, а не человек. */
const GIVEN = /^\s*(Новая сцена|Первая сцена|Новый мир|Первая кампания|Новое задание|Новая форма|Заметка|Сессия \d+)\s*$/

function skipped(el: Element | null): boolean {
  return !!el?.closest('[translate="no"], [contenteditable="true"], textarea, script, style')
}

function text(node: Text) {
  const now = node.nodeValue ?? ''
  if (!CYR.test(now) || (skipped(node.parentElement) && !GIVEN.test(now))) return
  const next = line(now)
  if (next !== now) node.nodeValue = next
}

function attr(el: Element, name: string) {
  const now = el.getAttribute(name)
  // Подсказка пустого поля — надпись, хотя сам текст в нём человека.
  if (!now || !CYR.test(now) || el.closest('[translate="no"]')) return
  const next = line(now)
  if (next !== now) el.setAttribute(name, next)
}

function tree(root: Node) {
  if (root instanceof Text) return text(root)
  if (!(root instanceof Element)) return
  for (const name of ATTRS) attr(root, name)
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT)
  while (walk.nextNode()) {
    const n = walk.currentNode
    if (n instanceof Text) text(n)
    else for (const name of ATTRS) attr(n as Element, name)
  }
}

/** Загрузить словарь и начать переводить. На русском ничего не делает. */
export async function startScreen() {
  document.documentElement.lang = lang
  if (lang === 'ru') return
  const [{ default: ui }, { default: system }, { default: titles }] = await Promise.all([
    import('./en.json'),
    import('../../../../systems/dnd5e/lang/en/words.json'),
    import('../../../../systems/dnd5e/lang/en/titles.json'),
    loadWiki(),
  ])
  const dict: Record<string, string | null> = { ...titles, ...system.words, ...ui }
  const missed = new Set<string>()
  if (import.meta.env.DEV) Object.assign(window, { i18nMissed: missed })
  line = translator(dict, import.meta.env.DEV ? (s) => missed.add(s) : undefined)
  tree(document.body)
  new MutationObserver((changes) => {
    for (const c of changes) {
      if (c.type === 'childList') c.addedNodes.forEach(tree)
      else if (c.type === 'attributes') attr(c.target as Element, c.attributeName!)
      else text(c.target as Text)
    }
  }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS })
}
