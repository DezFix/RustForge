<!-- «Границы и вуали»: темы, о которых договорились. Добавляет любой,
     имя автора не сохраняется и никому не показывается. -->
<script lang="ts">
  import Icon from '../../ui/Icon.svelte'
  import type { BoundaryKind } from '../../protocol/BoundaryKind'
  import type { TableLink, TableState } from '../state.svelte'

  let { table, link }: { table: TableState; link: TableLink } = $props()
  let text = $state('')
  const isMaster = $derived(!!table.me?.isMaster)
  // Сначала границы: они строже.
  const list = $derived([...table.boundaries].sort((a, b) => Number(a.kind === 'veil') - Number(b.kind === 'veil')))

  function add(level: BoundaryKind) {
    const t = text.trim()
    if (!t) return
    link.send({ type: 'boundary', action: { kind: 'add', text: t, level } })
    text = ''
  }
</script>

<div class="pad">
  {#each list as b (b.id)}
    <div class="row">
      <span class="tag" class:sys={b.kind === 'line'}>{b.kind === 'line' ? 'Граница' : 'Вуаль'}</span>
      <span class="t" translate="no">{b.text}</span>
      <span class="dim">{b.kind === 'line' ? 'в игре не бывает' : 'только за кадром'}</span>
      {#if isMaster}<button class="b ghost sq" title="Убрать тему" aria-label="Убрать тему «{b.text}»" onclick={() => link.send({ type: 'boundary', action: { kind: 'remove', id: b.id } })}><Icon name="close" size={13} /></button>{/if}
    </div>
  {:else}
    <p class="dim">Тем пока нет.</p>
  {/each}
  <form class="row add" onsubmit={(e) => { e.preventDefault(); add('line') }}>
    <input class="f" bind:value={text} maxlength="120" placeholder="Тема…" aria-label="Тема" />
    <button class="b sm" disabled={!text.trim()}>Граница</button>
    <button class="b sm" type="button" disabled={!text.trim()} onclick={() => add('veil')}>Вуаль</button>
  </form>
  <p class="dim">Граница — этого в игре не бывает. Вуаль — только за кадром. Добавить тему может каждый: имя не сохраняется и мастеру не видно.</p>
</div>

<style>
  .pad { padding: 10px; display: flex; flex-direction: column; gap: 6px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .t { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .add { margin-top: 4px; padding-top: 8px; border-top: 1px solid var(--line); gap: 6px; }
  .add .f { flex: 1; min-width: 0; }
  .dim { color: var(--dim); font-size: 12px; margin: 0; }
</style>
