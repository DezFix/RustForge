// Переводчик надписей: node --test scripts/i18n.test.mjs
import { readFileSync } from 'node:fs'
import { extract } from './i18n-extract.mjs'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { translator } from '../src/lib/i18n/translate.ts'

const tr = translator({
  'Бросок': 'Roll',
  'Восприятие': 'Perception',
  'Гоблин': 'Goblin',
  'провал': 'failure',
  'урон': 'damage',
  '{} бросает {}': '{0} rolls {1}',
  '{} фт': '{0} ft',
  '{} фт до цели': '{0} ft to the target',
  '{} раунд': '{0|round|rounds}',
  '{} раунда': '{0|round|rounds}',
  '{} раундов': '{0|round|rounds}',
  'Раунд {}': 'Round {0}',
  'от {}': 'from {0}',
  'Урон {}: {}': '{1} damage to {0}',
  'Удалить «{}»?': 'Delete “{0}”?',
})

test('точная надпись, пробелы по краям сохраняются', () => {
  assert.equal(tr('Бросок'), 'Roll')
  assert.equal(tr('  Бросок\n'), '  Roll\n')
  assert.equal(tr('Бросок:'), 'Roll:')
})
test('вставки переводятся сами и могут поменяться местами', () => {
  assert.equal(tr('Гоблин бросает Восприятие'), 'Goblin rolls Perception')
  assert.equal(tr('Урон Гоблин: 5'), '5 damage to Goblin')
})
test('число и слово согласованы', () => {
  assert.equal(tr('1 раунд'), '1 round')
  assert.equal(tr('3 раунда'), '3 rounds')
  assert.equal(tr('21 раунд'), '21 rounds')
})
test('подходит самый точный шаблон', () => assert.equal(tr('30 фт до цели'), '30 ft to the target'))
test('составная строка переводится по частям', () => {
  assert.equal(tr('Бросок · 30 фт · провал'), 'Roll · 30 ft · failure')
  assert.equal(tr('Гоблин (Восприятие, провал)'), 'Goblin (Perception, failure)')
})
test('имя, написанное людьми, остаётся как есть', () => {
  assert.equal(tr('Грумм бросает Восприятие'), 'Грумм rolls Perception')
  assert.equal(tr('Удалить «Склеп»?'), 'Delete “Склеп”?')
})
test('английский текст и пустое не трогаются', () => {
  assert.equal(tr('Fire'), 'Fire')
  assert.equal(tr(''), '')
})
test('первая буква: словарь знает строчную, на экране заглавная', () => assert.equal(tr('Провал'), 'Failure'))
test('непереведённое сообщается', () => {
  const missed = []
  const t = translator({ 'Бросок': 'Roll' }, (s) => missed.push(s))
  assert.equal(t('Бросок · Неведомое'), 'Roll · Неведомое')
  assert.deepEqual(missed, ['Неведомое'])
})

test('служебная строка без перевода остаётся как есть', () => {
  const t = translator({ 'н': null, 'Бой': 'Combat' })
  assert.equal(t('н'), 'н')
  assert.equal(t('Бой'), 'Combat')
})

test('имена людей и героев не переводятся', () => {
  const t = translator({ 'Лира': 'Lyre', '{} атакует: {}': '{0} attacks: {1}', 'Щит': 'Shield' })
  t.keep(['Лира'])
  assert.equal(t('Лира'), 'Лира')
  assert.equal(t('Лира атакует: Щит'), 'Лира attacks: Shield')
  t.keep([])
  assert.equal(t('Лира'), 'Lyre')
})

test('номер в конце имени существа сохраняется', () => {
  const t = translator({ 'Гоблин-воин': 'Goblin Warrior' })
  assert.equal(t('Гоблин-воин 2'), 'Goblin Warrior 2')
})

test('написанное человеком переводится только готовой фразой целиком', () => {
  const t = translator({ 'Атака!': 'Attack!', 'Атака': 'Attack' })
  assert.equal(t.phrase('Атака!'), 'Attack!')
  assert.equal(t.phrase('Мы идём. Атака!'), 'Мы идём. Атака!')
})

test('единица измерения относится к своему числу, а не ко всему перечню', () => {
  const t = translator({ '{} футов': '{0} ft', 'лазание {} футов': 'Climb {0} ft', '{} часов': '{0|hour|hours}' })
  assert.equal(t('40 футов, лазание 30 футов'), '40 ft, Climb 30 ft')
  assert.equal(t('8 часов'), '8 hours')
})

// Новая надпись без перевода — ошибка сборки, а не русское слово у англичанина.
test('у каждой надписи из исходников есть перевод', () => {
  const dict = JSON.parse(readFileSync(new URL('../src/lib/i18n/en.json', import.meta.url), 'utf8'))
  const left = [...extract()].filter(([k]) => !Object.hasOwn(dict, k)).map(([k, where]) => `${[...where][0]}: ${k}`)
  assert.deepEqual(left, [], 'переведите: node scripts/i18n-todo.mjs --dump <папка>')
})

test('счётное место — только число, остальное переводится по частям', () => {
  const t = translator({ '{} дн. работы': '{0|day|days} of work', 'Инструменты кузнеца': 'Smith’s Tools' })
  assert.equal(t('Инструменты кузнеца · 1 дн. работы'), 'Smith’s Tools · 1 day of work')
})

test('число перед словом и количество после', () => {
  const t = translator({ 'кампания': 'campaign', 'сцены': 'scenes', 'Копьё': 'Spear' })
  assert.equal(t('1 кампания · 2 сцены'), '1 campaign · 2 scenes')
  assert.equal(t('Копьё ×3'), 'Spear ×3')
})

test('кто и что делает: имя отдельно, действие отдельно', () => {
  const t = translator({ 'вскрывает замок · {}': 'picks the lock · {0}', 'Гоблин': 'Goblin', 'сундук': 'chest' })
  t.keep(['Лира', 'Старый Том'])
  assert.equal(t('Лира вскрывает замок · сундук'), 'Лира picks the lock · chest')
  assert.equal(t('Старый Том вскрывает замок · сундук'), 'Старый Том picks the lock · chest')
  assert.equal(t('Гоблин 2 вскрывает замок · сундук'), 'Goblin 2 picks the lock · chest')
})

test('знак деления может быть внутри готовой надписи', () => {
  const t = translator({ 'Тайлы': 'Tiles', 'Калибровка сетки: рамка': 'Grid calibration: a frame', 'Стены': 'Walls' })
  assert.equal(t('Тайлы: Калибровка сетки: рамка · Стены'), 'Tiles: Grid calibration: a frame · Walls')
  assert.equal(t('Стены: Калибровка сетки: рамка: Тайлы'), 'Walls: Grid calibration: a frame: Tiles')
})

test('надпись в квадратных скобках', () => assert.equal(translator({ 'не в сети': 'offline' })('[не в сети]'), '[offline]'))

test('ссылка вики в двойных скобках не режется', () => {
  const t = translator({ 'Круг': 'Level', 'Магический круг': 'Magic Circle' })
  assert.equal(t('[[Магический круг|Магический круг]]'), '[[Магический круг|Магический круг]]')
})

test('слагаемые в «Откуда цифры»', () => {
  const t = translator({ 'Хиты': 'Hit Points', 'к{}': 'd{0}', 'Тел': 'Con', 'Тел×{}': 'Con×{0}', 'за уровни {}': 'for levels {0}', 'Кожаный доспех': 'Leather Armor', 'Лвк': 'Dex' })
  assert.equal(t('Хиты 200 = 8 (к8) +2 Тел + 152 за уровни 2–20 +2 Тел×19'), 'Hit Points 200 = 8 (d8) +2 Con + 152 for levels 2–20 +2 Con×19')
  assert.equal(t('11 кожаный доспех +4 Лвк'), '11 Leather Armor +4 Dex')
})

test('кусок строки со знаком впереди', () => {
  const t = translator({ 'Сл заклинаний {}': 'Spell save DC {0}', 'Сл {}': 'DC {0}', 'Раздайте (+2 и +1).': 'Assign (+2 and +1).' })
  assert.equal(t('· Сл заклинаний 10'), '· Spell save DC 10')
  assert.equal(t('— Раздайте (+2 и +1).'), '— Assign (+2 and +1).')
})
