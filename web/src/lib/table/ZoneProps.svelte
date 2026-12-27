<!-- Свойства зоны (редактор мастера): переход в другое место или событие —
     когда, на кого и что происходит. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import type { LinkAction } from '../protocol/LinkAction'
  import type { MediaFile } from '../protocol/MediaFile'
  import type { PassageWho } from '../protocol/PassageWho'
  import type { Zone } from '../protocol/Zone'
  import type { ZoneAct } from '../protocol/ZoneAct'
  import type { ZoneDraft } from '../protocol/ZoneDraft'
  import type { ZoneKind } from '../protocol/ZoneKind'
  import type { ZoneReader } from '../protocol/ZoneReader'
  import type { ZoneWhen } from '../protocol/ZoneWhen'
  import type { ZoneWhom } from '../protocol/ZoneWhom'
  import { ambientTracks, AMBIENT_PREFIX } from './ambient'
  import type { TableLink, TableState } from './state.svelte'
  import { zoneDraft, zoneTitle } from './zones'

  let { zone: z, table, link, rules = [], rule, onPickPoint, onPickSound }: {
    zone: Zone
    table: TableState
    link: TableLink
    /** Действия игровой системы: чем пополнить список и с чего начать. */
    rules?: { id: string; name: string; start: unknown }[]
    /** Редактор действия системы. */
    rule?: Snippet<[unknown, (rule: unknown) => void]>
    /** Показать на карте точку, куда ведёт переход. */
    onPickPoint: (zone: Zone, sceneId: string) => void
    onPickSound: (done: (f: MediaFile) => void) => void
  } = $props()

  type Passage = Extract<ZoneKind, { kind: 'passage' }>
  type Event_ = Extract<ZoneKind, { kind: 'event' }>

  const WHO: { id: PassageWho; name: string }[] = [
    { id: 'one', name: 'Один герой' }, { id: 'party', name: 'Вся группа' }, { id: 'ask', name: 'Спросить мастера' },
  ]
  const WHEN: { id: ZoneWhen; name: string }[] = [
    { id: 'enter', name: 'Вошёл' }, { id: 'leave', name: 'Вышел' }, { id: 'turn', name: 'Начал ход' },
  ]
  const WHOM: { id: ZoneWhom; name: string }[] = [
    { id: 'heroes', name: 'герои игроков' }, { id: 'any', name: 'любой токен' }, { id: 'foes', name: 'враги (токены мастера)' },
  ]
  const READERS: { id: ZoneReader; name: string }[] = [
    { id: 'walker', name: 'вошедшему' }, { id: 'everyone', name: 'всем' }, { id: 'master', name: 'мастеру' },
  ]
  const SWITCH: { id: LinkAction; door: string; light: string }[] = [
    { id: 'on', door: 'открыть', light: 'зажечь' },
    { id: 'off', door: 'закрыть', light: 'погасить' },
    { id: 'toggle', door: 'переключить', light: 'переключить' },
  ]
  const NAMES: Record<ZoneAct['kind'], string> = { text: 'Текст', sound: 'Звук', light: 'Свет', door: 'Дверь', rule: 'Правило' }

  const passage = $derived(z.what.kind === 'passage' ? (z.what as Passage) : null)
  const event = $derived(z.what.kind === 'event' ? (z.what as Event_) : null)
  const scenes = $derived((table.library?.scenes ?? []).filter((s) => s.mapKind !== 'world'))
  const doors = $derived(table.walls.filter((w) => w.door))
  const check = $derived(table.zoneCheck?.id === z.id ? table.zoneCheck : null)
  let adding = $state('text')
  /** Новый текст ещё не написан: сервер пустой не примет. */
  let fresh = $state<string | null>(null)

  const val = (e: Event) => (e.currentTarget as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement).value
  const ticked = (e: Event) => (e.currentTarget as HTMLInputElement).checked

  function save(patch: Partial<ZoneDraft>) {
    const draft = $state.snapshot({ ...zoneDraft(z), ...patch }) as ZoneDraft
    link.send({ type: 'updateZone', id: z.id, zone: draft })
    // Сразу на экране: следующая правка не затрёт эту, пока сервер отвечает.
    const { back, ...shown } = draft
    const own = table.zones.find((x) => x.id === z.id)
    if (own) Object.assign(own, shown, { spent: false, pair: back ? own.pair ?? 'new' : undefined })
  }
  const setPassage = (patch: Partial<Passage>) => passage && save({ what: { ...passage, ...patch } })
  const setEvent = (patch: Partial<Event_>) => event && save({ what: { ...event, ...patch } })
  const setAct = (i: number, act: ZoneAct) => event && setEvent({ acts: event.acts.map((a, j) => (j === i ? act : a)) })
  const push = (act: ZoneAct) => event && setEvent({ acts: [...event.acts, act] })

  function size(e: Event, side: 'w' | 'h') {
    const n = Math.max(1, Math.min(100, Math.round(Number(val(e)) || 1)))
    save({ [side]: n })
  }

  function goTo(e: Event) {
    const id = val(e)
    if (!id) return
    // Точка по умолчанию — середина сцены; мастер уточнит её на карте.
    const grid = scenes.find((s) => s.id === id)?.grid ?? table.scene?.grid
    setPassage({ to: { sceneId: id, col: Math.floor((grid?.cols ?? 1) / 2), row: Math.floor((grid?.rows ?? 1) / 2) } })
  }

  function add() {
    if (adding === 'text') fresh = ''
    else if (adding === 'sound') push({ kind: 'sound', asset: AMBIENT_PREFIX + ambientTracks[6].id, name: ambientTracks[6].name, volume: 70 })
    else if (adding === 'light') push({ kind: 'light', ids: [], set: 'off' })
    else if (adding === 'door') push({ kind: 'door', ids: [], set: 'off' })
    else {
      const r = rules.find((x) => x.id === adding)
      if (r) push({ kind: 'rule', rule: r.start })
    }
  }

  /** Поле появилось по кнопке — ввод сразу в него. */
  function focusNow(el: HTMLElement) {
    setTimeout(() => el.focus())
  }

  function addText(e: Event) {
    const text = val(e).trim()
    fresh = null
    if (text) push({ kind: 'text', text, to: 'walker' })
  }

  const label = (a: ZoneAct) =>
    a.kind === 'rule' ? rules.find((r) => r.id === (a.rule as { kind?: string })?.kind)?.name ?? NAMES.rule : NAMES[a.kind]

  function cellOf(x: number, y: number) {
    const g = table.scene?.grid
    if (!g) return ''
    return `${Math.floor((x - g.offsetX) / g.size) + 1}:${Math.floor((y - g.offsetY) / g.size) + 1}`
  }
  const targets = (kind: 'door' | 'light') => (kind === 'door'
    ? doors.map((w) => ({ id: w.id, name: `Дверь ${cellOf((w.x1 + w.x2) / 2, (w.y1 + w.y2) / 2)}` }))
    : table.lights.map((l) => ({ id: l.id, name: `${l.name || 'Свет'} ${cellOf(l.x, l.y)}` })))

  function sound(i: number, act: Extract<ZoneAct, { kind: 'sound' }>, e: Event) {
    const id = val(e)
    const track = ambientTracks.find((t) => t.id === id)
    if (track) setAct(i, { ...act, asset: AMBIENT_PREFIX + track.id, name: track.name })
    else if (id === 'media') onPickSound((f) => setAct(i, { ...act, asset: f.asset, name: f.name }))
  }
</script>

<div class="head"><Icon name={passage ? 'stairs' : 'zone'} size={18} /><b>Зона: {zoneTitle(z)}</b>
  {#if z.hidden}<span class="tag">скрыта</span>{/if}</div>
<label><span class="lab">Название</span>
  <input class="f" maxlength="60" placeholder={passage ? 'Лестница вниз' : 'Шепчущий коридор'} value={z.name} onchange={(e) => save({ name: val(e) })} /></label>

{#if passage}
  <div class="fld"><span class="lab">Куда</span>
    <div class="row">
      <select class="f" aria-label="Сцена" value={passage.to?.sceneId ?? ''} onchange={goTo}>
        <option value="" disabled>Выберите сцену</option>
        {#if table.scene}<option value={table.scene.id}>Эта же сцена</option>{/if}
        {#each scenes as s (s.id)}{#if s.id !== table.scene?.id}<option value={s.id}>{s.name}</option>{/if}{/each}
      </select>
      <button class="b" disabled={!passage.to} onclick={() => passage.to && onPickPoint(z, passage.to.sceneId)}>Показать точку</button>
    </div>
    {#if passage.to}<p class="hint">Клетка {passage.to.col + 1}:{passage.to.row + 1}. «Показать точку» откроет эту сцену: щёлкните, где герой выйдет.</p>{/if}
  </div>
  <div class="fld"><span class="lab">Кто идёт</span>
    <div class="seg">{#each WHO as w (w.id)}<button class="b sm" class:on={passage.who === w.id} aria-pressed={passage.who === w.id} onclick={() => setPassage({ who: w.id })}>{w.name}</button>{/each}</div></div>
  <label class="chk"><input type="checkbox" checked={!!z.pair} disabled={!passage.to} onchange={(e) => save({ back: ticked(e) })} />Обратно: сделать парный переход</label>
{:else if event}
  <div class="fld"><span class="lab">Когда</span>
    <div class="seg">{#each WHEN as w (w.id)}<button class="b sm" class:on={event.when === w.id} aria-pressed={event.when === w.id} onclick={() => setEvent({ when: w.id })}>{w.name}</button>{/each}</div></div>
  <label class="fld"><span class="lab">Кто</span>
    <select class="f" value={event.whom} onchange={(e) => setEvent({ whom: val(e) as ZoneWhom })}>
      {#each WHOM as w (w.id)}<option value={w.id}>{w.name}</option>{/each}
    </select></label>
  <div class="fld"><span class="lab">Сколько раз</span>
    <div class="seg">
      <button class="b sm" class:on={event.once} aria-pressed={event.once} onclick={() => setEvent({ once: true })}>Один раз</button>
      <button class="b sm" class:on={!event.once} aria-pressed={!event.once} onclick={() => setEvent({ once: false })}>Каждый раз</button>
    </div></div>
  {#if event.once && z.spent}
    <div class="row spent"><span>Уже сработала.</span><button class="b sm" onclick={() => save({})}>Взвести снова</button></div>
  {/if}

  <div class="ph left">Что происходит</div>
  {#each event.acts as a, i (i)}
    <div class="act">
      <div class="top"><span class="tag">{label(a)}</span>
        <button class="b sm ghost" title="Убрать действие" aria-label="Убрать действие «{label(a)}»" onclick={() => setEvent({ acts: event.acts.filter((_, j) => j !== i) })}><Icon name="close" size={12} /></button></div>
      {#if a.kind === 'text'}
        <textarea class="f" rows="2" maxlength="1000" aria-label="Текст" value={a.text} onchange={(e) => val(e).trim() && setAct(i, { ...a, text: val(e) })}></textarea>
        <label class="line"><span class="lab">Кому</span>
          <select class="f" value={a.to} onchange={(e) => setAct(i, { ...a, to: val(e) as ZoneReader })}>
            {#each READERS as r (r.id)}<option value={r.id}>{r.name}</option>{/each}
          </select></label>
      {:else if a.kind === 'sound'}
        <select class="f" aria-label="Звук" value={a.asset.startsWith(AMBIENT_PREFIX) ? a.asset.slice(AMBIENT_PREFIX.length) : 'own'} onchange={(e) => sound(i, a, e)}>
          {#if !a.asset.startsWith(AMBIENT_PREFIX)}<option value="own">{a.name}</option>{/if}
          {#each ambientTracks as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
          <option value="media">Из медиатеки…</option>
        </select>
        <label class="line"><span class="lab">Громкость</span>
          <input type="range" min="0" max="100" step="5" value={a.volume} onchange={(e) => setAct(i, { ...a, volume: Number(val(e)) })} /><span class="dim">{a.volume}%</span></label>
      {:else if a.kind === 'light' || a.kind === 'door'}
        {@const list = targets(a.kind)}
        <select class="f" aria-label="Что сделать" value={a.set} onchange={(e) => setAct(i, { ...a, set: val(e) as LinkAction })}>
          {#each SWITCH as s (s.id)}<option value={s.id}>{a.kind === 'door' ? s.door : s.light}</option>{/each}
        </select>
        {#each list as t (t.id)}
          <label class="chk"><input type="checkbox" checked={a.ids.includes(t.id)}
            onchange={(e) => setAct(i, { ...a, ids: ticked(e) ? [...a.ids, t.id] : a.ids.filter((x) => x !== t.id) })} />{t.name}</label>
        {:else}<p class="hint">{a.kind === 'door' ? 'На сцене нет дверей.' : 'На сцене нет источников света.'}</p>{/each}
      {:else if rule}{@render rule(a.rule, (next) => setAct(i, { kind: 'rule', rule: next }))}{/if}
    </div>
  {:else}
    {#if fresh === null}<p class="hint">Пока ничего. Действия идут по порядку, их можно добавить несколько.</p>{/if}
  {/each}
  {#if fresh !== null}
    <div class="act"><div class="top"><span class="tag">Текст</span></div>
      <textarea class="f" rows="2" maxlength="1000" use:focusNow placeholder="По стенам бежит шёпот…" aria-label="Новый текст" onblur={addText}></textarea></div>
  {/if}
  <div class="row">
    <select class="f" aria-label="Действие" bind:value={adding}>
      <option value="text">Текст</option><option value="sound">Звук</option><option value="light">Свет</option><option value="door">Дверь</option>
      {#each rules as r (r.id)}<option value={r.id}>{r.name}</option>{/each}
    </select>
    <button class="b" onclick={add}>Добавить</button>
  </div>
  <p class="hint">Проверка и урон останавливают токен на краю зоны.</p>
{/if}

<div class="two">
  <label><span class="lab">Ширина, клеток</span><input class="f" type="number" min="1" max="100" value={z.w} onchange={(e) => size(e, 'w')} /></label>
  <label><span class="lab">Высота, клеток</span><input class="f" type="number" min="1" max="100" value={z.h} onchange={(e) => size(e, 'h')} /></label>
</div>
<label class="chk"><input type="checkbox" checked={z.hidden} onchange={(e) => save({ hidden: ticked(e) })} />{passage ? 'Скрыт от игроков' : 'Скрыта от игроков'}</label>
<label class="chk"><input type="checkbox" checked={!z.off} onchange={(e) => save({ off: !ticked(e) })} />{passage ? 'Включён' : 'Включена'}</label>

<button class="b primary wide" onclick={() => link.send({ type: 'checkZone', id: z.id })}><Icon name="check" size={15} />Проверить</button>
{#if check}
  <div class="report" role="status">
    {#each check.lines as line, i (i)}<p>{line}</p>{/each}
    {#each check.broken as line, i (i)}<p class="bad">{line}</p>{/each}
  </div>
{/if}
<button class="b ember wide" onclick={() => link.send({ type: 'deleteZone', id: z.id })}><Icon name="trash" size={15} />Удалить</button>

<style>
  .head { display: flex; align-items: center; gap: 8px; margin-bottom: 12px; color: var(--accent); font: 19px var(--serif); }
  .head b { font-weight: normal; color: var(--text); flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .tag { font: 12px var(--sans); color: var(--accent); border: 1px solid var(--seam2); border-radius: 3px; padding: 1px 7px; }
  .ph { padding: 12px 0 6px; }
  .fld { display: block; margin-top: 8px; }
  .row { display: flex; align-items: center; gap: 8px; margin-top: 4px; }
  .row .f { flex: 1; min-width: 0; }
  .seg { display: flex; flex-wrap: wrap; gap: 6px; }
  .seg .b { flex: 1 0 auto; }
  .chk { display: flex; align-items: center; gap: 8px; padding: 6px 0 3px; cursor: pointer; }
  .chk input { accent-color: var(--accent); width: 15px; height: 15px; }
  .hint { margin: 6px 0; }
  .wide { width: 100%; margin-top: 10px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-top: 8px; }
  .act { border: 1px solid var(--seam2); border-radius: 4px; padding: 6px 8px; margin-bottom: 6px; }
  .top { display: flex; justify-content: space-between; align-items: center; margin-bottom: 6px; }
  .line { display: flex; align-items: center; gap: 8px; margin-top: 6px; }
  .line .lab { margin: 0; }
  .line .f, .line input { flex: 1; min-width: 0; accent-color: var(--accent); }
  .spent { color: var(--dim); }
  .report { margin-top: 8px; padding: 6px 8px; border-left: 2px solid var(--accent); font-size: 13px; }
  .report p { margin: 3px 0; }
  .report .bad { color: #e08a72; }
</style>
