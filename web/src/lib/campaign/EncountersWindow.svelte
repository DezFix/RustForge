<!-- Сохранённые встречи мастера: сложность под нынешнюю группу, «Поставить» —
     токены на карту, скрытыми от игроков. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Encounter } from '../protocol/Encounter'
  import type { Token } from '../protocol/Token'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import { tokenDraft } from '../table/actions'
  import { DIFFICULTIES, crOf, crXp, difficulty, partyBudget } from '../hero/encounter'

  let { table, link, picked, onPlace, onBuild }: {
    table: TableState; link: TableLink
    /** Токены, выделенные на карте. */
    picked: Token[]
    /** Поставить на карту; вернёт id новых токенов. */
    onPlace: (e: Encounter) => string[]
    /** Конструктор встречи: новая или с готовым составом. */
    onBuild: (e?: Encounter) => void
  } = $props()

  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  let all = $state(false)
  const list = $derived(table.encounters.filter((e) => all || e.scene === table.scene?.id))
  const dnd = $derived(table.gameSystem?.id === 'dnd5e')
  const ratings = $derived(new Map((table.wikiCatalog ?? []).filter((a) => a.id.startsWith('monster/')).map((a) => [a.id.slice(8), crOf(a.subtitle)])))
  const budget = $derived(partyBudget(table.characters.filter((c) => c.owner && !c.draft).map((c) => c.sheet.level)))

  const base = (name: string) => name.replace(/\s+\d+$/, '')
  function crowd(e: Encounter) {
    const n = new Map<string, number>()
    for (const t of e.tokens) n.set(base(t.name), (n.get(base(t.name)) ?? 0) + 1)
    return [...n].map(([name, count]) => (count > 1 ? `${name} ×${count}` : name)).join(', ')
  }
  function grade(e: Encounter) {
    if (!dnd || !budget[2]) return ''
    const xp = e.tokens.reduce((sum, t) => sum + crXp(ratings.get(t.stat ?? '') ?? ''), 0)
    const g = difficulty(xp, budget)
    return g < 0 ? '' : g < 3 ? `${DIFFICULTIES[g].toLowerCase()} сложность` : 'сложность выше высокой'
  }
  const place = (e: Encounter) => (e.scene ? table.library?.scenes.find((s) => s.id === e.scene)?.name : null) ?? 'без сцены'

  // --- поставить ---
  let sent = $state<string[]>([])
  const landed = $derived(sent.length > 0 && sent.every((id) => table.tokens.some((t) => t.id === id)))

  // --- сохранить с карты ---
  const crew = $derived((picked.length ? picked : table.tokens).filter((t) => !t.character))
  let name = $state('')
  function saveMap() {
    const tokens = crew.map((t) => ({ ...tokenDraft(t), name: t.stat ? base(t.name) : t.name }))
    link.send({ type: 'saveEncounter', id: newId(), encounter: { name, scene: table.scene?.id ?? null, spots: true, tokens } })
    name = ''
  }

  // --- название и удаление ---
  let renaming = $state('')
  let dropping = $state('')
  function rename(e: Encounter, name: string) {
    renaming = ''
    if (!name.trim() || name.trim() === e.name) return
    const { id, ...rest } = $state.snapshot(e)
    link.send({ type: 'saveEncounter', id, encounter: { ...rest, name } })
  }
</script>

<div class="enc">
  <div class="top">
    <span class="seg">
      <button class="b sm" class:on={!all} onclick={() => (all = false)}>Эта сцена</button>
      <button class="b sm" class:on={all} onclick={() => (all = true)}>Все</button>
    </span>
    <span class="sp"></span>
    {#if dnd}<button class="b sm" onclick={() => onBuild()}><Icon name="plus" size={13} />Собрать встречу</button>{/if}
  </div>

  <div class="list">
    {#each list as e (e.id)}
      <div class="it">
        <span class="p" aria-hidden="true">{e.name[0]?.toUpperCase()}</span>
        <div class="m">
          {#if renaming === e.id}
            <!-- svelte-ignore a11y_autofocus -->
            <input class="f" value={e.name} maxlength="80" aria-label="Название встречи" autofocus
              onkeydown={(ev) => { if (ev.key === 'Enter') ev.currentTarget.blur() }} onblur={(ev) => rename(e, ev.currentTarget.value)} />
          {:else}
            <button class="nm" title="Переименовать" onclick={() => (renaming = e.id)}><span translate="no">{e.name}</span></button>
          {/if}
          <small>{[crowd(e), grade(e), place(e)].filter(Boolean).join(' · ')}</small>
        </div>
        <button class="b sm primary" onclick={() => (sent = onPlace(e))}>Поставить</button>
        {#if dnd && !e.spots && e.tokens.every((t) => ratings.has(t.stat ?? ''))}
          <button class="b sq ghost" title="Изменить состав" aria-label="Изменить «{e.name}»" onclick={() => onBuild(e)}><Icon name="quill" size={13} /></button>
        {/if}
        {#if dropping === e.id}
          <button class="b sm ember" onclick={() => { link.send({ type: 'deleteEncounter', id: e.id }); dropping = '' }}>Удалить?</button>
        {:else}
          <button class="b sq ghost" title="Удалить встречу" aria-label="Удалить «{e.name}»" onclick={() => (dropping = e.id)}><Icon name="trash" size={13} /></button>
        {/if}
      </div>
    {:else}
      <p class="none">{all || !table.encounters.length ? 'Сохранённых встреч пока нет.' : 'Для этой сцены встреч нет. Остальные — во «Все».'}</p>
    {/each}
  </div>
  {#if landed}<div class="say" role="status">Поставлено токенов: {sent.length}. Скрыты от игроков.</div>{/if}

  <form class="save" onsubmit={(ev) => { ev.preventDefault(); saveMap() }}>
    <input class="f" bind:value={name} maxlength="80" placeholder="Название встречи" aria-label="Название новой встречи" />
    <button class="b" disabled={!name.trim() || !crew.length} title="Запомнить существ и их места">Сохранить с карты: {crew.length}</button>
  </form>
  <p class="hint">{picked.length ? 'Сохранятся выделенные существа и их места.' : 'Сохранятся все существа сцены, кроме героев. Чтобы взять часть — выделите их на карте.'}</p>
</div>

<style>
  .enc { display: flex; flex-direction: column; gap: 8px; padding: 10px; height: 100%; box-sizing: border-box; }
  .top, .save { display: flex; gap: 8px; align-items: center; }
  .sp { flex: 1; }
  .seg { display: inline-flex; }
  .seg .b { border-radius: 0; margin-left: -1px; }
  .seg .b:first-child { border-radius: 4px 0 0 4px; }
  .seg .b:last-child { border-radius: 0 4px 4px 0; }
  .list { flex: 1; min-height: 60px; overflow: auto; }
  .it { display: flex; align-items: center; gap: 8px; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .it:last-child { border: 0; }
  .m { flex: 1; min-width: 0; }
  .m small { display: block; color: var(--muted); font-size: 12px; }
  .m .f { width: 100%; }
  .nm { background: none; border: 0; padding: 0; color: var(--text); font: inherit; text-align: left; cursor: text; }
  .p { width: 28px; height: 28px; border-radius: 4px; background: #3a2f22; border: 1px solid var(--brass); display: grid; place-items: center; font: 600 13px var(--serif); flex: none; }
  .none { color: var(--dim); text-align: center; margin: 24px 0; }
  .say { padding: 7px 10px; border-left: 2px solid var(--dim); background: #0005; font-size: 13px; color: var(--muted); }
  .save { border-top: 1px solid var(--line); padding-top: 8px; }
  .save .f { flex: 1; min-width: 0; }
  .hint { margin: 0; color: var(--dim); font-size: 12px; }
</style>
