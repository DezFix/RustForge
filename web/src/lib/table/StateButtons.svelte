<!-- Значки состояний токена: у мастера щелчок включает и снимает. Истощение
     прибавляет уровень, а засада снимается щелчком по «Невидим». -->
<script lang="ts">
  import type { Token } from '../protocol/Token'
  import { EXHAUSTION, exhaustionOf, hiding, setExhaustion, stealthOf } from './combat'
  import { TOKEN_STATES, hex } from './conditions'
  import type { TableLink, TableState } from './state.svelte'

  let { token, table, link, disabled = false }: { token: Token; table: TableState; link: TableLink; disabled?: boolean } = $props()
  const level = $derived(exhaustionOf(token))
  const hidden = $derived(hiding(token))
  const stealth = $derived(stealthOf(table, token))

  const on = (id: string) => token.conditions.includes(id) || (id === 'invisible' && hidden)
  function title(id: string, name: string) {
    if (id === EXHAUSTION && level) return `${name}: ${level} / 6. Щелчок — ещё уровень`
    if (id === 'invisible' && hidden) return `Прячется${stealth === undefined ? '' : ` · ${stealth}`}. Щелчок — обнаружен`
    return name
  }
  function press(id: string) {
    if (id === EXHAUSTION && table.gameSystem?.id === 'dnd5e') return void setExhaustion(link, token, level + 1)
    if (id === 'invisible' && hidden) return link.send({ type: 'battle', action: { kind: 'effect', token: token.id, condition: id, rounds: 0 } })
    link.send({ type: 'setCondition', id: token.id, condition: id, on: !token.conditions.includes(id) })
  }
</script>

{#each TOKEN_STATES as c (c.id)}
  <button class="st" class:on={on(c.id)} style="--c:{hex(c.color)}" {disabled} title={title(c.id, c.name)} aria-label={c.name} aria-pressed={on(c.id)} onclick={() => press(c.id)}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d={c.path} /></svg>
    {#if c.id === EXHAUSTION && level}<i>{level}</i>{:else if c.id === 'invisible' && stealth !== undefined}<i>{stealth}</i>{/if}
  </button>
{/each}

<style>
  .st { position: relative; width: 30px; height: 30px; display: grid; place-items: center; background: #0006; border: 1px solid var(--line); border-radius: 50%; color: var(--dim); cursor: pointer; padding: 0; }
  .st.on { color: var(--c); border-color: var(--c); }
  .st:disabled { cursor: default; }
  svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
  i { position: absolute; right: -5px; top: -5px; min-width: 14px; padding: 0 2px; border-radius: 7px; background: var(--c); color: #160f0a; font: 700 10.5px/14px var(--sans); text-align: center; }
</style>
