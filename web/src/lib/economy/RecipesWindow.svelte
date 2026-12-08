<!-- Окно «Книга рецептов»: кто мастерит и сама книга (макет: tpl-recipes). -->
<script lang="ts">
  import type { TableLink, TableState } from '../table/state.svelte'
  import RecipeBook from './RecipeBook.svelte'

  let { table, link }: { table: TableState; link: TableLink } = $props()
  const isMaster = $derived(!!table.me?.isMaster)
  // Мастер мастерит за любого готового героя, игрок — только за своих.
  const crafters = $derived(table.characters.filter((c) => !c.draft && c.sheet && (isMaster || c.owner === table.me?.id)))
  let pick = $state('')
  const hero = $derived(crafters.find((c) => c.id === pick) ?? crafters[0])
</script>

<div class="pad">
  {#if crafters.length}
    <label class="lbl">Мастерит
      <select class="f" value={hero?.id ?? ''} onchange={(e) => (pick = e.currentTarget.value)}>
        {#each crafters as c (c.id)}<option value={c.id}>{c.sheet.name || c.name}</option>{/each}
      </select>
    </label>
    {#if hero}{#key hero.id}<RecipeBook {hero} {table} {link} />{/key}{/if}
  {:else}
    <p class="none">{isMaster ? 'Нет готовых героев.' : 'У вас нет готового героя.'}</p>
  {/if}
</div>

<style>
  .pad { padding: 8px 10px 12px; }
  .lbl { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .none { color: var(--dim); text-align: center; margin: 24px 10px; }
</style>
