<!-- «Показать…»: картинка, статья или страница журнала — всем или выбранным
     игрокам. Остальным сервер ничего не отправляет. -->
<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { TableLink, TableState } from '../table/state.svelte'
  import { playersOf, shownTo } from './players'

  let { table, link, title, asset, article, page, onClose }: {
    table: TableState; link: TableLink; title: string
    /** Картинка медиатеки… */
    asset?: string
    /** …или статья; `page` — открытая страница записи журнала. */
    article?: string
    page?: { id: string; title: string }
    onClose: () => void
  } = $props()

  const players = $derived(playersOf(table))
  let picked = $state<string[]>([])
  let onlyPage = $state(false)
  let keep = $state(false)
  let said = $state('')
  const all = $derived(players.length > 0 && picked.length === players.length)

  function toggle(id: string) {
    picked = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id]
  }

  function show() {
    // «Всем» — и тем, кто войдёт позже.
    const to = all ? [] : [...picked]
    if (asset) link.send({ type: 'showImage', asset, to, keep })
    else if (article) link.send({ type: 'wikiShow', id: article, page: onlyPage && page ? page.id : null, to, keep })
    said = shownTo(table, to)
  }
</script>

<Modal title="Показать: {title}" width={440} {onClose}>
  <div class="who">
    <button class="b sm" class:on={all} aria-pressed={all} onclick={() => (picked = all ? [] : players.map((p) => p.id))} disabled={!players.length}>Всем</button>
    {#each players as p (p.id)}
      <button class="b sm" class:on={picked.includes(p.id)} aria-pressed={picked.includes(p.id)} onclick={() => toggle(p.id)}>{p.label}</button>
    {/each}
  </div>
  {#if !players.length}<p class="note">Игроков в этом мире пока нет.</p>{/if}
  {#if page}
    <label class="c"><input type="checkbox" bind:checked={onlyPage} />только страницу «{page.title || 'Без названия'}»</label>
  {/if}
  <div class="go">
    <button class="b primary" disabled={!picked.length} onclick={show}>Показать</button>
    <label class="c"><input type="checkbox" bind:checked={keep} />оставить в журнале игрока</label>
  </div>
  {#if said}<div class="say" role="status">{said}</div>{/if}
</Modal>

<style>
  .who { display: flex; flex-wrap: wrap; gap: 6px; }
  .go { display: flex; align-items: center; gap: 10px; }
  .go .b { flex: 1; }
  .c { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; color: var(--muted); }
  .say { padding: 7px 10px; border-left: 2px solid var(--brass); background: #0005; font-size: 13px; }
</style>
