<!-- Мастер просит бросок: спасбросок, проверку характеристики или навыка со СЛ —
     у выбранных героев или у всей группы на сцене. Игрокам приходит кнопка
     «Бросить» в чате, ответы мастер видит в той же записи. -->
<script lang="ts">
  import type { Ability } from '../../protocol/dnd5e/Ability'
  import type { Skill } from '../../protocol/dnd5e/Skill'
  import type { SheetRoll } from '../../protocol/dnd5e/SheetRoll'
  import { ABILITIES, abilityName, srd } from '../../hero/srd'
  import type { TableLink, TableState } from '../state.svelte'

  let { table, link, heroes: preset = [], onDone }: { table: TableState; link: TableLink; heroes?: string[]; onDone: () => void } = $props()

  let kind = $state<'save' | 'ability' | 'skill'>('save')
  let ability = $state<Ability>('dex')
  let skill = $state<Skill>('perception')
  let dc = $state<number | null>(15)
  let hideDc = $state(false)
  /** Пусто — вся группа (герои с токенами на сцене игроков). */
  let picked = $state<string[]>([])
  $effect(() => {
    picked = [...preset]
  })

  const group = $derived(table.characters.filter((c) => !c.draft && table.tokens.some((t) => t.character === c.id)))

  function toggle(id: string) {
    picked = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id]
  }

  function send() {
    const roll: SheetRoll = kind === 'skill' ? { kind: 'skill', skill } : { kind, ability }
    const value = dc && dc > 0 ? Math.min(40, Math.round(dc)) : undefined
    link.send({ type: 'requestRoll', roll, dc: value, hideDc: hideDc && value !== undefined, heroes: picked })
    onDone()
  }
</script>

<form class="req" onsubmit={(e) => { e.preventDefault(); send() }}>
  <div class="row kinds" role="radiogroup" aria-label="Что бросить">
    <label><input type="radio" bind:group={kind} value="save" />Спасбросок</label>
    <label><input type="radio" bind:group={kind} value="ability" />Проверка</label>
    <label><input type="radio" bind:group={kind} value="skill" />Навык</label>
  </div>
  <label class="row">
    <span>{kind === 'skill' ? 'Навык' : 'Характеристика'}</span>
    {#if kind === 'skill'}
      <select class="f" bind:value={skill}>
        {#each srd.meta.skills as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
      </select>
    {:else}
      <select class="f" bind:value={ability}>
        {#each ABILITIES as a (a)}<option value={a}>{abilityName(a)}</option>{/each}
      </select>
    {/if}
  </label>
  <label class="row"><span>Сложность (СЛ)</span><input class="f num" type="number" min="1" max="40" bind:value={dc} placeholder="без СЛ" /></label>
  <label class="row chk"><input type="checkbox" bind:checked={hideDc} disabled={!dc} />Скрыть СЛ от игроков</label>
  <fieldset>
    <legend>Кто бросает</legend>
    <label class="chk"><input type="checkbox" checked={picked.length === 0} onchange={() => (picked = [])} />Вся группа на сцене игроков</label>
    {#each group as c (c.id)}
      <label class="chk"><input type="checkbox" checked={picked.includes(c.id)} onchange={() => toggle(c.id)} />{c.sheet?.name || c.name}</label>
    {:else}
      <p class="dim">На сцене нет героев.</p>
    {/each}
  </fieldset>
  <div class="foot">
    <button type="button" class="b ghost" onclick={onDone}>Отмена</button>
    <button class="b primary">Запросить</button>
  </div>
</form>

<style>
  .req { padding: 10px 12px; display: flex; flex-direction: column; gap: 8px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .row > span { width: 130px; color: var(--dim); }
  .row .f { flex: 1; }
  .kinds { gap: 14px; }
  .kinds label, .chk { display: flex; gap: 6px; align-items: center; cursor: pointer; }
  fieldset { border: 1px solid var(--line); border-radius: 5px; padding: 6px 10px; display: flex; flex-direction: column; gap: 4px; margin: 0; }
  legend { color: var(--dim); padding: 0 4px; }
  .num { max-width: 90px; }
  .foot { display: flex; gap: 6px; justify-content: flex-end; }
  .dim { color: var(--dim); margin: 0; }
</style>
