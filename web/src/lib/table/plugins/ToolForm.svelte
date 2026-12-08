<!-- Форма кнопки плагина: поля из module.json, «Выполнить» шлёт команду
     серверной части. Поле типа `campaign` — выбор кампании мира. -->
<script lang="ts">
  import Modal from '../../ui/Modal.svelte'
  import type { Library } from '../../protocol/Library'
  import type { PluginInfo } from '../../protocol/PluginInfo'
  import type { ToolDef } from '../../protocol/ToolDef'
  import type { TableLink } from '../state.svelte'

  let { plugin, tool, lib, campaign = '', link, onRun, onClose }: {
    plugin: PluginInfo; tool: ToolDef; lib: Library
    /** Кампания по умолчанию (где сейчас мастер). */
    campaign?: string
    link: TableLink; onRun?: () => void; onClose: () => void
  } = $props()

  const initial = () => Object.fromEntries(tool.fields.map((f) => [f.key, f.type === 'campaign' ? campaign || lib.campaigns[0]?.id || '' : f.default ?? (f.type === 'bool' ? false : f.type === 'number' ? null : '')]))
  let values = $state<Record<string, unknown>>(initial())

  function run() {
    const args = Object.fromEntries(tool.fields.map((f) => {
      const v = values[f.key]
      return [f.key, f.type === 'number' ? (v === '' || v === null || v === undefined ? null : Number(v)) : v]
    }))
    onRun?.()
    link.send({ type: 'plugin', action: { kind: 'command', plugin: plugin.id, command: tool.command, args } })
    onClose()
  }
</script>

<Modal title={tool.title || tool.label} width={420} {onClose}>
  {#each tool.fields as f (f.key)}
    {#if f.type === 'bool'}
      <label class="lbl check"><input type="checkbox" checked={!!values[f.key]} onchange={(e) => (values[f.key] = e.currentTarget.checked)} />{f.label}</label>
    {:else if f.type === 'number'}
      <label class="lbl">{f.label}<input class="f" type="number" min={f.min ?? undefined} max={f.max ?? undefined} value={values[f.key] ?? ''} placeholder={f.default === null ? 'Случайный' : ''} oninput={(e) => (values[f.key] = e.currentTarget.value)} /></label>
    {:else if f.type === 'choice'}
      <label class="lbl">{f.label}
        <select class="f" value={values[f.key]} onchange={(e) => (values[f.key] = e.currentTarget.value)}>
          {#each f.options as [v, label] (v)}<option value={v}>{label}</option>{/each}
        </select>
      </label>
    {:else if f.type === 'campaign'}
      <label class="lbl">{f.label}
        <select class="f" value={values[f.key]} onchange={(e) => (values[f.key] = e.currentTarget.value)}>
          {#each lib.campaigns as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
        </select>
      </label>
    {:else}
      <label class="lbl">{f.label}<input class="f" value={values[f.key] ?? ''} maxlength="60" oninput={(e) => (values[f.key] = e.currentTarget.value)} /></label>
    {/if}
  {/each}
  {#if tool.note}<p class="note">{tool.note}</p>{/if}
  <p class="note">Модуль «{plugin.title}» {plugin.version}</p>
  {#snippet foot()}
    <button class="b" onclick={onClose}>Отмена</button>
    <button class="b primary" onclick={run}>Выполнить</button>
  {/snippet}
</Modal>

<style>
  .check { flex-direction: row; align-items: center; gap: 6px; }
</style>
