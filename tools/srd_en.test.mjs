import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { readSrd, slug } from './srd_en.mjs'

const dir = mkdtempSync(join(tmpdir(), 'srd-'))
writeFileSync(join(dir, '07_Spells.md'), `## Level 1 Spells

### Frost Nip

*Level 1 Evocation (Wizard)*

**Casting Time:** Action

**Range:** 60 feet

**Component:** V, S, M (a snowflake)

**Duration:** Instantaneous

Cold bites one creature. It takes 2d6 Cold damage.

**_Using a Higher-Level Spell Slot._** The damage increases by 1d6.

## Level 2 Spells
`)
writeFileSync(join(dir, '10_MagicItems.md'), `## Magic Items A–Z

#### Hero's Mug

*Wondrous Item, Rare (Requires Attunement)*

You can cast *Frost Nip* from this mug. It has 3 charges.

Table: Mug Drinks

| 1d4 | Drink |
|---|---|
| 1 | Ale |

---

#### Ring of Tugging

*Ring, Rare (Requires Attunement)* While wearing it, you tug.

#### Scale Coat

*Scale Coat* is made of scales, and it's warm.
`)
writeFileSync(join(dir, '12_MonstersA-Z.md'), `## Monsters: A

### Ash Imp

*Small Fiend, Lawful Evil*

- **Armor Class:** 13

#### Traits

**_Smoky._** The imp is hard|XPHB| to see. It coughs.

#### Actions

**_Claw._** *Melee Attack Roll:* +4, reach 5 ft. *Hit:* 5 (1d6 + 2) Slashing damage.

**_Spellcasting._** The imp casts one of these spells:

- **1e/Day Each:** *Frost Nip*
`)
writeFileSync(join(dir, '13_Animals.md'), `## Animals\n\n### Cat\n\n*Tiny Beast, Unaligned*\n\n#### Actions\n\n**_Scratch._** *Melee Attack Roll:* +4. *Hit:* 1 Slashing damage.\n\n### Moss\n\n*Tiny Plant, Unaligned*\n\n- **Speed:** 0 ft.\n`)
const srd = readSrd(dir)

test('идентификатор — из английского названия', () => {
  assert.equal(slug("Hero's Mug"), 'heros-mug')
  assert.equal(slug('Weapon, +1, +2, or +3'), 'weapon-1-2-or-3')
  assert.deepEqual(Object.keys(srd), ['spell/frost-nip', 'magic/heros-mug', 'magic/ring-of-tugging', 'magic/scale-coat', 'monster/ash-imp', 'monster/cat', 'monster/moss'])
})
test('заклинание: сведения отдельно, текст отдельно', () => {
  const s = srd['spell/frost-nip']
  assert.deepEqual(s.facts, { Время: 'Action', Дистанция: '60 feet', Компоненты: 'V, S, M (a snowflake)', Длительность: 'Instantaneous' })
  assert.equal(s.summary, 'Cold bites one creature.')
  assert.equal(s.body, 'Cold bites one creature. It takes 2d6 Cold damage.\n\n**_Using a Higher-Level Spell Slot._** The damage increases by 1d6.')
})
test('предмет: таблица подписана, заклинание — ссылка', () => {
  assert.equal(srd['magic/heros-mug'].body, 'You can cast *[[Frost Nip]]* from this mug. It has 3 charges.\n\n**Mug Drinks**\n\n| 1d4 | Drink |\n|---|---|\n| 1 | Ale |')
})
test('существо: разделы списком, без следов инструментов', () => {
  assert.equal(srd['monster/ash-imp'].summary, 'The imp is hard to see.')
  assert.equal(srd['monster/ash-imp'].body, `### Traits
- **Smoky.** The imp is hard to see. It coughs.

### Actions
- **Claw.** *Melee Attack Roll:* +4, reach 5 ft. *Hit:* 5 (1d6 + 2) Slashing damage.
- **Spellcasting.** The imp casts one of these spells:
- **1/Day Each:** *[[Frost Nip]]*`)
})
test('вид предмета убран и тогда, когда текст идёт той же строкой', () => {
  assert.equal(srd['magic/ring-of-tugging'].body, 'While wearing it, you tug.')
  assert.match(srd['magic/scale-coat'].body, /^\*Scale Coat\* is made/)
})
test('суть существа — первая особенность, иначе список действий, иначе вид', () => {
  assert.equal(srd['monster/ash-imp'].summary, 'The imp is hard to see.')
  assert.equal(srd['monster/cat'].summary, 'Actions: Scratch.')
  assert.equal(srd['monster/moss'].summary, 'Tiny Plant, Unaligned.')
})
test('апостроф — типографский, как в названиях статей', () => {
  assert.equal(srd['magic/heros-mug'].title, 'Hero’s Mug')
  assert.match(srd['magic/scale-coat'].body, /it’s warm/)
})
