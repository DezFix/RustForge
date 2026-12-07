<!-- Лист героя в плавающем окне: панель (уровень, отдых, конструктор, экспорт,
     управление мастером) и сам лист. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { Character } from '../../hero/character'
  import { HeroActions } from '../../hero/heroes'
  import LevelUp from '../../hero/LevelUp.svelte'
  import RestDialog from '../../hero/RestDialog.svelte'
  import Sheet from '../../hero/Sheet.svelte'
  import { srd } from '../../hero/srd'
  import type { HeroAction } from '../../protocol/dnd5e/HeroAction'
  import type { TableLink, TableState } from '../state.svelte'

  let { c, table, link, onBuilder, onAction }: { c: Character; table: TableState; link: TableLink; onBuilder: (step?: number) => void; onAction?: (a: HeroAction) => void } = $props()

  const actions = $derived(new HeroActions(table, link))
  const isMaster = $derived(table.me?.isMaster ?? false)
  const readOnly = $derived(!isMaster && c.masterControlled)
  const nextXp = $derived(srd.meta.xp[c.sheet.level])
  const levelReady = $derived(nextXp !== undefined && c.sheet.xp >= nextXp)
  let levelUp = $state(false)
  let resting = $state(false)
  $effect(() => {
    if (readOnly) {
      levelUp = false
      resting = false
    }
  })
</script>

<div class="sw">
  <div class="bar">
    {#if !c.draft && !readOnly}
      <button class="b sm gold" onclick={() => (levelUp = true)} disabled={c.sheet.level >= 20 || (!isMaster && !levelReady)}>
        <Icon name="star" size={14} />{levelReady ? 'Прокачать' : 'Уровень'}
      </button>
      <button class="b sm" onclick={() => (resting = true)} disabled={c.derived.hp === 0 || table.inCombat}>Отдых</button>
    {/if}
    {#if !readOnly}<button class="b sm" onclick={() => onBuilder()}><Icon name="quill" size={14} />Конструктор</button>{/if}
    <button class="b sm ghost" onclick={() => actions.export(c)} title="Скачать лист"><Icon name="download" size={14} /></button>
    <span class="sp"></span>
    {#if isMaster && c.owner}
      <button class="b sm" onclick={() => link.send({ type: 'setCharacterControl', id: c.id, masterControlled: !c.masterControlled })}>
        {c.masterControlled ? 'Вернуть игроку' : 'Взять управление'}
      </button>
    {:else if c.masterControlled}
      <span class="tag">Героем управляет мастер</span>
    {/if}
  </div>
  <div class="main">
    <Sheet {c} {table} {link} {actions} {onAction} onBuilder={(step) => (actions.edit(c, { step }), onBuilder(step))} />
  </div>
</div>

{#if levelUp && !readOnly}<LevelUp {c} {link} onClose={() => (levelUp = false)} />{/if}
{#if resting && !readOnly}<RestDialog heroes={[c]} {link} onClose={() => (resting = false)} />{/if}

<style>
  .sw { height: 100%; display: flex; flex-direction: column; }
  .bar { display: flex; gap: 4px; align-items: center; padding: 4px 6px; border-bottom: 1px solid var(--line); flex: none; flex-wrap: wrap; }
  .sp { flex: 1; }
  .main { flex: 1; min-height: 0; position: relative; overflow: auto; }
</style>
