<!-- Свойства механизма (редактор мастера): вид, подпись, скрытость, связи
     с дверями и светом, проверка до игры. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { LinkAction } from '../protocol/LinkAction'
  import type { Mechanism } from '../protocol/Mechanism'
  import type { MechanismDraft } from '../protocol/MechanismDraft'
  import type { MechanismKind } from '../protocol/MechanismKind'
  import type { MechanismLink } from '../protocol/MechanismLink'
  import type { TableLink, TableState } from './state.svelte'

  let { mechanism: m, table, link }: { mechanism: Mechanism; table: TableState; link: TableLink } = $props()

  const KINDS: { id: MechanismKind; name: string; icon: 'lever' | 'button' | 'plate' }[] = [
    { id: 'lever', name: 'Рычаг', icon: 'lever' },
    { id: 'button', name: 'Кнопка', icon: 'button' },
    { id: 'plate', name: 'Плита', icon: 'plate' },
  ]
  const ACTIONS: { id: LinkAction; door: string; light: string }[] = [
    { id: 'nothing', door: 'ничего', light: 'ничего' },
    { id: 'on', door: 'открыть', light: 'зажечь' },
    { id: 'off', door: 'закрыть', light: 'погасить' },
    { id: 'toggle', door: 'переключить', light: 'переключить' },
  ]

  const doors = $derived(table.walls.filter((w) => w.door))
  const traps = $derived(table.notes.filter((n) => n.mechanism?.kind === 'trap'))
  /** Подпись действия для цели связи. */
  const word = (kind: string, a: (typeof ACTIONS)[number]) =>
    kind === 'door' ? a.door : kind === 'trap' ? (a.id === 'on' || a.id === 'toggle' ? 'сработать' : 'ничего') : a.light
  const check = $derived(table.mechanismCheck?.id === m.id ? table.mechanismCheck : null)
  const hint = $derived(m.kind === 'lever' ? 'Каждый рывок переключает положение; оно сохраняется.'
    : m.kind === 'button' ? 'Нажатие выполняет действия «при включении».'
      : 'Включена, пока на ней стоит токен; сойдёт — выключится.')

  function save(patch: Partial<MechanismDraft>) {
    const draft: MechanismDraft = { kind: m.kind, col: m.col, row: m.row, label: m.label, hidden: m.hidden, links: m.links, ...patch }
    link.send({ type: 'updateMechanism', id: m.id, mechanism: draft })
  }

  function cellOf(x: number, y: number) {
    const g = table.scene?.grid
    if (!g) return ''
    return `${Math.floor((x - g.offsetX) / g.size) + 1}:${Math.floor((y - g.offsetY) / g.size) + 1}`
  }

  function targetName(l: MechanismLink) {
    if (l.target.kind === 'door') {
      const w = table.walls.find((x) => x.id === l.target.id)
      return w ? `Дверь ${cellOf((w.x1 + w.x2) / 2, (w.y1 + w.y2) / 2)}` : 'Дверь удалена'
    }
    if (l.target.kind === 'trap') {
      const n = table.notes.find((x) => x.id === l.target.id)
      return n ? `Ловушка «${n.title || 'без названия'}» ${cellOf(n.x, n.y)}` : 'Ловушка удалена'
    }
    const light = table.lights.find((x) => x.id === l.target.id)
    return light ? `Свет ${cellOf(light.x, light.y)}` : 'Свет удалён'
  }

  function setLink(i: number, patch: Partial<MechanismLink>) {
    save({ links: m.links.map((l, j) => (j === i ? { ...l, ...patch } : l)) })
  }

  function addLink(e: Event) {
    const sel = e.currentTarget as HTMLSelectElement
    const [kind, id] = sel.value.split(':')
    sel.value = ''
    if (!id) return
    const target = kind === 'door' ? { kind: 'door' as const, id } : kind === 'trap' ? { kind: 'trap' as const, id } : { kind: 'light' as const, id }
    if (m.links.some((l) => l.target.kind === target.kind && l.target.id === id)) return
    save({ links: [...m.links, { target, on: 'on', off: m.kind === 'button' ? 'nothing' : 'off' }] })
  }

  const linked = (kind: string, id: string) => m.links.some((l) => l.target.kind === kind && l.target.id === id)
</script>

<div class="head"><Icon name={m.kind} size={18} /><b>Механизм</b>
  <span class="dim small">клетка {m.col + 1}:{m.row + 1}{m.kind === 'lever' ? ` · ${m.on ? 'включён' : 'выключен'}` : ''}</span></div>
<div class="seg">
  {#each KINDS as k (k.id)}
    <button class="b" class:on={m.kind === k.id} onclick={() => save({ kind: k.id })}><Icon name={k.icon} size={14} />{k.name}</button>
  {/each}
</div>
<p class="hint">{hint}</p>
<label><span class="lab">Подпись</span>
  <input class="f" maxlength="60" placeholder={KINDS.find((k) => k.id === m.kind)?.name} value={m.label}
    onchange={(e) => save({ label: (e.currentTarget as HTMLInputElement).value })} /></label>
<label class="chk"><input type="checkbox" checked={m.hidden} onchange={(e) => save({ hidden: (e.currentTarget as HTMLInputElement).checked })} />Скрыт от игроков (тайный механизм)</label>

<div class="ph left">Связи</div>
{#each m.links as l, i (l.target.kind + l.target.id)}
  <div class="link">
    <div class="tgt"><Icon name={l.target.kind === 'door' ? 'door' : l.target.kind === 'trap' ? 'bolt' : 'light'} size={14} />{targetName(l)}
      <button class="b sm ghost" title="Убрать связь" aria-label="Убрать связь" onclick={() => save({ links: m.links.filter((_, j) => j !== i) })}><Icon name="close" size={12} /></button></div>
    <div class="two">
      <label><span class="lab">{m.kind === 'button' ? 'При нажатии' : 'При включении'}</span>
        <select class="f" value={l.on} onchange={(e) => setLink(i, { on: (e.currentTarget as HTMLSelectElement).value as LinkAction })}>
          {#each ACTIONS as a (a.id)}<option value={a.id}>{word(l.target.kind, a)}</option>{/each}
        </select></label>
      {#if m.kind !== 'button'}
        <label><span class="lab">При выключении</span>
          <select class="f" value={l.off} onchange={(e) => setLink(i, { off: (e.currentTarget as HTMLSelectElement).value as LinkAction })}>
            {#each ACTIONS as a (a.id)}<option value={a.id}>{word(l.target.kind, a)}</option>{/each}
          </select></label>
      {/if}
    </div>
  </div>
{:else}
  <p class="hint">Связей нет. Добавьте дверь, свет или ловушку этой сцены. Ловушка срабатывает на того, кто задействовал механизм.</p>
{/each}
<select class="f" onchange={addLink} aria-label="Добавить связь">
  <option value="">+ Связать с…</option>
  {#each doors as w (w.id)}{#if !linked('door', w.id)}<option value="door:{w.id}">Дверь {cellOf((w.x1 + w.x2) / 2, (w.y1 + w.y2) / 2)}</option>{/if}{/each}
  {#each table.lights as l (l.id)}{#if !linked('light', l.id)}<option value="light:{l.id}">Свет {cellOf(l.x, l.y)}</option>{/if}{/each}
  {#each traps as n (n.id)}{#if !linked('trap', n.id)}<option value="trap:{n.id}">Ловушка «{n.title || 'без названия'}» {cellOf(n.x, n.y)}</option>{/if}{/each}
</select>

<button class="b wide" onclick={() => link.send({ type: 'checkMechanism', id: m.id })}><Icon name="check" size={15} />Проверить связи</button>
{#if check}
  <div class="report" role="status">
    {#each check.lines as line, i (i)}<p>{line}</p>{/each}
    {#each check.broken as line, i (i)}<p class="bad">{line}</p>{/each}
  </div>
{/if}
<button class="b ember wide" onclick={() => link.send({ type: 'deleteMechanism', id: m.id })}><Icon name="trash" size={15} />Удалить</button>

<style>
  .head { display: flex; align-items: center; gap: 8px; margin-bottom: 12px; color: var(--accent); font: 19px var(--serif); }
  .head b { font-weight: normal; color: var(--text); flex: 1; }
  .ph { padding: 12px 0 6px; }
  .chk { display: flex; align-items: center; gap: 8px; padding: 6px 0 3px; cursor: pointer; }
  .chk input { accent-color: var(--accent); width: 15px; height: 15px; }
  .seg { display: flex; gap: 6px; }
  .seg .b { flex: 1; gap: 5px; }
  .seg .b.on { box-shadow: 0 0 0 1px #000, 0 0 12px color-mix(in srgb, var(--accent) 45%, transparent); color: var(--accent); }
  .hint { font: italic 13px var(--serif); color: var(--muted); margin: 6px 0; }
  .wide { width: 100%; margin-top: 10px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .link { border: 1px solid var(--seam2); border-radius: 4px; padding: 6px 8px; margin-bottom: 6px; }
  .tgt { display: flex; align-items: center; gap: 6px; margin-bottom: 4px; }
  .tgt .b { margin-left: auto; }
  .report { margin-top: 8px; padding: 6px 8px; border-left: 2px solid var(--accent); font-size: 13px; }
  .report p { margin: 3px 0; }
  .report .bad { color: #e08a72; }
</style>
