<!-- Слои сцены: видимость (глаз) и блокировка (замок) в редакторе мастера. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { LayerState } from '../protocol/LayerState'
  import type { Layers } from '../protocol/Layers'
  import type { TableLink, TableState } from './state.svelte'

  let { table, link, onChange }: { table: TableState; link: TableLink; onChange: () => void } = $props()

  const ROWS: { key: keyof Layers; name: string; count: () => number | null }[] = [
    { key: 'notes', name: 'Заметки мастера', count: () => table.notes.length },
    { key: 'tokens', name: 'Токены', count: () => table.tokens.length },
    { key: 'walls', name: 'Стены и двери', count: () => table.walls.length },
    { key: 'lights', name: 'Свет', count: () => table.lights.length },
    { key: 'objects', name: 'Объекты', count: () => table.objects.length },
    { key: 'background', name: 'Фон — карта', count: () => null },
  ]

  function set(key: keyof Layers, patch: Partial<LayerState>) {
    const s = table.scene
    if (!s) return
    const layers: Layers = { ...s.layers, [key]: { ...s.layers[key], ...patch } }
    s.layers = layers // сразу на экране; сервер подтвердит
    link.send({ type: 'setLayers', sceneId: s.id, layers })
    onChange()
  }
</script>

<div class="ph">Слои</div>
<div class="list">
  {#each ROWS as r (r.key)}
    {@const st = table.scene?.layers[r.key]}
    <div class="li" class:off={!st?.visible}>
      <button class="ic" class:on={st?.visible} onclick={() => set(r.key, { visible: !st?.visible })} title={st?.visible ? 'Скрыть слой' : 'Показать слой'}>
        <Icon name={st?.visible ? 'eye' : 'eyeoff'} size={16} />
      </button>
      <span class="nm">{r.name}</span>
      {#if r.count() !== null}<span class="c">{r.count()}</span>{/if}
      <button class="ic" class:on={st?.locked} onclick={() => set(r.key, { locked: !st?.locked })} title={st?.locked ? 'Разблокировать' : 'Заблокировать'}>
        <Icon name="lock" size={15} />
      </button>
    </div>
  {/each}
</div>

<style>
  .list { padding: 2px 10px 6px; }
  .li { display: flex; align-items: center; gap: 8px; padding: 5px 6px; border-radius: 3px; }
  .li.off .nm { color: var(--dim); text-decoration: line-through; }
  .nm { flex: 1; }
  .c { color: var(--dim); font-size: 11.5px; }
  .ic { background: none; border: 0; padding: 2px; color: var(--dim); cursor: pointer; display: grid; place-items: center; }
  .ic.on { color: var(--accent); }
  .ic:hover { color: var(--text); }
</style>
