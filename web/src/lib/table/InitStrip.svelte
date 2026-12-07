<!-- Лента инициативы (экраны 3 и 5): раунд, порядок, чей ход; мастер ведёт очередь,
     игрок в свой ход жмёт «Конец хода». Хиты врагов игроки видят словом. -->
<script lang="ts">
  import { lifeStatus } from './battle'
  import Icon from '../ui/Icon.svelte'
  import Medallion from '../hero/Medallion.svelte'
  import type { TableLink, TableState } from './state.svelte'

  let { table, link, isMaster, onSelect }: { table: TableState; link: TableLink; isMaster: boolean; onSelect: (id: string) => void } = $props()

  const c = $derived(table.combat)
  const movement = $derived(table.turnMovement)
  const rows = $derived(
    (c?.order ?? [])
      .map((x) => ({ x, t: table.tokens.find((t) => t.id === x.token) }))
      .filter((r) => !!r.t),
  )
  const currentHero = $derived(table.tokens.find(t => t.id === c?.turn)?.character)
  const myTurn = $derived(table.tokens.some((t) => t.id === c?.turn && table.canMove(t)))
</script>

{#if c && c.sceneId === table.scene?.id}
  <div class="init">
    <div class="rd">раунд<b>{c.round}</b></div>
    {#each rows as { x, t } (x.token)}
      {@const hero = table.hero(t!.character)}
      {@const foe = !t!.owner && !t!.character}
      <button class="ic" class:cur={c.turn === x.token} class:hid={t!.hidden} onclick={() => onSelect(x.token)} title={t!.name}>
        <span class="ini">{x.initiative}</span>
        <span class="medw" class:foe>
          <Medallion portrait={hero?.portrait} color={t!.color} name={t!.name} {link} size={c.turn === x.token ? 50 : 40} ring={foe ? '#7a2a1f' : undefined} />
        </span>
        <span class="nm">{t!.name}{t!.owner && t!.owner === table.me?.id ? ' (вы)' : ''}</span>
        {#if lifeStatus(t!)}
          <span class="word">{lifeStatus(t!)}</span>
        {:else if t!.hp && t!.hp.max > 0}
          <span class="hpl"><i style="width:{Math.round((100 * t!.hp.current) / t!.hp.max)}%"></i></span>
        {:else if t!.health}
          <span class="word">{t!.health}</span>
        {/if}
      </button>
    {/each}
    {#if c.deathSaveAvailable && currentHero && (isMaster || myTurn)}
      <button class="b ember next" onclick={() => currentHero && link.send({ type: 'sheetRoll', id: currentHero, roll: { kind: 'deathSave' }, audience: { kind: 'public' } })}>Спасбросок от смерти · d20</button>
    {/if}
    {#if movement && movement.limit > 0}
      <div class="ctl stride">
        <span class="stride-left" aria-live="polite" title="Остаток перемещения">{movement.remaining} из {movement.limit} фт</span>
        <button class="b ghost next" disabled={movement.dashed || movement.limit === 0} aria-pressed={movement.dashed}
          onclick={() => link.send({ type: 'dash', token: movement.token })}>Рывок</button>
      </div>
    {/if}
    {#if isMaster}
      <div class="ctl">
        <button class="b gold next" onclick={() => link.send({ type: 'nextTurn' })}>След. ход →</button>
        <div class="row">
          <button class="b ghost sq" onclick={() => link.send({ type: 'rollInitiative' })} title="Бросить инициативу за всех заново"><Icon name="dice" size={15} /></button>
          <button class="b ghost sq" onclick={() => link.send({ type: 'progress', action: { kind: 'previewReward' } })} title="Завершить бой"><Icon name="close" size={15} /></button>
        </div>
      </div>
    {:else if myTurn}
      <button class="b ember next" onclick={() => link.send({ type: 'nextTurn' })}>Конец хода</button>
    {/if}
  </div>
{/if}

<style>
  .init {
    position: absolute; left: 50%; top: 12px; transform: translateX(-50%); z-index: 4; display: flex; align-items: flex-end; gap: 12px; padding: 10px 34px 12px; max-width: calc(100% - 40px); overflow-x: auto;
    background: linear-gradient(#2a1f17, #17110d); clip-path: polygon(0 0, 100% 0, 97% 50%, 100% 100%, 0 100%, 3% 50%); filter: drop-shadow(0 6px 10px #000);
  }
  .rd { text-align: center; font: 12px/1.1 var(--serif); color: var(--muted); font-variant: small-caps; padding-right: 6px; }
  .rd b { display: block; font-size: 26px; color: var(--brass-hi); font-weight: normal; }
  .ic { display: flex; flex-direction: column; align-items: center; gap: 5px; width: 60px; position: relative; background: none; border: 0; padding: 0; cursor: pointer; color: var(--text); flex: none; }
  .ic .medw.foe :global(.med) { --ring: #8e2a20; }
  .ic.cur :global(.med) { box-shadow: 0 0 0 2px #120d09, 0 0 0 4px var(--brass-hi), 0 0 0 5px #000, 0 0 22px 4px rgba(240, 160, 70, .55); }
  .ic .nm { font-size: 11px; color: var(--muted); white-space: nowrap; max-width: 64px; overflow: hidden; text-overflow: ellipsis; }
  .ic.cur .nm { color: var(--brass-hi); }
  .ic.hid { opacity: .45; }
  .ini { position: absolute; top: -5px; right: 3px; min-width: 18px; height: 18px; padding: 0 3px; border-radius: 9px; background: #0c0907; border: 1px solid var(--seam2); font-size: 10.5px; display: grid; place-items: center; color: var(--brass-hi); z-index: 1; }
  .hpl { width: 40px; height: 3px; border-radius: 2px; background: #2a0f0b; }
  .hpl i { display: block; height: 100%; border-radius: 2px; background: var(--blood-hi); }
  .word { font-size: 10px; color: #d08070; }
  .ctl { display: flex; flex-direction: column; gap: 4px; align-self: center; margin-left: 4px; }
  .ctl .row { display: flex; justify-content: center; }
  .stride { align-items: center; flex: none; }
  .stride-left { color: var(--brass-hi); font: 14px var(--serif); white-space: nowrap; }
  .next { height: 30px; padding: 0 12px; font-size: 14px; align-self: center; }
</style>
