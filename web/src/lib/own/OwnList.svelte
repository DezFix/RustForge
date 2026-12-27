<!-- Окно «Своё содержимое»: подклассы, виды, предыстории и черты мастера
     (макет: docs/mockup/own-content.html, блок 3). -->
<script lang="ts">
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import type { OwnContent } from '../protocol/dnd5e/OwnContent'
  import type { OwnKind } from '../protocol/dnd5e/OwnKind'
  import { confirmAction } from '../ui/ask.svelte'
  import Icon from '../ui/Icon.svelte'
  import { KINDS, usersOf } from './own.svelte'

  let { table, link, onEdit }: {
    table: TableState
    link: TableLink
    onEdit: (id: string, kind: OwnKind, name: string) => void
  } = $props()

  let choosing = $state(false)
  const list = $derived([...table.own].sort((a, b) => a.name.localeCompare(b.name, 'ru')))
  const OF: Record<string, string> = { barbarian: 'варвара', bard: 'барда', cleric: 'жреца', druid: 'друида', fighter: 'воина', monk: 'монаха', paladin: 'паладина', ranger: 'следопыта', rogue: 'плута', sorcerer: 'чародея', warlock: 'колдуна', wizard: 'волшебника' }
  const kindName = (c: OwnContent) =>
    c.kind === 'subclass' ? `подкласс ${OF[c.class] ?? c.class}` : KINDS.find(([k]) => k === c.kind)?.[1].toLowerCase()
  const users = (c: OwnContent) => usersOf(c.id, table.characters).map((h) => h.sheet.name || h.name)

  async function remove(c: OwnContent) {
    const by = users(c)
    if (by.length) return table.flash(`«${c.name}» используют: ${by.join(', ')}. Сначала смените это у героев.`)
    if (await confirmAction(`Удалить «${c.name}»? Вернуть запись будет нельзя.`)) link.send({ type: 'deleteOwn', id: c.id })
  }
</script>

<div class="pad">
  <div class="top">
    {#if choosing}
      {#each KINDS as [k, name] (k)}
        <button class="b sm" onclick={() => { choosing = false; onEdit(`own-${newId()}`, k, name) }}>{name}</button>
      {/each}
      <button class="b sm ghost" onclick={() => (choosing = false)}>Отмена</button>
    {:else}
      <span class="hint">Готовое игроки видят с меткой «мир», черновики — только вы.</span>
      <button class="b sm primary" onclick={() => (choosing = true)}>+ Новый…</button>
    {/if}
  </div>
  {#each list as c (c.id)}
    {@const by = users(c)}
    <div class="it">
      <span class="av">{(c.name.trim()[0] ?? '?').toUpperCase()}</span>
      <div class="m">{c.name}<small>{kindName(c)}{by.length ? ` · используют: ${by.join(', ')}` : ''}</small></div>
      <span class="tag" class:ok={c.open}>{c.open ? 'открыто игрокам' : 'черновик'}</span>
      <button class="b sm" onclick={() => onEdit(c.id, c.kind, c.name)}>Править</button>
      <button class="b sm sq ghost" aria-label="Удалить «{c.name}»" title="Удалить" onclick={() => remove(c)}><Icon name="trash" size={14} /></button>
    </div>
  {:else}
    <p class="none">Здесь появятся ваши подклассы, виды, предыстории и черты.</p>
  {/each}
</div>

<style>
  .pad { padding: 8px 12px 12px; }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding-bottom: 6px; }
  .top .hint { flex: 1; margin: 0; }
  .it { display: flex; align-items: center; gap: 8px; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .it:last-child { border: 0; }
  .m { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .m small { display: block; color: var(--muted); font-size: 12px; }
  .av { width: 28px; height: 28px; flex: none; display: grid; place-items: center; border: 1px solid var(--line); border-radius: 4px; color: var(--brass-hi); background: #0005; }
  .none { color: var(--dim); text-align: center; margin: 24px 10px; }
</style>
