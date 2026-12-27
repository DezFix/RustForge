import { test } from 'node:test'
import assert from 'node:assert/strict'
import { find } from '../src/lib/i18n/search.ts'

const t = (title, subtitle, summary, body = summary) => ({ title, subtitle, summary, body, facts: [] })
const texts = {
  'spell/fireball': t('Fireball', 'Level 3 spell, evocation', 'A bright streak explodes.', 'Each creature makes a Dexterity saving throw. **Classes:** Sorcerer, Wizard.'),
  'spell/light': t('Light', 'Cantrip, evocation', 'An object glows.', 'It sheds Bright Light. **Classes:** Bard, Cleric.'),
  'monster/goblin-warrior': t('Goblin Warrior', 'Bestiary · Fey · CR 1/4', 'Small and cunning.'),
  'monster/ogre': t('Ogre', 'Bestiary · Giant · CR 2', 'It throws goblins.'),
  'rule/saves': t('Saving Throws', 'Rules', 'Avoid danger.'),
}
const metas = [
  { id: 'spell/light', section: 'spells', pack: 'system-spells' },
  { id: 'spell/fireball', section: 'spells', pack: 'system-spells' },
  { id: 'monster/ogre', section: 'monsters', pack: 'system-monsters' },
  { id: 'monster/goblin-warrior', section: 'monsters', pack: 'system-monsters' },
  { id: 'rule/saves', section: 'rules' },
]
const none = { section: null, level: null, school: null, class: null, cr: null }
const ids = (q, f = {}) => find(texts, metas, q, { ...none, ...f }).map((x) => x.id)

test('название важнее текста, формы слов находятся', () => {
  assert.deepEqual(ids('goblins'), ['monster/goblin-warrior', 'monster/ogre'])
  assert.deepEqual(ids('fireballs'), ['spell/fireball'])
  assert.deepEqual(ids('saving throw'), ['rule/saves', 'spell/fireball'])
})
test('начало слова уже находит', () => assert.deepEqual(ids('gob'), ['monster/goblin-warrior', 'monster/ogre']))
test('без запроса — раздел целиком по алфавиту', () => {
  assert.deepEqual(ids('', { section: 'spells' }), ['spell/fireball', 'spell/light'])
  assert.deepEqual(ids(''), [])
})
test('фильтры: круг, школа, класс, опасность, пакет', () => {
  assert.deepEqual(ids('', { section: 'spells', level: 0 }), ['spell/light'])
  assert.deepEqual(ids('', { section: 'spells', level: 3 }), ['spell/fireball'])
  assert.deepEqual(ids('', { section: 'spells', school: 'evocation', class: 'bard' }), ['spell/light'])
  assert.deepEqual(ids('', { section: 'monsters', cr: '2' }), ['monster/ogre'])
  assert.deepEqual(ids('goblin', { pack: 'system-spells' }), [])
})
test('скрытое из оглавления не находится', () => assert.deepEqual(find(texts, [], 'goblin', none), []))
test('совпадения подсвечены', () => {
  const [hit] = find(texts, metas, 'fire', none)
  assert.deepEqual(hit.title, [{ text: 'Fire', hit: true }, { text: 'ball', hit: false }])
  const [, saves] = find(texts, metas, 'saving', none)
  assert.ok(saves.snippet.some((p) => p.hit && p.text === 'saving'))
  assert.ok(!saves.snippet.some((p) => p.text.includes('**')))
})
