<script lang="ts">
  import type { Ability } from '../protocol/dnd5e/Ability'
  import type { Character } from '../hero/character'
  import type { EconomyAction } from '../protocol/dnd5e/EconomyAction'
  import type { Recipe } from '../protocol/dnd5e/Recipe'
  import type { RecipeDraft } from '../protocol/dnd5e/RecipeDraft'
  import type { TableLink, TableState } from '../table/state.svelte'
  import { ABILITIES, abilityName, findItem, srd } from '../hero/srd'
  import { addArrows, missingArrows } from './arrows'
  import ArticlePicker from './ArticlePicker.svelte'
  import { WORKDAY, countOf, lacking } from './craft'
  import { money, spendTime } from './money'
  import { confirmAction } from '../ui/ask.svelte'

  let { hero, table, link }: { hero: Character; table: TableState; link: TableLink } = $props()
  const master = $derived(!!table.me?.isMaster)
  const articles = $derived((table.wikiCatalog ?? []).filter((a) => a.inventoryItem))
  const tools = srd.items.filter((item) => item.kind === 'tool')
  let selected = $state('')
  /** Рецепты мира — первыми, готовые SRD — по инструментам: сначала те, что есть у героя. */
  const groups = $derived.by(() => {
    const own = table.recipes.filter((r) => !r.id.startsWith('srd-'))
    const byTool = new Map<string, Recipe[]>()
    for (const r of table.recipes) if (r.id.startsWith('srd-')) byTool.set(r.draft.tool, [...(byTool.get(r.draft.tool) ?? []), r])
    const srdGroups = [...byTool].map(([tool, list]) => ({ name: `${nameOf(tool)} · SRD`, has: available(tool) > 0, list }))
    srdGroups.sort((a, b) => Number(b.has) - Number(a.has) || a.name.localeCompare(b.name, 'ru'))
    return [...(own.length ? [{ name: 'Рецепты мира', list: own }] : []), ...srdGroups]
  })
  const recipe = $derived(table.recipes.find((entry) => entry.id === selected) ?? groups[0]?.list[0])
  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })
  const noArrows = $derived.by(() => {
    const m = missingArrows(table)
    return m.arrows.length + m.recipes.length > 0
  })
  let editing = $state<{ id: string | null; draft: Partial<RecipeDraft> }>()
  let ingredient = $state('')
  let quantity = $state<number | undefined>(1)

  function nameOf(article: string) {
    return articles.find((a) => a.id === article)?.title ?? findItem(article.replace(/^item\//, ''))?.name ?? article
  }
  const available = (article: string) => countOf(hero, article)
  const blocked = (entry: Recipe) => lacking(hero, entry, nameOf)
  async function craft(entry: Recipe) {
    const { minutes, name } = entry.draft
    if (!master && minutes >= WORKDAY) return send({ kind: 'askCraft', hero: hero.id, recipe: entry.id })
    if (minutes >= WORKDAY && !(await confirmAction(`Изготовить «${name}»? Работа займёт ${spendTime(minutes)}: календарь кампании сдвинется на это время.`, 'Изготовить'))) return
    send({ kind: 'craft', hero: hero.id, recipe: entry.id })
  }
  const send = (action: EconomyAction) => link.send({ type: 'economy', action })
  function edit(entry?: Recipe) {
    editing = entry
      ? { id: entry.id, draft: structuredClone($state.snapshot(entry.draft)) }
      : { id: null, draft: { name: '', tool: '', output: '', quantity: 1, minutes: 60, materialCost: 0, materials: [], dc: 10, ability: 'int' } }
    ingredient = ''
    quantity = 1
  }
  function addIngredient() {
    if (!ingredient || !quantity || !editing?.draft.materials) return
    editing.draft.materials = [...editing.draft.materials.filter((m) => m.article !== ingredient), { article: ingredient, quantity }]
    ingredient = ''
    quantity = 1
  }
  function save() {
    if (!editing) return
    const { name, tool, output, minutes, dc, ability, quantity, materials, materialCost } = editing.draft
    if (!name?.trim() || !tool || !output || !minutes || !dc || !ability || !quantity || !materials || materialCost == null) return
    send({ kind: 'saveRecipe', id: editing.id, draft: { name, tool, output, minutes, dc, ability, quantity, materials, materialCost } })
    editing = undefined
  }
</script>

<div class="book">
  {#if editing}
    <input class="f" aria-label="Название рецепта" placeholder="Название рецепта" maxlength="80" bind:value={editing.draft.name} />
    <ArticlePicker {articles} label="Результат" bind:value={editing.draft.output} />
    <div class="fields">
      <label>Предметов<input class="f" type="number" min="1" max="9999" bind:value={editing.draft.quantity} /></label>
      <label>Минут работы<input class="f" type="number" min="1" max="525600" bind:value={editing.draft.minutes} /></label>
      <label>Сырьё, мм<input class="f" type="number" min="0" max="99999900" bind:value={editing.draft.materialCost} /></label>
    </div>
    <div class="fields">
      <label>Инструмент
        <select class="f" bind:value={editing.draft.tool}>
          <option value="">Выбрать инструмент</option>
          {#each tools as tool (tool.id)}<option value={`item/${tool.id}`}>{tool.name}</option>{/each}
        </select>
      </label>
      <label>Характеристика
        <select class="f" bind:value={editing.draft.ability}>
          {#each ABILITIES as ability (ability)}<option value={ability as Ability}>{abilityName(ability)}</option>{/each}
        </select>
      </label>
      <label>СЛ<input class="f" type="number" min="1" max="40" bind:value={editing.draft.dc} /></label>
    </div>
    <ArticlePicker {articles} label="Материал из инвентаря" bind:value={ingredient} />
    <div class="row">
      <input class="f qty" type="number" aria-label="Количество материала" min="1" max="9999" bind:value={quantity} />
      <button class="b" disabled={!ingredient || !quantity} onclick={addIngredient}>Добавить материал</button>
    </div>
    {#each editing.draft.materials ?? [] as material (material.article)}
      <div class="row">{nameOf(material.article)} ×{material.quantity}
        <button class="b ghost" onclick={() => {
          if (editing) editing.draft.materials = editing.draft.materials?.filter((m) => m.article !== material.article)
        }}>Убрать</button>
      </div>
    {/each}
    <div class="row">
      <button class="b primary" onclick={save} disabled={!editing.draft.name || !editing.draft.output || !editing.draft.tool || !(editing.draft.materialCost || editing.draft.materials?.length)}>Сохранить рецепт</button>
      <button class="b" onclick={() => (editing = undefined)}>Отмена</button>
    </div>
  {:else if recipe}
    {@const draft = recipe.draft}
    {@const reason = blocked(recipe)}
    <select class="f" aria-label="Рецепт" value={recipe.id} onchange={(e) => (selected = e.currentTarget.value)}>
      {#each groups as group (group.name)}
        <optgroup label={group.name}>
          {#each group.list as entry (entry.id)}<option value={entry.id}>{entry.draft.name}</option>{/each}
        </optgroup>
      {/each}
    </select>
    <div class="requirements">
      <div><b>Результат</b> {nameOf(draft.output)} ×{draft.quantity}</div>
      <div><b>Инструмент</b> {nameOf(draft.tool)}</div>
      <div><b>Работа</b> {spendTime(draft.minutes)}</div>
      {#if draft.dc != null}<div><b>Проверка</b> {abilityName(draft.ability)}, СЛ {draft.dc}</div>{/if}
      {#if draft.materialCost}<div><b>Сырьё</b> {money(draft.materialCost)}</div>{/if}
      {#each draft.materials as material (material.article)}
        <div><b>Материал</b> {nameOf(material.article)} ×{material.quantity}</div>
      {/each}
    </div>
    {#if reason}<span class="reason">{reason}</span>{/if}
    <div class="row">
      <button class="b primary" disabled={!!reason} onclick={() => craft(recipe)}>{!master && draft.minutes >= WORKDAY ? 'Попросить мастера' : 'Изготовить'}</button>
      {#if master}
        <button class="b" onclick={() => edit()}>Новый рецепт</button>
        {#if table.wikiCatalog && noArrows}<button class="b" title="Огненные, ледяные, ядовитые, серебряные и сигнальные стрелы, части для них и рецепты" onclick={() => addArrows(table, link)}>Набор «Особые стрелы»</button>{/if}
        {#if !recipe.id.startsWith('srd-')}
          <button class="b" onclick={() => edit(recipe)}>Править</button>
          <button class="b" onclick={() => send({ kind: 'removeRecipe', id: recipe.id })}>Удалить рецепт</button>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .book { display: grid; gap: 9px; padding-top: 10px; }
  .row, .fields { display: flex; flex-wrap: wrap; align-items: center; gap: 7px; }
  .fields label { flex: 1; min-width: 100px; font-size: 12px; color: var(--muted); }
  .fields :is(input, select) { width: 100%; }
  .qty { width: 70px; }
  .requirements { display: grid; grid-template-columns: repeat(auto-fit, minmax(210px, 1fr)); gap: 3px 10px; font-size: 13px; }
  .requirements b { color: var(--brass); font-weight: 600; margin-right: 4px; }
  .reason { font-size: 13px; color: #f0a8a0; }
</style>
