<!-- Свойства токена (мастер): имя, цвет, размер, владелец, полосы, скрытость. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Token } from '../protocol/Token'
  import type { TableLink, TableState } from './state.svelte'
  import type { MasterActions } from './actions'
  import { CARRIED_LIGHTS } from './walls'
  import { dispositionOf } from './board/tokens'

  let {
    token,
    table,
    link,
    actions,
    onClose,
  }: { token: Token; table: TableState; link: TableLink; actions: MasterActions; onClose?: () => void } = $props()

  const TOKEN_COLORS = ['#7a2a1f', '#5a1f18', '#4a2a6a', '#2c4f8a', '#1f4a55', '#2f6a3e', '#8a6a1f', '#4a4a52']

  let name = $state('')
  $effect(() => {
    name = token.name
  })

  function commitName() {
    if (name.trim() && name !== token.name) actions.updateToken(token, { name })
  }

  /** Привязать токен к герою: имя, цвет и владелец — от героя. */
  function bindHero(id: string) {
    const h = table.hero(id)
    if (!h) return actions.updateToken(token, { character: null })
    actions.updateToken(token, { character: h.id, name: h.name, color: h.color, owner: h.owner })
  }

  const sight = $derived(token.vision ?? { darkvision: 0, truesight: 0, bright: 0, dim: 0, flame: false })
  const heroDark = $derived(table.character(token.character)?.derived.darkvision ?? 0)
  const carried = $derived(CARRIED_LIGHTS.find((l) => l.bright === sight.bright && l.dim === sight.dim)?.id ?? 'none')

  function setLight(id: string) {
    const l = CARRIED_LIGHTS.find((x) => x.id === id) ?? CARRIED_LIGHTS[0]
    actions.updateToken(token, { vision: { ...sight, bright: l.bright, dim: l.dim, flame: l.flame } })
  }

  function setRange(e: Event, kind: 'darkvision' | 'truesight') {
    const v = Math.max(0, Math.min(1000, Math.round(Number((e.currentTarget as HTMLInputElement).value) || 0)))
    actions.updateToken(token, { vision: { ...sight, [kind]: v } })
  }

  /** Аура: радиус 0 — без неё. */
  const aura = $derived(token.aura ?? { feet: 0, color: '#c9aa71', public: true })
  const setAura = (patch: Partial<typeof aura>) => {
    const next = { ...aura, ...patch }
    actions.updateToken(token, { aura: next.feet > 0 ? next : undefined })
  }

  /** Ресурсы, которые система умеет показывать полосой. */
  const resources = $derived(table.gameSystem?.resources ?? [])

  function setBar(i: number, id: string) {
    const bars = [token.bars[0] ?? '', token.bars[1] ?? '']
    bars[i] = id
    actions.updateToken(token, { bars: bars.filter((b, k) => b && bars.indexOf(b) === k) })
  }

  function toLibrary() {
    const note = token.owner ? `герой · ${table.playerName(token.owner)}` : 'из сцены'
    link.send({ type: 'saveTemplate', id: null, template: { name: token.name, size: token.size, color: token.color, note } })
    table.flash(`«${token.name}» добавлен в библиотеку.`)
  }
</script>

<div class="props">
  <div class="head">
    <span class="dot" style="background:{token.color}"></span>
    <input class="name" bind:value={name} onblur={commitName} onkeydown={(e) => e.key === 'Enter' && (e.currentTarget as HTMLInputElement).blur()} maxlength="40" aria-label="Имя токена" />
    {#if onClose}<button class="b ghost sq" onclick={onClose} title="Снять выделение"><Icon name="close" size={16} /></button>{/if}
  </div>

  <span class="lab">Цвет</span>
  <div class="swatches">
    {#each TOKEN_COLORS as c (c)}
      <button class="sw" class:on={c === token.color} style="background:{c}" onclick={() => actions.updateToken(token, { color: c })} aria-label="Цвет {c}"></button>
    {/each}
  </div>

  <div class="two">
    <label>
      <span class="lab">Размер</span>
      <select class="f" value={token.size} onchange={(e) => actions.updateToken(token, { size: Number((e.currentTarget as HTMLSelectElement).value) })}>
        <option value={1}>Средний · 1×1</option>
        <option value={2}>Большой · 2×2</option>
        <option value={3}>Огромный · 3×3</option>
        <option value={4}>Громадный · 4×4</option>
      </select>
    </label>
    <label>
      <span class="lab">Владелец</span>
      <select class="f" value={token.owner ?? ''} disabled={!!token.character} title={token.character ? 'Владелец — тот, кто играет героем' : ''}
        onchange={(e) => actions.updateToken(token, { owner: (e.currentTarget as HTMLSelectElement).value || null })}>
        <option value="">{table.masterName}</option>
        {#each table.roster as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </label>
  </div>

  <label class="hero">
    <span class="lab">Герой</span>
    <select class="f" value={token.character ?? ''} onchange={(e) => bindHero((e.currentTarget as HTMLSelectElement).value)}>
      <option value="">— не привязан —</option>
      {#each table.heroes as h (h.id)}<option value={h.id}>{h.name}{h.owner ? ` · ${table.playerName(h.owner)}` : ''}</option>{/each}
    </select>
  </label>

  <div class="two">
    <label>
      <span class="lab">Тёмное зрение, фт</span>
      <input class="f" type="number" min="0" max="1000" step="10" value={Math.max(sight.darkvision, heroDark)} onchange={(e) => setRange(e, 'darkvision')}
        title={heroDark ? `У героя по листу: ${heroDark} фт` : ''} />
    </label>
    <label>
      <span class="lab">Истинное зрение, фт</span>
      <input class="f" type="number" min="0" max="1000" step="5" value={sight.truesight} onchange={(e) => setRange(e, 'truesight')} title="Видит сквозь стены и туман в этом радиусе" />
    </label>
    <label>
      <span class="lab">Несёт свет</span>
      <select class="f" value={carried} onchange={(e) => setLight((e.currentTarget as HTMLSelectElement).value)}>
        {#each CARRIED_LIGHTS as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
      </select>
    </label>
  </div>

  <span class="lab">Аура</span>
  <div class="aura">
    <input class="f" type="number" min="0" max="300" step="5" value={aura.feet} aria-label="Радиус ауры, футы" title="Радиус от края токена; 0 — без ауры"
      onchange={(e) => setAura({ feet: Math.max(0, Math.min(300, Math.round(Number((e.currentTarget as HTMLInputElement).value) || 0))) })} />
    <span class="dim small">фт</span>
    <input type="color" value={aura.color} disabled={!aura.feet} aria-label="Цвет ауры" onchange={(e) => setAura({ color: (e.currentTarget as HTMLInputElement).value })} />
    <button class="b sm" class:on={aura.feet > 0 && aura.public} disabled={!aura.feet} onclick={() => setAura({ public: true })}>Видят все</button>
    <button class="b sm" class:on={aura.feet > 0 && !aura.public} disabled={!aura.feet} onclick={() => setAura({ public: false })}>Только мастер</button>
  </div>
  <span class="lab">Отношение к героям <small class="dim">(цвет обводки)</small></span>
  <div class="aura">
    {#each [['friendly', 'Свой'], ['neutral', 'Нейтральный'], ['hostile', 'Враг']] as const as [d, name] (d)}
      <button class="b sm" class:on={dispositionOf(token) === d} aria-pressed={dispositionOf(token) === d} onclick={() => actions.updateToken(token, { disposition: d })}>{name}</button>
    {/each}
  </div>
  <label class="look" title="Shift + колесо над выбранным токеном — поворот. На правила не влияет">
    <input type="checkbox" checked={token.facing !== undefined} onchange={(e) => actions.updateToken(token, { facing: (e.currentTarget as HTMLInputElement).checked ? 0 : undefined })} />
    Показывать направление взгляда
  </label>

  {#if resources.length}
    <div class="two">
      {#each [0, 1] as i (i)}
        <label>
          <span class="lab">Полоса {i + 1}</span>
          <select class="f" value={token.bars[i] ?? ''} onchange={(e) => setBar(i, (e.currentTarget as HTMLSelectElement).value)}>
            <option value="">— нет —</option>
            {#each resources as r (r.id)}<option value={r.id}>{r.label}</option>{/each}
          </select>
        </label>
      {/each}
    </div>
  {/if}

  <button class="b wide hide" class:on={token.hidden} onclick={() => actions.updateToken(token, { hidden: !token.hidden })}>
    <Icon name={token.hidden ? 'eyeoff' : 'eye'} size={16} />
    {token.hidden ? 'Скрыт от игроков' : 'Виден игрокам'}
  </button>
  <div class="row">
    <button class="b grow" onclick={toLibrary} title="Сохранить как заготовку"><Icon name="plus" size={15} />В библиотеку</button>
    <button class="b ember" onclick={() => { actions.deleteToken(token); onClose?.() }} title="Удалить (Ctrl+Z — вернуть)"><Icon name="trash" size={15} /></button>
  </div>
</div>

<style>
  .head { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; }
  .dot { width: 14px; height: 14px; border-radius: 50%; flex: none; box-shadow: 0 0 0 1px #000, 0 0 0 2px var(--accent-lo); }
  .name { flex: 1; min-width: 0; background: none; border: 0; border-bottom: 1px solid var(--seam2); color: var(--text); font: 20px var(--serif); padding: 2px 0; outline: none; }
  .name:focus { border-color: var(--accent); }
  .swatches { display: flex; gap: 6px; margin-bottom: 10px; flex-wrap: wrap; }
  .sw { width: 22px; height: 22px; border-radius: 50%; border: 0; cursor: pointer; box-shadow: 0 0 0 1px #000, 0 0 0 2px var(--seam2); }
  .sw.on { box-shadow: 0 0 0 2px #000, 0 0 0 4px var(--accent); }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-bottom: 10px; }
  .two .f { font-size: 12.5px; padding: 0 6px; }
  .wide { width: 100%; margin-bottom: 8px; }
  .hero { display: block; margin-bottom: 10px; }
  .hero .f { font-size: 12.5px; }
  .aura { display: flex; align-items: center; gap: 6px; margin-bottom: 8px; flex-wrap: wrap; }
  .aura .f { width: 62px; padding: 0 6px; }
  .aura input[type='color'] { width: 34px; height: 28px; padding: 2px; background: #0006; border: 1px solid var(--line); border-radius: 4px; cursor: pointer; }
  .look { display: flex; align-items: center; gap: 8px; margin-bottom: 10px; font-size: 13.5px; cursor: pointer; }
  .hide.on { background: #5a8fd622; border-color: #5a4a8a; color: #cbb8ff; }
  .row { display: flex; gap: 8px; }
  .grow { flex: 1; }
</style>
