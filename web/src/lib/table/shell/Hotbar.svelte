<!-- Хотбар внизу: 10 ячеек на страницу, 5 страниц. Действие перетаскивают с листа
     или из окна «Действия»; клавиши 1–0 — ячейки текущей страницы.
     Содержимое запоминается для каждого пользователя у него в браузере. -->
<script lang="ts">
  import Icon, { type IconName } from '../../ui/Icon.svelte'
  import type { TableState } from '../state.svelte'
  import { ACTION_MIME, slotAction, type HotSlot, type Play } from './play.svelte'
  import { ACTOR_MIME, ITEM_MIME } from './catalog'

  let { table, play, onSheet, onArticle }: {
    table: TableState
    play: Play
    /** Ячейка персонажа из каталога открывает его лист. */
    onSheet: (hero: string) => void
    /** Ячейка предмета из каталога открывает его статью. */
    onArticle: (id: string) => void
  } = $props()

  const MIMES = [ACTION_MIME, ACTOR_MIME, ITEM_MIME]
  const accepts = (e: DragEvent) => MIMES.some((m) => e.dataTransfer?.types.includes(m))

  const PAGES = 5
  const SIZE = 10
  let page = $state(0)
  let slots = $state<(HotSlot | null)[]>(Array(PAGES * SIZE).fill(null))
  let key = ''
  let over = $state(-1)

  // Свои ячейки у каждого пользователя.
  $effect(() => {
    const id = table.me?.id
    const k = id ? `rustforge.hotbar.${id}` : ''
    if (k === key) return
    key = k
    let saved: (HotSlot | null)[] = []
    try {
      saved = k ? JSON.parse(localStorage.getItem(k) ?? '[]') : []
    } catch {
      saved = []
    }
    slots = Array.from({ length: PAGES * SIZE }, (_, i) => saved[i] ?? null)
    page = Number(localStorage.getItem(`${k}.page`) ?? 0) || 0
  })

  function save() {
    if (!key) return
    try {
      localStorage.setItem(key, JSON.stringify(slots))
      localStorage.setItem(`${key}.page`, String(page))
    } catch {
      // Хранилище недоступно — хотбар проживёт до перезагрузки.
    }
  }

  const visible = $derived(slots.slice(page * SIZE, page * SIZE + SIZE))

  /** Действие системы за ячейкой (с доступностью от сервера). */
  const actionOf = (s: HotSlot) => play.acts(s.hero).find((a) => a.id === slotAction(s))

  function icon(s: HotSlot): IconName {
    const a = actionOf(s)
    if (s.kind === 'sheet') return 'users'
    if (s.kind === 'article') return 'bag'
    if (a) return a.group === 'attack' ? (a.ranged ? 'bow' : 'sword') : a.group === 'spell' ? 'sparkle' : 'bag'
    return s.kind === 'roll' ? 'dice' : 'sword'
  }

  /** Почему ячейка сейчас не сработает. */
  const blocked = (s: HotSlot) => (s.kind === 'roll' || s.kind === 'sheet' || s.kind === 'article' ? undefined : actionOf(s)?.unavailable ?? (actionOf(s) ? undefined : 'Действия больше нет'))

  /** Ячейка, герой которой исчез, ещё видна, но тусклая. */
  const alive = (s: HotSlot) => s.kind === 'article' || !!table.character(s.hero) || (s.kind === 'sheet' && table.heroes.some((h) => h.id === s.hero))

  function fire(i: number) {
    const s = slots[page * SIZE + i]
    if (!s) return
    if (s.kind === 'sheet') return onSheet(s.hero)
    if (s.kind === 'article') return onArticle(s.article)
    play.run(s)
  }

  function drop(e: DragEvent, i: number) {
    over = -1
    const raw = e.dataTransfer?.getData(ACTION_MIME)
    const actor = e.dataTransfer?.getData(ACTOR_MIME)
    const item = e.dataTransfer?.getData(ITEM_MIME)
    if (!raw && !actor && !item) return
    e.preventDefault()
    try {
      const slot: HotSlot = raw ? JSON.parse(raw) as HotSlot
        : actor ? { kind: 'sheet', hero: actor, name: table.heroes.find((h) => h.id === actor)?.name ?? 'Лист' }
        : { kind: 'article', hero: '', article: item!, name: table.wikiCatalog?.find((a) => a.id === item)?.title ?? 'Предмет' }
      if (!slot?.kind || (!slot.hero && slot.kind !== 'article')) return
      const from = e.dataTransfer?.getData('text/x-hotbar-from')
      const at = page * SIZE + i
      if (from) slots[Number(from)] = slots[at]
      slots[at] = slot
      save()
    } catch {
      // Чужие данные — не наш формат.
    }
  }

  function clear(i: number) {
    slots[page * SIZE + i] = null
    save()
  }

  function turn(d: number) {
    page = (page + d + PAGES) % PAGES
    save()
  }

  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement
    if (el.closest('input, textarea, select, [contenteditable]')) return
    if (e.ctrlKey || e.metaKey || e.altKey) return
    const m = /^Digit(\d)$/.exec(e.code)
    if (!m) return
    const n = Number(m[1])
    const i = n === 0 ? 9 : n - 1
    if (e.shiftKey) {
      // Shift+цифра — страница.
      if (i < PAGES) {
        page = i
        save()
      }
      return
    }
    if (!slots[page * SIZE + i]) return
    e.preventDefault()
    fire(i)
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="hotbar" role="toolbar" aria-label="Хотбар">
  {#each visible as s, i (i)}
    {@const at = page * SIZE + i}
    <button class="slot" class:empty={!s} class:dead={s && (!alive(s) || !!blocked(s))} class:over={over === i}
      title={s ? `${s.name} (${i === 9 ? 0 : i + 1})${blocked(s) ? ` · ${blocked(s)}` : ''} · правый щелчок — убрать` : 'Перетащите сюда действие с листа, героя или предмет из каталога'}
      draggable={!!s}
      ondragstart={(e) => { if (s) { e.dataTransfer?.setData(ACTION_MIME, JSON.stringify(s)); e.dataTransfer?.setData('text/x-hotbar-from', String(at)) } }}
      ondragover={(e) => { if (accepts(e)) { e.preventDefault(); over = i } }}
      ondragleave={() => (over = -1)}
      ondrop={(e) => drop(e, i)}
      oncontextmenu={(e) => { e.preventDefault(); if (s) clear(i) }}
      onclick={() => fire(i)}>
      <span class="k">{i === 9 ? 0 : i + 1}</span>
      {#if s}
        <Icon name={icon(s)} size={18} />
        <span class="nm">{s.name}</span>
      {/if}
    </button>
  {/each}
  <div class="page">
    <button onclick={() => turn(-1)} aria-label="Предыдущая страница" title="Предыдущая страница"><Icon name="chev" size={12} /></button>
    <b>{page + 1}</b>
    <button onclick={() => turn(1)} aria-label="Следующая страница" title="Следующая страница" class="down"><Icon name="chev" size={12} /></button>
  </div>
</div>

<style>
  .hotbar { display: flex; gap: 3px; align-items: stretch; pointer-events: auto; }
  .slot {
    width: 52px; height: 52px; position: relative; background: var(--panel); border: 1px solid var(--line); border-radius: 5px;
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; padding: 2px; color: var(--text);
    font-size: 10px; line-height: 1.05; text-align: center; overflow: hidden; cursor: pointer;
  }
  .slot:hover, .slot.over { border-color: var(--accent); }
  .slot :global(svg) { color: var(--brass); }
  .slot.empty { opacity: .55; }
  .slot.dead { opacity: .35; }
  .slot .k { position: absolute; left: 3px; top: 1px; font-size: 10px; color: var(--dim); }
  .nm { max-width: 48px; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .page { display: flex; flex-direction: column; justify-content: center; align-items: center; background: var(--panel); border: 1px solid var(--line); border-radius: 5px; padding: 0 3px; font-size: 12px; }
  .page button { background: none; border: 0; color: var(--dim); padding: 1px; cursor: pointer; transform: rotate(180deg); }
  .page button.down { transform: none; }
  .page button:hover { color: #fff; }
  @media (max-width: 900px) { .slot { width: 42px; height: 42px; } .nm { display: none; } }
</style>
