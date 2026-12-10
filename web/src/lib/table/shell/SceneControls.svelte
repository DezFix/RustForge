<!-- Инструменты сцены слева (как в Foundry): колонка слоёв и колонка инструментов
     выбранного слоя. Игрок видит только свои слои: токены, шаблоны, рисунки. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import { LAYERS, type LayerDef, type TableUi, type ToolDef } from '../ui.svelte'

  let {
    ui,
    isMaster,
    onAction,
    onArea,
    extra,
  }: {
    ui: TableUi
    isMaster: boolean
    /** Кнопка-действие слоя (открыть окно, очистить и т. п.). */
    onAction: (action: string) => void
    /** Выбран шаблон области. */
    onArea: (tool: ToolDef) => void
    /** Тонкие настройки инструмента (кисть тумана, размер шаблона). */
    extra?: import('svelte').Snippet
  } = $props()

  const layers = $derived(LAYERS.filter((l) => isMaster || l.player))
  const tools = $derived(ui.layerDef.tools.filter((t) => isMaster || !t.master))

  function pick(t: ToolDef) {
    if (t.action) return onAction(t.action)
    ui.setTool(t.id)
    if (t.area) onArea(t)
  }

  const tip = (l: LayerDef | ToolDef) => ('key' in l && l.key ? `${l.title} (${l.key})` : l.title)
</script>

<div class="controls">
  <div class="col" role="toolbar" aria-label="Слои">
    {#each layers as l (l.id)}
      <button class="ctl" class:on={ui.layer === l.id} class:edit={l.edit} data-tip={l.title} aria-label={l.title} onclick={() => ui.setLayer(l.id)}>
        <Icon name={l.icon} size={20} />
      </button>
    {/each}
  </div>
  <div class="col" role="toolbar" aria-label="Инструменты: {ui.layerDef.title}">
    {#each tools as t (t.id)}
      <button class="ctl" class:on={!t.action && ui.toolId === t.id} class:act={!!t.action} data-tip={tip(t)} aria-label={t.title} onclick={() => pick(t)}>
        <Icon name={t.icon} size={20} />
        {#if t.key}<span class="k">{t.key}</span>{/if}
      </button>
    {/each}
  </div>
</div>
{#if extra}<div class="extras">{@render extra()}</div>{/if}

<style>
  .controls { display: flex; gap: 4px; align-items: flex-start; pointer-events: auto; }
  .extras { display: flex; flex-wrap: wrap; gap: 4px; max-width: 84px; margin-top: 4px; pointer-events: auto; }
  .col { display: flex; flex-direction: column; gap: 4px; position: relative; }
  .ctl {
    width: 40px; height: 40px; display: grid; place-items: center; background: var(--panel); border: 1px solid var(--line);
    border-radius: 5px; color: var(--dim); position: relative; cursor: pointer; padding: 0;
  }
  .ctl:hover { color: var(--text); border-color: var(--line-hi); }
  .ctl.on { color: #fff; border-color: var(--accent); box-shadow: 0 0 8px #ff640055 inset; }
  .ctl.edit.on { border-color: var(--brass); box-shadow: 0 0 8px #c9aa7155 inset; }
  .ctl.act { border-style: dashed; }
  .k { position: absolute; right: 2px; bottom: 0; font-size: 8.5px; color: var(--dim); }
  .ctl[data-tip]:hover::after {
    content: attr(data-tip); position: absolute; left: 50%; bottom: calc(100% + 6px); transform: translateX(-50%); white-space: nowrap;
    background: #000e; border: 1px solid var(--line); padding: 3px 8px; border-radius: 4px; color: var(--text); font-size: 12px; pointer-events: none; z-index: 5;
  }
  @media (pointer: coarse) { .ctl { width: 46px; height: 46px; } }
</style>
