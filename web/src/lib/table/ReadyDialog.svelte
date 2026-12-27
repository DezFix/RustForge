<!-- «Подготовка»: что сделать реакцией и чего ждать. Повод замечает сервер;
     «другое» участник объявляет сам кнопкой «Сработало». -->
<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { AttackChoice } from '../protocol/dnd5e/AttackChoice'
  import type { ReadyWhat } from '../protocol/dnd5e/ReadyWhat'
  import type { ReadyWhen } from '../protocol/dnd5e/ReadyWhen'
  import type { Token } from '../protocol/Token'
  import type { SheetAct } from '../sheet/layout'
  import { WHEN } from './combat'
  import type { TableLink, TableState } from './state.svelte'

  let { token, table, link, acts, onClose }: { token: Token; table: TableState; link: TableLink; acts: SheetAct[]; onClose: () => void } = $props()

  /** Чем можно ударить: оружие героя или атаки существа. */
  const attacks = $derived.by((): { name: string; attack: AttackChoice }[] => {
    if (token.character) {
      return acts.filter((a) => a.id.startsWith('weapon:')).map((a) => ({ name: a.name, attack: { kind: 'weapon', id: Number(a.id.slice(7)) } }))
    }
    const npc = (table.templates.find((x) => x.id === token.template)?.npc?.data as { attacks?: { name: string }[] } | undefined)?.attacks ?? []
    const own = token.stat ? table.wikiCache[`monster/${token.stat}`]?.use.token?.attacks ?? [] : []
    return [...new Set([...npc.map((a) => a.name), ...own.filter((a) => a.bonus !== null && a.damage).map((a) => a.name)])]
      .map((name) => ({ name, attack: { kind: 'monster', id: name } }))
  })
  const spells = $derived(acts.filter((a) => a.group === 'spell' && a.cost === 'action' && a.aim !== 'cell'
    && a.id !== 'spell:polymorph' && !a.variants?.length && !a.unavailable))

  let what = $state('0')
  let spellId = $state('')
  let circle = $state('')
  let when = $state<ReadyWhen['kind']>('reach')
  let text = $state('')
  const spell = $derived(spells.find((a) => a.id === spellId) ?? spells[0])
  const slot = $derived(spell?.choices.find((c) => c.id === circle)?.id ?? spell?.choices[0]?.id)
  /** Заклинание для союзника: врага оно не ждёт, условие своё. */
  const own = $derived(what === 'spell' && !!spell?.helpful)
  const cause = $derived(own ? 'other' : when)

  const chosen = $derived.by((): ReadyWhat | null => {
    if (what === 'move') return { kind: 'move' }
    if (what === 'spell') return spell ? { kind: 'spell', spell: spell.id.slice(6), circle: Number(slot) || undefined } : null
    const a = attacks[Number(what)]
    return a ? { kind: 'attack', attack: a.attack } : null
  })
  $effect(() => {
    if (!attacks.length && what === '0') what = 'move'
  })
  function prepare() {
    if (!chosen) return
    link.send({ type: 'battle', action: { kind: 'ready', token: token.id, what: chosen, when: cause === 'other' ? { kind: 'other', text: text.trim() } : { kind: cause } } })
    onClose()
  }
</script>

<Modal title="Подготовка: {token.name}" width={520} {onClose}>
  <div class="row"><span class="k">Сделаю</span>
    <div class="opts">
    {#each attacks as a, i (a.name + i)}<button class="b sm" class:on={what === String(i)} onclick={() => (what = String(i))}>{a.name}</button>{/each}
    {#if spells.length}<button class="b sm" class:on={what === 'spell'} onclick={() => (what = 'spell')}>Заклинание…</button>{/if}
    <button class="b sm" class:on={what === 'move'} onclick={() => (what = 'move')}>Движение</button>
    </div>
  </div>
  {#if what === 'spell' && spell}
    <div class="row"><span class="k"></span>
    <div class="opts">
      <select class="f" aria-label="Заклинание" value={spell.id} onchange={(e) => (spellId = e.currentTarget.value)}>
        {#each spells as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
      </select>
      {#if spell.choices.length}
        <select class="f" aria-label="Ячейка" value={slot} onchange={(e) => (circle = e.currentTarget.value)}>
          {#each spell.choices as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
        </select>
      {/if}
    </div>
    </div>
    <p class="note">Ячейка тратится сразу, а заклинание держится концентрацией{token.concentration ? ` — «${token.concentration.spell}» прервётся` : ''}.</p>
  {/if}
  <div class="row"><span class="k">Когда враг</span>
    <div class="opts">
    {#each Object.entries(WHEN) as [id, name] (id)}
      <button class="b sm" class:on={cause === id} disabled={own && id !== 'other'} title={own && id !== 'other' ? 'Заклинание для союзника готовят по своему условию' : undefined}
        onclick={() => (when = id as ReadyWhen['kind'])}>{name}</button>
    {/each}
    </div>
  </div>
  {#if cause === 'other'}
    <input class="f" maxlength="120" bind:value={text} placeholder="Чего ждёте: «когда откроется дверь»" aria-label="Чего ждёте" />
    <p class="note">Когда это случится, нажмите «Сработало» — до начала своего следующего хода.</p>
  {/if}
  {#snippet foot()}
    <button class="b ghost" onclick={onClose}>Отмена</button>
    <button class="b primary" disabled={!chosen || (cause === 'other' && !text.trim())} onclick={prepare}>Подготовить</button>
  {/snippet}
</Modal>

<style>
  .row { display: flex; gap: 4px; }
  .k { flex: none; width: 76px; line-height: 24px; color: var(--muted); font-size: 13px; }
  .opts { flex: 1; min-width: 0; display: flex; flex-wrap: wrap; gap: 4px; }
  select { width: auto; max-width: 60%; }
</style>
