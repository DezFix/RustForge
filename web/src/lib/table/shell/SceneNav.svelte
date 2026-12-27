<!-- Вкладки сцен сверху слева. Мастер: щелчок — смотреть сцену у себя,
     «у игроков» — где сейчас игроки, кнопка с маяком — перевести игроков сюда.
     Игрок видит только сцену, на которой он сейчас. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { TableLink, TableState } from '../state.svelte'
  import { movePlayers } from '../battle'

  let { table, link, onView }: { table: TableState; link: TableLink; onView?: (sceneId: string) => void } = $props()

  let collapsed = $state(false)
  const lib = $derived(table.library)
  const isMaster = $derived(!!onView && (table.me?.isMaster ?? false))
  /** Сцены кампании текущей сцены; карты мира — в конце. */
  const scenes = $derived.by(() => {
    if (!lib || !isMaster) return []
    const campaign = table.scene?.campaignId
    const list = lib.scenes.filter((s) => !campaign || s.campaignId === campaign)
    return [...list.filter((s) => s.mapKind !== 'world'), ...list.filter((s) => s.mapKind === 'world')]
  })
  const canReturn = $derived(table.library?.campaigns.some((c) => c.detour?.tactical === table.scene?.id) ?? false)
</script>

<nav class="nav" aria-label="Сцены">
  <button class="toggle" onclick={() => (collapsed = !collapsed)} title={collapsed ? 'Показать сцены' : 'Свернуть'} aria-label={collapsed ? 'Показать сцены' : 'Свернуть'}>
    <Icon name={collapsed ? 'chevr' : 'chev'} size={14} />
  </button>
  {#if !collapsed}
    {#if isMaster}
      {#each scenes as s (s.id)}
        {@const active = s.id === lib?.activeSceneId}
        <span class="scene" class:active class:view={s.id === table.scene?.id}>
          <button class="nm" onclick={() => onView?.(s.id)} title="Смотреть у себя">
            {#if s.mapKind === 'world'}<Icon name="map" size={13} />{/if}<span translate="no">{s.name}</span>
            {#if active}<small>игроки здесь</small>{/if}
          </button>
          {#if !active && s.id === table.scene?.id}
            <button class="go" onclick={() => movePlayers(table, link, s.id)} title="Перевести игроков на эту сцену" aria-label="Перевести игроков на эту сцену"><Icon name="broadcast" size={13} /></button>
          {/if}
        </span>
      {/each}
    {:else}
      <span class="scene active view"><span class="nm">{table.scene?.name ?? '…'}</span></span>
    {/if}
    {#if canReturn && table.scene && (isMaster || table.me?.isMaster)}
      <button class="scene ret" disabled={table.inCombat || !table.isActiveScene}
        onclick={() => table.scene && link.send({ type: 'travel', action: { kind: 'return', scene: table.scene.id } })}><Icon name="map" size={13} />На карту мира</button>
    {/if}
  {/if}
</nav>

<style>
  .nav { display: flex; gap: 4px; flex-wrap: wrap; align-items: stretch; pointer-events: auto; max-width: 100%; max-height: 96px; overflow-y: auto; }
  .toggle { width: 28px; background: var(--panel); border: 1px solid var(--line); border-radius: 5px; color: var(--dim); display: grid; place-items: center; cursor: pointer; }
  .scene { display: inline-flex; align-items: center; background: var(--panel); border: 1px solid var(--line); border-radius: 5px; white-space: nowrap; }
  .scene.active { border-color: var(--accent); }
  .scene.view { box-shadow: 0 0 0 1px var(--brass) inset; }
  .scene .nm, .scene.ret { display: inline-flex; gap: 5px; align-items: center; padding: 4px 12px; background: none; border: 0; color: var(--text); cursor: pointer; font: 14px var(--sans); }
  .scene.ret { padding: 4px 10px; }
  .scene small { color: var(--dim); margin-left: 4px; font-size: 11.5px; }
  .go { background: none; border: 0; border-left: 1px solid var(--line); color: var(--accent); padding: 0 7px; align-self: stretch; cursor: pointer; }
</style>
