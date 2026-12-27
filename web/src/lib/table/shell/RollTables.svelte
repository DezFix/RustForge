<!-- Таблицы случайных результатов (вкладка мастера): каталог с папками,
     правка (формула и строки «от–до: текст»), бросок в чат открыто или тайно.
     Бросает сервер; встречи карты мира используют эти же таблицы. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { RollTable } from '../../protocol/RollTable'
  import type { TableRow } from '../../protocol/TableRow'
  import type { TableLink, TableState } from '../state.svelte'
  import Catalog from './Catalog.svelte'
  import type { CatalogEntry } from './catalog'

  let { table, link }: { table: TableState; link: TableLink } = $props()

  type Entry = CatalogEntry & { t: RollTable }
  const entries = $derived<Entry[]>(table.rollTables.map((t) => ({
    id: t.id, name: t.name, sub: `${t.formula} · строк: ${t.rows.length}`, folder: t.folder ?? null, t,
  })))

  /** Правка: id (`null` — новая), название, формула, строки текстом. */
  let edit = $state<{ id: string | null; name: string; formula: string; text: string } | null>(null)
  let error = $state('')

  const toText = (rows: TableRow[]) => rows.map((r) => `${r.from === r.to ? r.from : `${r.from}-${r.to}`}: ${r.text}`).join('\n')

  /** «1-2: Туман», «3: Лягушки»; строки без числа нумеруются подряд. */
  function parse(text: string): TableRow[] | string {
    const rows: TableRow[] = []
    let next = 1
    for (const raw of text.split('\n')) {
      const line = raw.trim()
      if (!line) continue
      const m = /^(\d+)\s*(?:[-–—]\s*(\d+))?\s*[:.)]\s*(.+)$/.exec(line)
      if (m) {
        const from = Number(m[1])
        const to = m[2] ? Number(m[2]) : from
        rows.push({ from, to, text: m[3].trim() })
        next = to + 1
      } else {
        rows.push({ from: next, to: next, text: line })
        next++
      }
    }
    return rows.length ? rows : 'Добавьте хотя бы одну строку.'
  }

  function start(t?: RollTable) {
    error = ''
    edit = t ? { id: t.id, name: t.name, formula: t.formula, text: toText(t.rows) }
      : { id: null, name: '', formula: '1d6', text: 'Туман стелется над водой\nКвакают лягушки\nСледы на тропе\nСтарый идол\nКрик выпи\nЗасада!' }
  }

  function save() {
    if (!edit) return
    const rows = parse(edit.text)
    if (typeof rows === 'string') return void (error = rows)
    if (!edit.name.trim()) return void (error = 'Назовите таблицу.')
    link.send({ type: 'saveRollTable', id: edit.id, table: { name: edit.name, formula: edit.formula, rows } })
    edit = null
  }

  const roll = (t: RollTable, secret: boolean) =>
    link.send({ type: 'rollOnTable', id: t.id, audience: secret ? { kind: 'master' } : { kind: 'public' } })
</script>

{#if edit}
  <div class="ed">
    <label>Название<input class="f" bind:value={edit.name} maxlength="80" placeholder="Встречи на болотах" /></label>
    <label>Бросок<input class="f" bind:value={edit.formula} maxlength="40" placeholder="1d8" /></label>
    <label>Строки: «1-2: текст» или просто текст по одной строке
      <textarea class="f" rows="10" bind:value={edit.text}></textarea>
    </label>
    {#if error}<p class="err">{error}</p>{/if}
    <div class="row">
      {#if edit.id}<button class="b sm ghost" onclick={() => { link.send({ type: 'deleteRollTable', id: edit!.id! }); edit = null }}><Icon name="trash" size={13} />Удалить</button>{/if}
      <span class="sp"></span>
      <button class="b sm" onclick={() => (edit = null)}>Отмена</button>
      <button class="b sm primary" onclick={save}>Сохранить</button>
    </div>
  </div>
{:else}
  <Catalog {entries} label="Поиск таблицы" filing empty="Таблиц пока нет. Создайте первую."
    onFile={(id, folder) => link.send({ type: 'setFolder', catalog: 'rollTables', id, folder })}
    onOpen={(e) => roll(e.t, false)}>
    {#snippet tools()}<button class="b sm" onclick={() => start()}>+ Таблица</button>{/snippet}
    {#snippet row(e)}
      <span class="av">{e.t.formula.replace(/^1d/, 'к')}</span>
      <span class="nm"><span translate="no">{e.name}</span><small>{e.sub} · щелчок — бросить</small></span>
      <span class="acts">
        <span role="button" tabindex="0" class="mini" title="Бросить тайно, только себе" onclick={(ev) => { ev.stopPropagation(); roll(e.t, true) }} onkeydown={(ev) => ev.key === 'Enter' && roll(e.t, true)}><Icon name="eyeoff" size={13} /></span>
        <span role="button" tabindex="0" class="mini" title="Править таблицу" onclick={(ev) => { ev.stopPropagation(); start(e.t) }} onkeydown={(ev) => ev.key === 'Enter' && start(e.t)}><Icon name="edit" size={13} /></span>
      </span>
    {/snippet}
  </Catalog>
  <p class="hint">Щелчок по таблице — бросок в чат для всех. Регион карты мира может бросать таблицу на встречах.</p>
{/if}

<style>
  .ed { display: flex; flex-direction: column; gap: 8px; padding: 8px 10px; overflow: auto; }
  label { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--dim); }
  textarea { resize: vertical; font: 13px/1.45 var(--mono, monospace); }
  .row { display: flex; gap: 6px; align-items: center; }
  .sp { flex: 1; }
  .err { color: #ff8a7a; font-size: 12.5px; margin: 0; }
  .av { width: 32px; height: 32px; border-radius: 4px; border: 1px solid var(--line); background: #333; display: grid; place-items: center; flex: none; color: var(--brass); font-size: 12px; font-weight: 700; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .nm small { display: block; color: var(--dim); font-size: 11.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .acts { display: flex; gap: 2px; }
  .mini { display: grid; place-items: center; width: 24px; height: 24px; border-radius: 3px; color: var(--dim); }
  .mini:hover { color: var(--text); background: #ffffff14; }
  .hint { color: var(--dim); font-size: 12px; margin: 0; padding: 0 10px 8px; }
</style>
