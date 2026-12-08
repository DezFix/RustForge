<!-- Статья вики (журнал, компендиум, предмет) в плавающем окне. -->
<script lang="ts">
  import ArticlePage from '../../wiki/ArticlePage.svelte'
  import type { Area } from '../../protocol/Area'
  import type { MonsterToken } from '../../protocol/MonsterToken'
  import type { TableLink, TableState } from '../state.svelte'

  let {
    id,
    table,
    link,
    isMaster,
    onOpen,
    onEdit,
    onTemplate,
    onToken,
    onSheet,
  }: {
    id: string
    table: TableState
    link: TableLink
    isMaster: boolean
    onOpen: (id: string) => void
    onEdit?: (id: string) => void
    onTemplate: (area: Area, label: string, spell?: string) => void
    onToken?: (t: MonsterToken) => void
    onSheet?: (id: string) => void
  } = $props()

  const article = $derived(table.wikiCache[id])
  $effect(() => {
    if (!table.wikiCache[id]) link.send({ type: 'wikiOpen', id })
  })
</script>

<div class="aw">
  {#if article}
    <ArticlePage {article} {table} {link} {isMaster} {onOpen} onEdit={isMaster && onEdit ? () => onEdit(id) : undefined} {onTemplate} {onToken} {onSheet} />
  {:else}
    <p class="wait">Открываем статью…</p>
  {/if}
</div>

<style>
  .aw { min-height: 100%; }
  .wait { text-align: center; color: var(--dim); margin-top: 30px; }
</style>
