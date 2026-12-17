<!-- НПЦ мастера: неполный лист (имя, портрет, КЗ, хиты, атаки, заметки) без класса
     и уровней. Можно начать с существа из бестиария. Хранится заготовкой токена:
     видит только мастер, на карту ставится перетаскиванием из «Персонажей». -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Cropper from './Cropper.svelte'
  import Medallion from './Medallion.svelte'
  import type { NpcAttack } from '../protocol/dnd5e/NpcAttack'
  import type { NpcGood } from '../protocol/dnd5e/NpcGood'
  import { findSpell, srd } from './srd'
  import type { NpcSheet } from '../protocol/dnd5e/NpcSheet'
  import type { TokenTemplate, TableLink, TableState } from '../table/state.svelte'
  import { npcPortrait } from './npc'
  import { TRADES, needsPrice, randomGoods, type Trade } from './randomNpc'
  import { CREATURE_LIST } from './creature'
  import type { CreatureType } from '../protocol/dnd5e/CreatureType'

  let { table, link, id, onSaved, onDeleted }: {
    table: TableState
    link: TableLink
    /** Заготовка, которую правим. */
    id: string
    onSaved?: () => void
    onDeleted: () => void
  } = $props()

  const COLORS = ['#7a2a1f', '#5a1f18', '#4a2a6a', '#2c4f8a', '#1f4a55', '#2f6a3e', '#8a6a1f', '#4a4a52']
  const SIZES = [{ v: 1, n: 'Средний 1×1' }, { v: 2, n: 'Большой 2×2' }, { v: 3, n: 'Огромный 3×3' }, { v: 4, n: 'Громадный 4×4' }]

  const saved = $derived(table.templates.find((t) => t.id === id))

  let name = $state('')
  let note = $state('')
  let size = $state(1)
  let color = $state(COLORS[0])
  let img = $state<string | null>(null)
  let stat = $state<string | null>(null)
  let hp = $state(10)
  let ac = $state(10)
  let attacks = $state<NpcAttack[]>([])
  let notes = $state('')
  /** Пусто — как у существа бестиария, иначе гуманоид. */
  let creature = $state<CreatureType | ''>('')
  let spells = $state<string[]>([])
  let merchant = $state(false)
  let goods = $state<NpcGood[]>([])
  let loaded = $state('')

  /** Поля — из сохранённой заготовки (при открытии и после ответа сервера). */
  function load(t: TokenTemplate | undefined) {
    const sheet = (t?.npc?.data ?? {}) as Partial<NpcSheet>
    name = t?.name ?? ''
    note = t?.note ?? ''
    size = t?.size ?? 1
    color = t?.color || COLORS[0]
    img = t?.img ?? null
    stat = t?.npc?.stat ?? null
    hp = t?.npc?.resources?.hp?.max ?? 10
    ac = sheet.ac || 10
    creature = sheet.creature ?? ''
    attacks = (sheet.attacks ?? []).map((a) => ({ ...a }))
    spells = [...(sheet.spells ?? [])]
    merchant = !!sheet.merchant
    goods = (sheet.goods ?? []).map((g) => ({ ...g }))
    notes = t?.npc?.notes ?? ''
  }
  $effect(() => {
    if (loaded !== id) {
      load(saved)
      loaded = id
    }
  })

  // ---------- из бестиария ----------
  let query = $state('')
  let wanted = $state<string | null>(null)
  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })
  const norm = (s: string) => s.toLowerCase().replaceAll('ё', 'е')
  const monsters = $derived((table.wikiCatalog ?? []).filter((a) => a.id.startsWith('monster/')))
  const found = $derived(query.trim() ? monsters.filter((a) => norm(a.title).includes(norm(query.trim()))).slice(0, 8) : [])
  const monster = $derived(stat ? table.wikiCache[`monster/${stat}`]?.use.token : undefined)
  $effect(() => {
    if (stat && !table.wikiCache[`monster/${stat}`]) link.send({ type: 'wikiOpen', id: `monster/${stat}` })
  })

  function pick(articleId: string) {
    wanted = articleId
    query = ''
    if (!table.wikiCache[articleId]) link.send({ type: 'wikiOpen', id: articleId })
  }
  // Статья пришла — заполняем лист числами существа.
  $effect(() => {
    if (!wanted) return
    const m = table.wikiCache[wanted]?.use.token
    if (!m) return
    wanted = null
    stat = m.stat
    if (!name.trim() || name === saved?.name) name = m.name
    note = m.note
    size = m.size
    color = m.color
    hp = m.hp
    ac = m.ac
  })

  // ---------- портрет ----------
  let picker: HTMLInputElement
  let file = $state<File | null>(null)
  let uploading = $state(false)
  async function cropped(blob: Blob) {
    file = null
    uploading = true
    img = await link.uploadImage(blob, 'png')
    uploading = false
  }

  // ---------- атаки ----------
  function addAttack() {
    attacks.push({ name: '', bonus: 3, damage: '1d6+1', kind: '', range: 0 })
  }
  /** Готовые атаки: оружие SRD и атаки выбранного существа бестиария. */
  const readyAttacks = $derived([
    ...(monster?.attacks ?? []).filter((m) => m.bonus !== null && m.damage).map((m) => ({ name: m.name, bonus: m.bonus ?? 0, damage: m.damage ?? '', kind: '', range: 0, from: 'бестиарий' })),
    ...srd.items.filter((i) => i.weapon).map((i) => ({
      name: i.name, bonus: 3, damage: `${i.weapon!.damage}+1`, kind: i.weapon!.damageType,
      range: i.weapon!.ranged ? Number(/\d+/.exec(i.weapon!.range ?? '')?.[0] ?? 80) : 0, from: 'оружие',
    })),
  ])
  let attackQuery = $state('')
  function addReadyAttack() {
    const a = readyAttacks.find((x) => x.name.toLowerCase() === attackQuery.trim().toLowerCase())
    if (!a) return
    const { from: _from, ...atk } = a
    attacks.push(atk)
    attackQuery = ''
  }

  // ---------- заклинания ----------
  const allSpells = $derived([
    ...srd.spells.map((s) => ({ id: s.id, name: s.name, sub: s.level ? `${s.level} круг` : 'заговор' })),
    ...(table.wikiCatalog ?? []).filter((a) => a.section === 'homebrew' && a.subtitle?.includes('круг') && !findSpell(a.id)).map((a) => ({ id: a.id, name: a.title, sub: a.subtitle })),
  ])
  const spellName = (id: string) => allSpells.find((s) => s.id === id)?.name ?? id
  let spellQuery = $state('')
  function addSpell() {
    const s = allSpells.find((x) => x.name.toLowerCase() === spellQuery.trim().toLowerCase())
    if (s && !spells.includes(s.id)) spells.push(s.id)
    spellQuery = ''
  }

  // ---------- товары ----------
  const wares = $derived((table.wikiCatalog ?? []).filter((a) => a.inventoryItem))
  let goodQuery = $state('')
  function addGood() {
    const a = wares.find((x) => x.title.toLowerCase() === goodQuery.trim().toLowerCase())
    if (a && !goods.some((g) => g.article === a.id)) goods.push({ article: a.id, name: a.title, quantity: 5, price: 0 })
    goodQuery = ''
  }

  /** Заполнить лавку товарами вида: то, что уже стоит, остаётся. */
  function fill(trade: Trade) {
    const fresh = randomGoods(table.wikiCatalog ?? [], trade).filter((a) => !goods.some((g) => g.article === a.article))
    goods.push(...fresh)
    if (!fresh.length) table.flash('Все выпавшие товары уже в лавке — нажмите ещё раз.')
  }

  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, Math.round(Number(v) || 0)))

  function save() {
    if (!name.trim()) return table.flash('У НПЦ должно быть имя.')
    const max = clamp(hp, 1, 9999)
    const sheet: NpcSheet = {
      ac: clamp(ac, 1, 30),
      creature: creature || undefined,
      attacks: attacks.filter((a) => a.name.trim()).map((a) => ({ ...a, bonus: clamp(a.bonus, -10, 30), range: clamp(a.range, 0, 1000) })),
      spells: [...spells],
      merchant,
      goods: merchant ? goods.map((g) => ({ ...g, quantity: clamp(g.quantity, 1, 999), price: clamp(g.price, 0, 99999900) })) : [],
    }
    link.send({
      type: 'saveTemplate',
      id,
      template: {
        name: name.trim(), size, color, note: note.trim(), img: img ?? undefined,
        npc: { stat: stat ?? undefined, resources: { hp: { current: max, max, temp: 0 } }, bars: ['hp'], notes, data: sheet },
      },
    })
    table.flash(`НПЦ «${name.trim()}» сохранён.`)
    onSaved?.()
  }

  let confirm = $state(false)
  function remove() {
    link.send({ type: 'deleteTemplate', id })
    onDeleted()
  }

  const portrait = $derived(npcPortrait({ img, npc: { stat: stat ?? undefined } }))
</script>

<input class="hidden" type="file" accept="image/png,image/jpeg,image/webp" bind:this={picker}
  onchange={(e) => {
    const input = e.currentTarget as HTMLInputElement
    file = input.files?.[0] ?? null
    input.value = ''
  }} />

<div class="npc">
  <div class="head">
    <Medallion {portrait} {color} name={name || '?'} {link} size={86} />
    <div class="col">
      <input class="f big" bind:value={name} placeholder="Имя: староста Ивар" maxlength="40" aria-label="Имя НПЦ" />
      <input class="f" bind:value={note} placeholder="Подпись: трактирщик, ПО 1/4" maxlength="60" aria-label="Подпись" />
      <div class="row">
        <button class="b sm" onclick={() => picker.click()} disabled={uploading}><Icon name="upload" size={14} />{uploading ? 'Загружаем…' : 'Портрет'}</button>
        {#if img}<button class="b sm ghost" onclick={() => (img = null)}>Без портрета</button>{/if}
        <select class="f sel" bind:value={size} aria-label="Размер">
          {#each SIZES as s (s.v)}<option value={s.v}>{s.n}</option>{/each}
        </select>
        {#each COLORS as c (c)}
          <button type="button" class="sw" class:on={c === color} style="background:{c}" onclick={() => (color = c)} aria-label="Цвет {c}" title="Цвет токена"></button>
        {/each}
      </div>
    </div>
  </div>

  <h4 class="sect">Из бестиария</h4>
  <div class="best">
    {#if stat}
      <div class="row">
        <span class="tag">Основа: {monster?.name ?? stat}</span>
        <button class="b sm ghost" onclick={() => (stat = null)} title="Отвязать от бестиария">Отвязать</button>
      </div>
    {/if}
    <div class="search">
      <Icon name="search" size={14} />
      <input bind:value={query} placeholder={stat ? 'Сменить существо…' : 'Начать с существа: гоблин, бандит…'} aria-label="Поиск в бестиарии" />
    </div>
    {#if found.length}
      <div class="found">
        {#each found as a (a.id)}
          <button class="hit" onclick={() => pick(a.id)}>{a.title}<small>{a.subtitle}</small></button>
        {/each}
      </div>
    {/if}
  </div>

  <h4 class="sect">Бой</h4>
  <div class="nums">
    <label>Тип существа <select class="f sel" bind:value={creature} title="От типа зависят заклинания, «Изгнание нежити» и магическое оружие">
      <option value="">{stat ? 'как в бестиарии' : 'Гуманоид (обычно)'}</option>
      {#each CREATURE_LIST as [id, title] (id)}<option value={id}>{title}</option>{/each}
    </select></label>
    <label>КЗ <input class="f num" type="number" min="1" max="30" bind:value={ac} /></label>
    <label>Хиты <input class="f num" type="number" min="1" max="9999" bind:value={hp} /></label>
  </div>

  <div class="atk">
    <div class="ah"><span>Атака</span><span>Попадание</span><span>Урон</span><span>Вид урона</span><span>Дистанция, фт</span><span></span></div>
    {#each attacks as a, i (i)}
      <div class="ar">
        <input class="f" bind:value={a.name} placeholder="Дубинка" maxlength="40" aria-label="Название атаки" />
        <input class="f num" type="number" min="-10" max="30" bind:value={a.bonus} aria-label="Бонус попадания" />
        <input class="f" bind:value={a.damage} placeholder="1d6+1" maxlength="40" aria-label="Урон" />
        <input class="f" bind:value={a.kind} placeholder="дробящий" maxlength="20" aria-label="Вид урона" />
        <input class="f num" type="number" min="0" max="1000" step="5" bind:value={a.range} aria-label="Дистанция (0 — рукопашная)" title="0 — рукопашная" />
        <button class="b sm ghost sq" onclick={() => attacks.splice(i, 1)} title="Убрать атаку" aria-label="Убрать атаку"><Icon name="trash" size={13} /></button>
      </div>
    {/each}
    {#if monster?.attacks.length}
      <p class="dim small">Из бестиария: {monster.attacks.map((x) => x.name).join(', ')}. Свои атаки идут первыми.</p>
    {/if}
    <div class="row">
      <input class="f pick" list="npc-attacks" bind:value={attackQuery} placeholder="+ Атака: оружие или атака существа…" aria-label="Готовая атака"
        onchange={addReadyAttack} onkeydown={(ev) => ev.key === 'Enter' && (ev.preventDefault(), addReadyAttack())} />
      <button class="b sm ghost" onclick={addAttack} title="Пустая строка — заполнить вручную"><Icon name="plus" size={13} />Своя атака</button>
    </div>
    <datalist id="npc-attacks">{#each readyAttacks as a (a.from + a.name)}<option value={a.name}>{a.from} · {a.damage} {a.kind}</option>{/each}</datalist>
  </div>

  <h4 class="sect">Заклинания</h4>
  <div class="chipsrow">
    {#each spells as id, i (id)}
      <span class="chip">{spellName(id)}<button class="x" onclick={() => spells.splice(i, 1)} aria-label="Убрать {spellName(id)}">✕</button></span>
    {:else}
      <span class="dim small">Нет. Мастер творит их из панели «Бой» токена.</span>
    {/each}
  </div>
  <input class="f pick" list="npc-spells" bind:value={spellQuery} placeholder="+ Заклинание: огненный шар, лечение ран…" aria-label="Добавить заклинание"
    onchange={addSpell} onkeydown={(ev) => ev.key === 'Enter' && (ev.preventDefault(), addSpell())} />
  <datalist id="npc-spells">{#each allSpells as s (s.id)}<option value={s.name}>{s.sub}</option>{/each}</datalist>

  <h4 class="sect">Торговля</h4>
  <label class="check"><input type="checkbox" bind:checked={merchant} /> Торговец — на карте сразу стоит лавкой с этими товарами</label>
  {#if merchant}
    <div class="goods">
      <div class="fill"><span class="dim">Заполнить товарами:</span>{#each TRADES as t (t.id)}<button class="b sm" onclick={() => fill(t.id)}>{t.title}</button>{/each}</div>
      {#if goods.length}<div class="gh"><span>Товар</span><span>Запас</span><span>Цена, мм (0 — по статье)</span><span></span></div>{/if}
      {#each goods as g, i (g.article)}
        <div class="gr">
          <span class="gn">{g.name}{#if needsPrice(g)}<em>нужна цена</em>{/if}</span>
          <input class="f num" type="number" min="1" max="999" bind:value={g.quantity} aria-label="Запас" />
          <input class="f num" type="number" min="0" max="99999900" bind:value={g.price} aria-label="Цена в медных" />
          <button class="b sm ghost sq" onclick={() => goods.splice(i, 1)} title="Убрать товар" aria-label="Убрать товар"><Icon name="trash" size={13} /></button>
        </div>
      {/each}
      <input class="f pick" list="npc-goods" bind:value={goodQuery} placeholder="+ Товар из вики: верёвка, зелье лечения…" aria-label="Добавить товар"
        onchange={addGood} onkeydown={(ev) => ev.key === 'Enter' && (ev.preventDefault(), addGood())} />
      <datalist id="npc-goods">{#each wares as a (a.id)}<option value={a.title}>{a.subtitle}</option>{/each}</datalist>
    </div>
  {/if}

  <h4 class="sect">Заметки мастера</h4>
  <textarea class="f notes" bind:value={notes} maxlength="4000" rows="5" placeholder="Кто это, что знает, чего хочет. Игроки этого не видят."></textarea>

  <div class="foot">
    <button class="b primary" onclick={save}><Icon name="check" size={14} />Сохранить</button>
    <span class="dim small">Видит только мастер. На карту — перетащите из вкладки «Персонажи».</span>
    <span class="sp"></span>
    {#if saved}
      {#if confirm}
        <button class="b sm ember" onclick={remove}>Удалить навсегда</button>
      {:else}
        <button class="b sm" onclick={() => (confirm = true)}><Icon name="trash" size={14} />Удалить</button>
      {/if}
    {/if}
  </div>
</div>

{#if file}
  <Cropper {file} onDone={cropped} onCancel={() => (file = null)} />
{/if}

<style>
  .hidden { display: none; }
  .npc { max-width: 760px; margin: 0 auto; padding: 16px 20px 24px; }
  .head { display: flex; gap: 18px; align-items: center; }
  .col { flex: 1; display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .big { font-size: 18px; font-weight: 600; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .sel { width: auto; height: 28px; font-size: 12px; }
  .sw { width: 16px; height: 16px; border-radius: 50%; border: 0; cursor: pointer; box-shadow: 0 0 0 1px #000; }
  .sw.on { box-shadow: 0 0 0 1px #000, 0 0 0 3px var(--accent); }
  .best { display: flex; flex-direction: column; gap: 6px; }
  .search { display: flex; align-items: center; gap: 6px; height: 32px; padding: 0 8px; border-radius: 4px; background: #0008; border: 1px solid var(--line); color: var(--muted); }
  .search input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--text); font: 13px var(--sans); }
  .found { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 4px; }
  .hit { text-align: left; background: #ffffff08; border: 1px solid var(--seam); border-radius: 3px; color: var(--text); padding: 4px 8px; cursor: pointer; font: inherit; }
  .hit:hover { border-color: var(--brass); }
  .hit small { display: block; color: var(--dim); font-size: 11px; }
  .nums { display: flex; gap: 16px; }
  .nums label { display: flex; align-items: center; gap: 6px; color: var(--muted); }
  .num { width: 72px; }
  .atk { display: flex; flex-direction: column; gap: 4px; margin-top: 10px; align-items: flex-start; }
  .ah, .ar { display: grid; grid-template-columns: 1.6fr 80px 1fr 1fr 96px 30px; gap: 4px; width: 100%; align-items: center; }
  .ah { font-size: 11px; color: var(--dim); }
  .ar .num { width: 100%; }
  .pick { flex: 1; min-width: 220px; height: 28px; font-size: 12px; }
  .chipsrow { display: flex; flex-wrap: wrap; gap: 4px; margin-bottom: 6px; }
  .chip { cursor: default; }
  .x { background: none; border: 0; color: var(--dim); cursor: pointer; padding: 0; }
  .check { display: flex; align-items: center; gap: 6px; color: var(--muted); }
  .fill { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
  .gn em { margin-left: 6px; font-style: normal; font-size: 11px; color: #ffb27a; }
  .goods { display: flex; flex-direction: column; gap: 4px; margin-top: 6px; }
  .gh, .gr { display: grid; grid-template-columns: 1fr 80px 150px 30px; gap: 4px; align-items: center; }
  .gh { font-size: 11px; color: var(--dim); }
  .gr .num { width: 100%; }
  .notes { width: 100%; resize: vertical; font: 13px var(--sans); }
  .foot { display: flex; align-items: center; gap: 10px; margin-top: 16px; flex-wrap: wrap; }
  .sp { flex: 1; }
</style>
