<!-- «Управление модулями» (макет foundry.html): галочки включают плагины в этом
     мире, «Сохранить» отправляет список. Несовместимый с системой мира плагин
     включить нельзя; без включённой зависимости — тоже (сервер проверит). -->
<script lang="ts">
  import type { Permission } from '../../protocol/Permission'
  import type { PluginInfo } from '../../protocol/PluginInfo'
  import type { TableLink, TableState } from '../state.svelte'

  let { table, link, onClose, onInstall }: {
    table: TableState; link: TableLink; onClose: () => void
    /** Открыть главную, вкладку «Модули» (установка). */
    onInstall?: () => void
  } = $props()

  const PERM: Record<Permission, string> = { board: 'доска', sound: 'звук', scenes: 'сцены', chat: 'чат', rules: 'правила' }

  let filter = $state('')
  let onlyOn = $state(false)
  let chosen = $state<Set<string>>(new Set())
  let base = ''
  // Начальный выбор — включённые в мире; обновляется, если список пришёл заново.
  $effect(() => {
    const now = table.plugins.filter((p) => p.enabled).map((p) => p.id).sort().join(',')
    if (now !== base) {
      base = now
      chosen = new Set(now ? now.split(',') : [])
    }
  })

  const system = $derived(table.gameSystem?.id ?? '')
  const fits = (p: PluginInfo) => !p.systems.length || p.systems.includes(system)
  const list = $derived(table.plugins.filter((p) =>
    (!onlyOn || chosen.has(p.id)) && (!filter.trim() || `${p.title} ${p.description}`.toLowerCase().includes(filter.trim().toLowerCase()))))
  const title = (id: string) => table.plugins.find((p) => p.id === id)?.title ?? id
  const missing = (p: PluginInfo) => p.requires.filter((r) => !chosen.has(r))
  const changed = $derived([...chosen].sort().join(',') !== base)

  function toggle(p: PluginInfo, on: boolean) {
    const next = new Set(chosen)
    if (on) next.add(p.id)
    else next.delete(p.id)
    chosen = next
  }

  function save() {
    link.send({ type: 'plugin', action: { kind: 'setEnabled', enabled: [...chosen] } })
    onClose()
  }
</script>

<div class="wrap">
  <div class="search">
    <input class="f" placeholder="Фильтр модулей…" bind:value={filter} />
    <button class="b sm" class:on={!onlyOn} onclick={() => (onlyOn = false)}>Все</button>
    <button class="b sm" class:on={onlyOn} onclick={() => (onlyOn = true)}>Включённые</button>
    {#if onInstall}<button class="b sm" onclick={onInstall}>Установить…</button>{/if}
  </div>
  <div class="modlist">
    {#each list as p (p.id)}
      {@const ok = fits(p)}
      {@const need = missing(p)}
      <label class="mod" class:off={!ok}>
        <input type="checkbox" checked={chosen.has(p.id)} disabled={!ok && !chosen.has(p.id)} onchange={(e) => toggle(p, e.currentTarget.checked)} />
        <div class="t">
          <b>{p.title}</b> <span class="badge">{p.version}</span>
          {#if p.description}<p>{p.description}</p>{/if}
          <div class="tags">
            {#if p.systems.length}<span class="badge sys">только {p.systems.join(', ')}</span>{:else}<span class="badge">любая система</span>{/if}
            {#if p.permissions.length}<span class="badge">права: {p.permissions.map((x) => PERM[x]).join(', ')}</span>{/if}
            {#if !ok}<span class="badge warn">не подходит к системе этого мира</span>
            {:else if need.length && chosen.has(p.id)}<span class="badge warn">требует: {need.map(title).join(', ')}</span>
            {:else if p.problem && p.enabled}<span class="badge warn">{p.problem}</span>{/if}
          </div>
        </div>
      </label>
    {:else}
      <p class="none">{table.plugins.length ? 'Ничего не найдено.' : 'Модули не установлены. Их ставят на главной, во вкладке «Модули».'}</p>
    {/each}
  </div>
  <div class="foot">
    <span>Модули мастера не видят скрытое игроков. Ошибка модуля не роняет стол.</span>
    <button class="b" onclick={onClose}>Отмена</button>
    <button class="b primary" onclick={save} disabled={!changed}>Сохранить</button>
  </div>
</div>

<style>
  .wrap { display: flex; flex-direction: column; height: 100%; }
  .search { display: flex; gap: 4px; padding: 6px 8px; border-bottom: 1px solid var(--line); }
  .search .f { flex: 1; min-width: 0; }
  .search .on { border-color: var(--accent); }
  .modlist { flex: 1; overflow: auto; }
  .mod { display: flex; gap: 10px; padding: 8px 10px; border-bottom: 1px solid var(--line); cursor: pointer; align-items: flex-start; }
  .mod.off { opacity: .6; cursor: default; }
  .mod input { margin-top: 3px; }
  .t { flex: 1; min-width: 0; }
  .t p { margin: 2px 0 4px; color: var(--dim); font-size: 12.5px; }
  .tags { display: flex; flex-wrap: wrap; gap: 4px; }
  .badge { font-size: 11px; padding: 1px 6px; border-radius: 9px; border: 1px solid var(--line); color: var(--dim); }
  .badge.sys { color: #9fc3ff; border-color: #4a6a9a; }
  .badge.warn { color: #e9a23b; border-color: #8a5a1b; }
  .none { color: var(--dim); margin: 16px; text-align: center; }
  .foot { display: flex; gap: 6px; align-items: center; padding: 8px 10px; border-top: 1px solid var(--line); }
  .foot span { flex: 1; color: var(--dim); font-size: 12px; }
</style>
