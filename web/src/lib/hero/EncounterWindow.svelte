<!-- Конструктор встречи: мастер набирает существ из бестиария SRD и видит сложность
     по бюджету опыта SRD 5.2 для партии; «На карту» ставит группу скрытой от игроков. -->
<script lang="ts">
  import { locale } from '../i18n/lang'
  import { both } from '../i18n/screen'
  import type { MonsterToken } from '../protocol/MonsterToken'
  import { untrack } from 'svelte'
  import type { Encounter } from '../protocol/Encounter'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import { gathered } from '../campaign/group'
  import { DIFFICULTIES, crOf, crValue, crXp, difficulty, partyBudget } from './encounter'

  let { table, link, onPlace, edit, onSaved }: {
    table: TableState; link: TableLink; onPlace: (group: MonsterToken[]) => void
    /** Сохранённая встреча, состав которой правят. */
    edit?: Encounter
    onSaved: () => void
  } = $props()

  interface Pick { id: string; name: string; cr: string; count: number }

  const heroes = $derived(table.characters.filter((c) => !c.draft && c.derived))
  // Кто в партии: по умолчанию герои игроков.
  let left = $state<Record<string, boolean>>({})
  const inParty = (id: string, owner: string | null) => left[id] ?? Boolean(owner)
  const levels = $derived(heroes.filter((h) => inParty(h.id, h.owner)).map((h) => h.sheet.level))
  const budget = $derived(partyBudget(levels))

  const bestiary = $derived(
    (table.wikiCatalog ?? [])
      .filter((a) => a.id.startsWith('monster/'))
      .map((a) => ({ id: a.id.slice('monster/'.length), name: a.title, cr: crOf(a.subtitle) ?? '0' })),
  )
  let query = $state('')
  const found = $derived.by(() => {
    const q = query.trim().toLowerCase()
    const list = q ? bestiary.filter((m) => both(m.name).toLowerCase().includes(q) || m.cr === q) : bestiary
    return list.slice(0, 40)
  })

  let group = $state<Pick[]>([])
  const total = $derived(group.reduce((s, p) => s + crXp(p.cr) * p.count, 0))
  const count = $derived(group.reduce((s, p) => s + p.count, 0))
  const level = $derived(levels.length ? Math.max(...levels) : 0)
  const grade = $derived(difficulty(total, budget))

  function add(m: { id: string; name: string; cr: string }) {
    const p = group.find((x) => x.id === m.id)
    if (p) p.count++
    else group.push({ ...m, count: 1 })
    // Статблок нужен, чтобы поставить токен.
    if (!table.wikiCache[`monster/${m.id}`]) link.send({ type: 'wikiOpen', id: `monster/${m.id}` })
  }
  function change(p: Pick, d: number) {
    p.count += d
    if (p.count <= 0) group = group.filter((x) => x !== p)
  }

  const tokens = $derived(group.map((p) => ({ p, t: table.wikiCache[`monster/${p.id}`]?.use.token })))
  const ready = $derived(group.length > 0 && tokens.every((x) => x.t))
  const crew = () => tokens.flatMap(({ p, t }) => (t ? Array.from({ length: p.count }, () => t) : []))
  function place() {
    onPlace(crew())
  }

  // --- сохранить на потом ---
  let name = $state(untrack(() => edit?.name ?? ''))
  let here = $state(untrack(() => (edit ? !!edit.scene : true)))
  untrack(() => {
    for (const t of edit?.tokens ?? []) {
      const m = bestiary.find((x) => x.id === t.stat)
      if (m) add(m)
    }
  })
  function save() {
    const scene = here ? (edit?.scene ?? table.scene?.id ?? null) : null
    link.send({ type: 'saveEncounter', id: edit?.id ?? newId(), encounter: { name, scene, spots: false, tokens: gathered(crew(), 0, 0) } })
    table.flash(`Встреча «${name.trim()}» сохранена.`)
    onSaved()
  }
</script>

<div class="enc">
  <section class="party">
    <div class="ph">Партия · бюджет опыта</div>
    {#each heroes as h (h.id)}
      <label class="chk"><input type="checkbox" checked={inParty(h.id, h.owner)} onchange={(e) => (left[h.id] = e.currentTarget.checked)} />{h.sheet.name || h.name} <small>ур. {h.sheet.level}</small></label>
    {:else}<p class="dim">Готовых героев нет.</p>{/each}
    <div class="budget">
      {#each DIFFICULTIES as name, i (name)}
        <div class:on={grade === i}><small>{name}</small><b>{budget[i].toLocaleString(locale)}</b></div>
      {/each}
    </div>
  </section>

  <section class="pick">
    <input class="f" type="search" placeholder="Существо или ПО (например, 1/2)…" bind:value={query} />
    <ul class="list">
      {#each found as m (m.id)}
        <li><button onclick={() => add(m)} title="Добавить во встречу"><span>{m.name}</span><small>ПО {m.cr} · {crXp(m.cr).toLocaleString(locale)}</small></button></li>
      {/each}
    </ul>
  </section>

  <section class="group">
    <div class="ph">Встреча</div>
    {#each group as p (p.id)}
      <div class="row">
        <button class="b sm" onclick={() => change(p, -1)}>−</button><b>{p.count}</b><button class="b sm" onclick={() => change(p, 1)}>+</button>
        <span class="nm">{p.name}</span>
        <small class:warn={level > 0 && crValue(p.cr) > level} title={level > 0 && crValue(p.cr) > level ? 'ПО выше уровня партии: одно действие может вывести героя из боя' : ''}>ПО {p.cr}</small>
        <small>{(crXp(p.cr) * p.count).toLocaleString(locale)}</small>
      </div>
    {:else}<p class="dim">Щёлкните существо слева, чтобы добавить.</p>{/each}
    <div class="sum">
      <span>Опыт: <b>{total.toLocaleString(locale)}</b></span>
      <span class="grade g{grade}">{grade < 0 ? '—' : grade < 3 ? DIFFICULTIES[grade] : 'Выше высокой'}</span>
    </div>
    {#if levels.length && count > levels.length * 2}
      <p class="note">Существ больше двух на героя: SRD советует брать хрупких, иначе бой затянется.</p>
    {/if}
    <button class="b primary wide" onclick={place} disabled={!ready}>{ready || !group.length ? 'На карту (скрыто от игроков)' : 'Загружаем статблоки…'}</button>
    <form class="keep" onsubmit={(e) => { e.preventDefault(); save() }}>
      <input class="f" bind:value={name} maxlength="80" placeholder="Название встречи" aria-label="Название встречи" />
      <button class="b" disabled={!ready || !name.trim()}>Сохранить</button>
    </form>
    <label class="chk"><input type="checkbox" bind:checked={here} />для сцены «{table.library?.scenes.find((s) => s.id === (edit?.scene ?? table.scene?.id))?.name ?? table.scene?.name}»</label>
  </section>
</div>

<style>
  .enc { display: grid; grid-template-columns: 200px 1fr 1fr; gap: 10px; padding: 8px 10px; height: 100%; box-sizing: border-box; font-size: 13px; }
  section { display: flex; flex-direction: column; gap: 4px; min-height: 0; }
  .ph { color: var(--dim); font: 600 11px var(--sans); text-transform: uppercase; letter-spacing: .5px; padding-bottom: 2px; }
  .chk { display: flex; align-items: center; gap: 6px; }
  .chk small, .dim { color: var(--dim); }
  .budget { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; margin-top: 8px; }
  .budget div { border: 1px solid var(--line); border-radius: 4px; padding: 3px; text-align: center; background: #0004; }
  .budget div.on { border-color: var(--accent); background: #ff640022; }
  .budget small { display: block; color: var(--dim); font-size: 10.5px; }
  .list { list-style: none; margin: 0; padding: 0; overflow: auto; flex: 1; border: 1px solid var(--line); border-radius: 4px; }
  .list button { display: flex; justify-content: space-between; gap: 8px; width: 100%; background: none; border: 0; border-bottom: 1px solid #ffffff0d; color: var(--text); padding: 4px 8px; cursor: pointer; text-align: left; font-size: 13px; }
  .list button:hover { background: #ff640018; }
  .list small { color: var(--dim); white-space: nowrap; }
  .group { overflow: auto; }
  .row { display: flex; align-items: center; gap: 5px; }
  .row b { min-width: 16px; text-align: center; }
  .row .nm { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row small { color: var(--dim); white-space: nowrap; }
  .row small.warn { color: #e0a040; }
  .sum { display: flex; justify-content: space-between; align-items: center; border-top: 1px solid var(--line); margin-top: 6px; padding-top: 6px; }
  .grade { padding: 1px 8px; border-radius: 9px; border: 1px solid var(--line); }
  .g0 { border-color: #6fbf5a; color: #8fd77a; }
  .g1 { border-color: #d2a03a; color: #e8c070; }
  .g2 { border-color: #e07a3a; color: #f09a5a; }
  .g3 { border-color: #e05a4a; color: #ff7a6a; }
  .note { color: #e0a040; font-size: 12px; margin: 4px 0; }
  .wide { margin-top: 6px; }
  .keep { display: flex; gap: 6px; margin-top: 4px; }
  .keep .f { flex: 1; min-width: 0; }
</style>
