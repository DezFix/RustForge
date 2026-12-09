<!-- НПЦ мастера: неполный лист (имя, портрет, КЗ, хиты, атаки, заметки) без класса
     и уровней. Можно начать с существа из бестиария. Хранится заготовкой токена:
     видит только мастер, на карту ставится перетаскиванием из «Персонажей». -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Cropper from './Cropper.svelte'
  import Medallion from './Medallion.svelte'
  import type { NpcAttack } from '../protocol/dnd5e/NpcAttack'
  import type { NpcSheet } from '../protocol/dnd5e/NpcSheet'
  import type { TokenTemplate, TableLink, TableState } from '../table/state.svelte'
  import { npcPortrait } from './npc'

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
    attacks = (sheet.attacks ?? []).map((a) => ({ ...a }))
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

  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, Math.round(Number(v) || 0)))

  function save() {
    if (!name.trim()) return table.flash('У НПЦ должно быть имя.')
    const max = clamp(hp, 1, 9999)
    const sheet: NpcSheet = {
      ac: clamp(ac, 1, 30),
      attacks: attacks.filter((a) => a.name.trim()).map((a) => ({ ...a, bonus: clamp(a.bonus, -10, 30), range: clamp(a.range, 0, 1000) })),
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

  <h4 class="sec">Из бестиария</h4>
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

  <h4 class="sec">Бой</h4>
  <div class="nums">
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
    <button class="b sm" onclick={addAttack}><Icon name="plus" size={13} />Атака</button>
  </div>

  <h4 class="sec">Заметки мастера</h4>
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
  h4.sec { margin: 16px 0 6px; font: 600 12px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .6px; }
  .best { display: flex; flex-direction: column; gap: 6px; }
  .search { display: flex; align-items: center; gap: 6px; height: 32px; padding: 0 8px; border-radius: 3px; background: #0006; border: 1px solid var(--seam); color: var(--muted); }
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
  .notes { width: 100%; resize: vertical; font: 13px var(--sans); }
  .foot { display: flex; align-items: center; gap: 10px; margin-top: 16px; flex-wrap: wrap; }
  .sp { flex: 1; }
</style>
