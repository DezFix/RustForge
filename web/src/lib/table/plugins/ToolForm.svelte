<!-- Форма кнопки плагина: поля из module.json, «Выполнить» шлёт команду
     серверной части. Поле `campaign` — выбор кампании мира, `seed` — число
     с кнопкой «Другой вариант», `pick` — выбор точкой на предпросмотре.
     Если у кнопки есть команда `preview`, форма показывает картинку плагина
     и обновляет её при каждом изменении полей. -->
<script lang="ts">
  import Modal from '../../ui/Modal.svelte'
  import type { Library } from '../../protocol/Library'
  import type { PluginInfo } from '../../protocol/PluginInfo'
  import type { ToolDef } from '../../protocol/ToolDef'
  import type { TableLink, TableState } from '../state.svelte'

  let { plugin, tool, lib, table, campaign = '', link, onRun, onClose }: {
    plugin: PluginInfo; tool: ToolDef; lib: Library
    /** Состояние стола: из него форма берёт предпросмотр. */
    table?: TableState
    /** Кампания по умолчанию (где сейчас мастер). */
    campaign?: string
    link: TableLink; onRun?: () => void; onClose: () => void
  } = $props()

  const MAX_SEED = 4294967295
  const randomSeed = () => Math.floor(Math.random() * MAX_SEED)
  function start(f: ToolDef['fields'][number]): unknown {
    if (f.type === 'campaign') return campaign || lib.campaigns[0]?.id || ''
    // С предпросмотром код карты сразу случайный: картинка и итог совпадут.
    if (f.type === 'seed') return f.default ?? (tool.preview ? randomSeed() : null)
    return f.default ?? (f.type === 'bool' ? false : f.type === 'number' ? null : '')
  }
  const initial = () => Object.fromEntries(tool.fields.map((f) => [f.key, start(f)]))
  let values = $state<Record<string, unknown>>(initial())

  const numeric = (t: string) => t === 'number' || t === 'seed'
  const args = () => Object.fromEntries(tool.fields.map((f) => {
    const v = values[f.key]
    return [f.key, numeric(f.type) ? (v === '' || v === null || v === undefined ? null : Number(v)) : v]
  }))

  const preview = $derived(tool.preview && table?.pluginPreview?.plugin === plugin.id && table.pluginPreview.command === tool.command ? table.pluginPreview.preview : null)
  // Новый предпросмотр после каждого изменения полей (с короткой задержкой на ввод).
  $effect(() => {
    if (!tool.preview) return
    const a = args()
    const timer = setTimeout(() => link.send({ type: 'plugin', action: { kind: 'command', plugin: plugin.id, command: tool.preview, args: a } }), 150)
    return () => clearTimeout(timer)
  })

  const picked = (key: string) => preview?.spots.find((s) => s.field === key && s.value === values[key])

  function run() {
    onRun?.()
    link.send({ type: 'plugin', action: { kind: 'command', plugin: plugin.id, command: tool.command, args: args() } })
    onClose()
  }
</script>

<Modal title={tool.title || tool.label} width={tool.preview ? 560 : 420} {onClose}>
  {#if tool.preview}
    <div class="pv">
      {#if preview}
        <div class="pic" style:aspect-ratio="{preview.width} / {preview.height}">
          <img src="data:image/png;base64,{preview.png}" alt="Предпросмотр" />
          {#each preview.spots as s, i (i)}
            <button class="spot" class:on={values[s.field] === s.value} style:left="{s.x * 100}%" style:top="{s.y * 100}%"
              title={s.label} aria-label={s.label} onclick={() => (values[s.field] = s.value)}>{i + 1}</button>
          {/each}
        </div>
        {#if preview.note}<p class="note">{preview.note}</p>{/if}
      {:else}
        <p class="note">Рисую предпросмотр…</p>
      {/if}
    </div>
  {/if}
  {#each tool.fields as f (f.key)}
    {#if f.type === 'bool'}
      <label class="lbl check"><input type="checkbox" checked={!!values[f.key]} onchange={(e) => (values[f.key] = e.currentTarget.checked)} />{f.label}</label>
    {:else if f.type === 'number'}
      <label class="lbl">{f.label}<input class="f" type="number" min={f.min ?? undefined} max={f.max ?? undefined} value={values[f.key] ?? ''} placeholder={f.default === null ? 'Случайный' : ''} oninput={(e) => (values[f.key] = e.currentTarget.value)} /></label>
    {:else if f.type === 'seed'}
      <label class="lbl">{f.label}
        <span class="row">
          <input class="f" type="number" min={f.min ?? 0} max={f.max ?? MAX_SEED} value={values[f.key] ?? ''} placeholder="Случайный" oninput={(e) => (values[f.key] = e.currentTarget.value)} />
          <button class="b" type="button" onclick={() => (values[f.key] = randomSeed())}>Другой вариант</button>
        </span>
      </label>
    {:else if f.type === 'pick'}
      <div class="lbl">{f.label}<span class="pick">{picked(f.key)?.label ?? 'Щёлкните точку на предпросмотре'}</span></div>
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
  .lbl { display: flex; flex-direction: column; gap: 3px; margin-bottom: 8px; font-size: 12px; color: var(--muted); }
  .lbl.check { flex-direction: row; align-items: center; gap: 8px; font-size: 14px; color: var(--text); cursor: pointer; }
  .check input { accent-color: var(--accent); width: 15px; height: 15px; margin: 0; }
  .row { display: flex; gap: 6px; }
  .row .f { flex: 1; min-width: 0; }
  .pick { font: italic 14px var(--serif); color: var(--accent); }
  .pv { margin-bottom: 8px; }
  .pic { position: relative; width: 100%; max-height: 340px; background: #16181b; border: 1px solid var(--line); border-radius: 3px; overflow: hidden; }
  .pic img { position: absolute; inset: 0; width: 100%; height: 100%; image-rendering: pixelated; }
  .spot {
    position: absolute; transform: translate(-50%, -50%); width: 22px; height: 22px; padding: 0;
    border-radius: 50%; border: 1px solid #000a; background: #f2e8d5cc; color: #222;
    font: 600 11px var(--sans); cursor: pointer; line-height: 20px;
  }
  .spot:hover { background: #fff; }
  .spot.on { background: var(--accent); color: #fff; box-shadow: 0 0 0 2px #fff8; }
</style>
