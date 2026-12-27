<!-- «Ремесло» в инвентаре героя: рецепты мира и SRD, что уже есть в сумке и
     чего не хватает. Работу на целые дни игрок просит у мастера. -->
<script lang="ts">
  import { both } from '../i18n/screen'
  import type { Character } from '../hero/character'
  import { findItem } from '../hero/srd'
  import ItemArt from '../hero/ItemArt.svelte'
  import type { Recipe } from '../protocol/dnd5e/Recipe'
  import type { TableLink, TableState } from '../table/state.svelte'
  import { confirmAction } from '../ui/ask.svelte'
  import { WORKDAY, countOf, lacking } from './craft'
  import { money, spendTime } from './money'

  let { hero, table, link }: { hero: Character; table: TableState; link: TableLink } = $props()
  const LIMIT = 60
  const isMaster = $derived(!!table.me?.isMaster)
  let only = $state(false)
  let query = $state('')
  const nameOf = (article: string) =>
    table.wikiCatalog?.find((a) => a.id === article)?.title ?? findItem(article.replace(/^item\//, ''))?.name ?? article
  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  const rows = $derived.by(() => {
    const q = query.trim().toLowerCase()
    return table.recipes
      .map((r) => ({ r, no: lacking(hero, r, nameOf), own: !r.id.startsWith('srd-'), tool: countOf(hero, r.draft.tool) > 0 }))
      .filter((x) => (!only || !x.no) && (!q || both(x.r.draft.name).toLowerCase().includes(q)))
      .sort((a, b) => Number(!!a.no) - Number(!!b.no) || Number(b.own) - Number(a.own) || Number(b.tool) - Number(a.tool) || a.r.draft.name.localeCompare(b.r.draft.name, 'ru'))
  })
  const parts = (r: Recipe) => [
    nameOf(r.draft.tool).toLowerCase(),
    ...r.draft.materials.map((m) => `${nameOf(m.article)} ${countOf(hero, m.article)}/${m.quantity}`),
    r.draft.materialCost ? money(r.draft.materialCost) : '',
    spendTime(r.draft.minutes),
  ].filter(Boolean).join(' · ')

  async function make(r: Recipe) {
    const long = r.draft.minutes >= WORKDAY
    if (long && !isMaster) return link.send({ type: 'economy', action: { kind: 'askCraft', hero: hero.id, recipe: r.id } })
    if (long && !(await confirmAction(`Изготовить «${r.draft.name}»? Работа займёт ${spendTime(r.draft.minutes)}: календарь сдвинется у всей группы.`, 'Изготовить'))) return
    link.send({ type: 'economy', action: { kind: 'craft', hero: hero.id, recipe: r.id } })
  }
</script>

{#if !table.economyActive}
  <p class="dim">Ремесло выключено: мастер включает «Экономику мира» в параметрах.</p>
{:else}
  <div class="tools">
    <input class="f" placeholder="Поиск рецепта" bind:value={query} />
    <label><input type="checkbox" bind:checked={only} /> только то, что могу сделать</label>
  </div>
  {#each rows.slice(0, LIMIT) as { r, no } (r.id)}
    <div class="it">
      <ItemArt {link} seed={r.draft.output} name={r.draft.name} size={34} />
      <div class="m">{r.draft.name}{r.draft.quantity > 1 ? ` ×${r.draft.quantity}` : ''}<small>{parts(r)}</small>{#if no}<small class="no">{no}</small>{/if}</div>
      <button class="b sm" class:primary={!no} disabled={!!no} title={no || undefined} onclick={() => make(r)}>
        {r.draft.minutes >= WORKDAY && !isMaster ? 'Попросить мастера' : 'Создать'}</button>
    </div>
  {:else}<p class="dim">{only ? 'Сейчас сделать нечего: не хватает инструментов, монет или материалов.' : 'Рецептов нет.'}</p>{/each}
  {#if rows.length > LIMIT}<p class="dim">И ещё {rows.length - LIMIT}: уточните поиск.</p>{/if}
{/if}

<style>
  .tools { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 6px; font-size: 12.5px; }
  .tools .f { flex: 1; min-width: 130px; }
  .it { display: flex; align-items: center; gap: 8px; padding: 6px 0; border-top: 1px solid #ffffff10; font-size: 13px; }
  .m { flex: 1; min-width: 0; }
  small { display: block; color: var(--muted); font-size: 11.5px; }
  .no { color: #ffb09c; }
  .dim { color: var(--dim); font-size: 12.5px; }
</style>
