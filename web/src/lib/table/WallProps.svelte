<!-- Свойства выбранной стены, двери или источника света (редактор мастера). -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Light } from '../protocol/Light'
  import type { Wall } from '../protocol/Wall'
  import type { MasterActions } from './actions'
  import WallChecks from './WallChecks.svelte'
  import { LIGHT_PRESETS } from './walls'

  let { wall, light, actions }: { wall?: Wall; light?: Light; actions: MasterActions } = $props()

  const LIGHT_COLORS = ['#ffb35c', '#ffd98a', '#ff7a3c', '#9fe6f7', '#8fd17a', '#c99bff']
  const num = (e: Event) => Math.max(0, Math.min(1000, Math.round(Number((e.currentTarget as HTMLInputElement).value) || 0)))
</script>

{#if wall}
  <div class="head"><Icon name={wall.door ? 'door' : 'wall'} size={18} /><b>{wall.door ? 'Дверь' : 'Стена'}</b>
    <span class="dim small">{Math.round(Math.hypot(wall.x2 - wall.x1, wall.y2 - wall.y1))} px</span></div>
  <WallChecks blocks={wall.blocks} onChange={(blocks) => actions.updateWall(wall, { blocks })} />
  <div class="ph left">Дверь</div>
  <label class="chk"><input type="checkbox" checked={!!wall.door} onchange={(e) => actions.updateWall(wall, { door: (e.currentTarget as HTMLInputElement).checked ? { open: false, locked: false, secret: false } : null })} />Это дверь</label>
  {#if wall.door}
    <div class="ph left">Состояние</div>
    <div class="seg">
      <button class="b" class:on={!wall.door.open} onclick={() => wall.door && actions.updateWall(wall, { door: { ...wall.door, open: false } }, 'Дверь закрыта')}>Закрыта</button>
      <button class="b" class:on={wall.door.open} onclick={() => wall.door && actions.updateWall(wall, { door: { open: true, locked: false, secret: false } }, 'Дверь открыта')}>Открыта</button>
    </div>
    <label class="chk"><input type="checkbox" checked={wall.door.locked} disabled={wall.door.open} onchange={(e) => wall.door && actions.updateWall(wall, { door: { ...wall.door, locked: (e.currentTarget as HTMLInputElement).checked } })} />Заперта</label>
    <label class="chk"><input type="checkbox" checked={wall.door.secret} disabled={wall.door.open} onchange={(e) => wall.door && actions.updateWall(wall, { door: { ...wall.door, secret: (e.currentTarget as HTMLInputElement).checked } })} />Тайная дверь</label>
    {#if wall.door.secret}<p class="hint">Игроки видят здесь глухую стену, пока герой не найдёт дверь (у D&D 5e — тихое Восприятие против СЛ 15 в 10 фт) или её не откроют.</p>{/if}
    <p class="hint">В режиме «Игра» дверь открывается и закрывается кликом по значку.</p>
  {/if}
  <button class="b ember wide" onclick={() => actions.deleteWall(wall)} title="Удалить (Ctrl+Z — вернуть)"><Icon name="trash" size={15} />Удалить</button>
{:else if light}
  <div class="head"><Icon name="light" size={18} /><b>Свет</b></div>
  <div class="presets">
    {#each LIGHT_PRESETS as p (p.id)}
      <button class="b sm" class:on={p.bright === light.bright && p.dim === light.dim && p.color === light.color && p.flame === light.flame}
        onclick={() => actions.updateLight(light, { bright: p.bright, dim: p.dim, color: p.color, flame: p.flame })}>{p.name}</button>
    {/each}
  </div>
  <label class="chk"><input type="checkbox" checked={light.flame} onchange={(e) => actions.updateLight(light, { flame: (e.currentTarget as HTMLInputElement).checked })} />Живой огонь — мерцает</label>
  <div class="two">
    <label><span class="lab">Яркий, фт</span><input class="f" type="number" min="0" max="1000" step="5" value={light.bright} onchange={(e) => actions.updateLight(light, { bright: num(e) })} /></label>
    <label><span class="lab">Тусклый до, фт</span><input class="f" type="number" min="0" max="1000" step="5" value={light.dim} onchange={(e) => actions.updateLight(light, { dim: num(e) })} /></label>
  </div>
  <span class="lab">Цвет</span>
  <div class="swatches">
    {#each LIGHT_COLORS as c (c)}
      <button class="sw" class:on={c === light.color} style="background:{c}" onclick={() => actions.updateLight(light, { color: c })} aria-label="Цвет {c}"></button>
    {/each}
  </div>
  <button class="b ember wide" onclick={() => actions.deleteLight(light)} title="Удалить (Ctrl+Z — вернуть)"><Icon name="trash" size={15} />Удалить</button>
{/if}

<style>
  .head { display: flex; align-items: center; gap: 8px; margin-bottom: 12px; color: var(--accent); font: 19px var(--serif); }
  .head b { font-weight: normal; color: var(--text); flex: 1; }
  .ph { padding: 12px 0 6px; }
  .chk { display: flex; align-items: center; gap: 8px; padding: 3px 0; cursor: pointer; }
  .chk input { accent-color: var(--accent); width: 15px; height: 15px; }
  .seg { display: flex; gap: 6px; }
  .presets { display: grid; grid-template-columns: repeat(3, 1fr); gap: 5px; margin-bottom: 6px; }
  .presets .b { height: 28px; padding: 0 4px; font-size: 11.5px; }
  .presets .b.on { box-shadow: 0 0 0 1px #000, 0 0 12px color-mix(in srgb, var(--accent) 45%, transparent); color: var(--accent); }
  .seg .b { flex: 1; }
  .seg .b.on { box-shadow: 0 0 0 1px #000, 0 0 12px color-mix(in srgb, var(--accent) 45%, transparent); color: var(--accent); }
  .hint { font: italic 13px var(--serif); color: var(--muted); margin: 6px 0; }
  .wide { width: 100%; margin-top: 12px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-bottom: 10px; }
  .swatches { display: flex; gap: 6px; flex-wrap: wrap; }
  .sw { width: 22px; height: 22px; border-radius: 50%; border: 0; cursor: pointer; box-shadow: 0 0 0 1px #000, 0 0 0 2px var(--seam2); }
  .sw.on { box-shadow: 0 0 0 2px #000, 0 0 0 4px var(--accent); }
</style>
