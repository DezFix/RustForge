<!-- «Параметры» (макет foundry.html): разделы ядра и системы.
     Меняет мастер; игрок видит значения. -->
<script lang="ts">
  import { confirmAction } from '../../ui/ask.svelte'
  import type { TableLink, TableState } from '../state.svelte'

  let { table, link, onBoundaries }: { table: TableState; link: TableLink; onBoundaries: () => void } = $props()

  const isMaster = $derived(!!table.me?.isMaster)
  /** Параметр ядра: подпись, вид и границы (сервер проверяет их же). */
  interface Def { key: string; label: string; type: 'bool' | 'number'; default: boolean | number; min?: number; max?: number; step?: number }
  const TABLE: Def[] = [
    { key: 'tokenNames', label: 'Имена под токенами на карте', type: 'bool', default: true },
    { key: 'playerDrawing', label: 'Игроки могут рисовать на карте', type: 'bool', default: true },
    { key: 'reactionSeconds', label: 'Время на реакцию, с (0 — ждать без таймера)', type: 'number', default: 20, min: 0, max: 300, step: 5 },
  ]
  const EFFECTS: Def[] = [
    { key: 'weatherDensity', label: 'Плотность осадков', type: 'number', default: 1, min: 0.25, max: 2 },
    { key: 'attackFx', label: 'Полёт удара и вспышка попадания', type: 'bool', default: true },
    { key: 'attackSound', label: 'Звук попаданий', type: 'bool', default: true },
    { key: 'attackSpeed', label: 'Скорость анимации удара', type: 'number', default: 1, min: 0.5, max: 3 },
  ]

  const HOUSE = [
    { key: 'pickBreaks', label: 'поломка воровских инструментов', text: 'Ломаются, если вскрытие замка провалено на 5 и больше. В SRD инструменты не ломаются.' },
    { key: 'failSprings', label: 'ловушка при сильном провале', text: 'Игла в замке срабатывает и при провале вскрытия на 5 и больше. По SRD — когда замок открыт не ключом.' },
    { key: 'singleClass', label: 'запретить мультикласс', text: 'Новый уровень можно взять только в своём классе. По SRD герой берёт и другой, если хватает характеристик.' },
  ] as const

  function set(key: string, value: unknown) {
    link.send({ type: 'setSetting', scope: 'core', key, value })
  }
  async function clearPlayers() {
    if (await confirmAction('Убрать из списка всех игроков не в сети? Их герои станут свободными.', 'Убрать'))
      link.send({ type: 'clearPlayers' })
  }
  function setNumber(s: Def, raw: string) {
    const v = Number(raw)
    if (raw === '' || !Number.isFinite(v)) return
    set(s.key, Math.min(s.max ?? v, Math.max(s.min ?? v, v)))
  }
</script>

{#snippet field(s: Def)}
  {@const v = table.setting('core', s.key, s.default)}
  {#if s.type === 'bool'}
    <label class="row"><input type="checkbox" checked={!!v} disabled={!isMaster} onchange={(e) => set(s.key, e.currentTarget.checked)} />{s.label}</label>
  {:else}
    <label class="row">{s.label}<input class="f num" type="number" step={s.step ?? 0.25} min={s.min} max={s.max} value={v as number} disabled={!isMaster}
      onchange={(e) => setNumber(s, e.currentTarget.value)} /></label>
  {/if}
{/snippet}

<div class="pad">
  {#if isMaster}
    <h4>Игроки</h4>
    {#each table.roster as p (p.id)}
      <div class="row"><span class="dot" style:background={p.color}></span>{p.name}<span class="dim">{p.online ? 'в сети' : 'не в сети'}</span></div>
    {/each}
    {#if !table.roster.length}<p class="dim">Никто ещё не подключался.</p>{/if}
    <button class="b sm" disabled={!table.roster.some((p) => !p.online)}
      onclick={clearPlayers}>
      Убрать игроков не в сети
    </button>
  {/if}

  <h4>Правила стола</h4>
  {#each TABLE as s (s.key)}{@render field(s)}{/each}

  <h4>Безопасность</h4>
  <div class="row"><button class="b sm" onclick={onBoundaries}>Границы и вуали</button>{#if table.boundaries.length}<span class="dim">тем: {table.boundaries.length}</span>{/if}</div>

  <h4>Эффекты на карте</h4>
  {#each EFFECTS as s (s.key)}{@render field(s)}{/each}
  <p class="dim">Погоду сцены выбирают в окне «Атмосфера».</p>

  {#if table.gameSystem}
    <h4>Система: {table.gameSystem.title} <span class="dim">{table.gameSystem.version}</span></h4>
    {#if table.gameSystem.readOnly}
      <p class="warn">{table.gameSystem.readOnly}</p>
    {:else if table.gameSystem.id === 'dnd5e'}
      <label class="row"><input type="checkbox" checked={table.economyActive} disabled={!isMaster}
        onchange={(e) => link.send({ type: 'economy', action: { kind: 'setEconomy', enabled: e.currentTarget.checked } })} />Экономика мира</label>
      <p class="dim">Цены, покупки в лавках и создание предметов по рецептам.</p>
      <label class="row"><input type="checkbox" checked={table.levelAfterRest} disabled={!isMaster}
        onchange={(e) => link.send({ type: 'setLevelAfterRest', enabled: e.currentTarget.checked })} />Домашнее правило: уровень только после долгого отдыха</label>
      <p class="dim">По правилам SRD уровень повышается, как только хватает опыта.</p>
      <label class="row"><input type="checkbox" checked={table.spellOpportunity} disabled={!isMaster}
        onchange={(e) => link.send({ type: 'setSpellOpportunity', enabled: e.currentTarget.checked })} />Домашнее правило: заклинания вместо атаки по возможности</label>
      <p class="dim">По правилам SRD это только рукопашный удар. Заклинание отмечают в «Мастерской магии».</p>
      {#each HOUSE as h (h.key)}
        <label class="row"><input type="checkbox" checked={table.houseRules[h.key]} disabled={!isMaster}
          onchange={(e) => link.send({ type: 'setHouseRules', rules: { ...table.houseRules, [h.key]: e.currentTarget.checked } })} />Домашнее правило: {h.label}</label>
        <p class="dim">{h.text}</p>
      {/each}
    {:else}
      <p class="dim">У системы нет параметров.</p>
    {/if}
  {/if}

  {#if !isMaster}<p class="dim">Параметры меняет мастер.</p>{/if}
</div>

<style>
  .pad { padding: 10px; display: flex; flex-direction: column; gap: 6px; }
  h4 { margin: 8px 0 0; font-size: 13px; }
  h4:first-child { margin-top: 0; }
  .row { display: flex; align-items: center; gap: 6px; }
  .num { width: 80px; margin-left: auto; }
  .dim { color: var(--dim); font-size: 12px; margin: 0; }
  .dot { width: 10px; height: 10px; border-radius: 50%; border: 1px solid #000; flex: none; }
  .warn { color: #ffb09c; margin: 0; }
</style>
