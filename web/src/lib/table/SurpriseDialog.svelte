<!-- «С внезапностью…»: кого застигли врасплох до начала боя. Они бросают
     инициативу с помехой, хода не теряют (редакция 2024). -->
<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { Token } from '../protocol/Token'
  import { lifeStatus } from './battle'
  import { dispositionOf } from './board/tokens'
  import type { TableLink, TableState } from './state.svelte'

  let { table, link, group, onClose }: { table: TableState; link: TableLink; group: boolean; onClose: () => void } = $props()
  const list = $derived(table.tokens.filter((t) => !lifeStatus(t)))
  let late = $state<string[]>([])

  const side = (d: string) => list.filter((t) => dispositionOf(t) === d).map((t) => t.id)
  const toggle = (t: Token) => (late = late.includes(t.id) ? late.filter((x) => x !== t.id) : [...late, t.id])
  function start() {
    if (table.scene) link.send({ type: 'startCombat', sceneId: table.scene.id, group, surprised: [...late] })
    onClose()
  }
</script>

<Modal title="Начать бой" width={440} {onClose}>
  <p class="note">Застигнутые врасплох бросают инициативу с помехой. Хода они не теряют.</p>
  <div class="row">
    <button class="b sm" onclick={() => (late = side('hostile'))}>Все враги врасплох</button>
    <button class="b sm" onclick={() => (late = side('friendly'))}>Все герои врасплох</button>
    <button class="b sm ghost" onclick={() => (late = [])}>Сбросить</button>
  </div>
  <div class="list">
    {#each list as t (t.id)}
      <label><span class="dot" style:border-color={dispositionOf(t) === 'hostile' ? '#a8554a' : '#5fb36a'}>{t.name.slice(0, 1)}</span>
        <span class="nm">{t.name}</span><input type="checkbox" checked={late.includes(t.id)} onchange={() => toggle(t)} /> врасплох</label>
    {:else}
      <p class="note">На сцене некому сражаться.</p>
    {/each}
  </div>
  {#snippet foot()}
    <button class="b ghost" onclick={onClose}>Отмена</button>
    <button class="b primary" disabled={!list.length} onclick={start}>Бросить инициативу</button>
  {/snippet}
</Modal>

<style>
  .row { display: flex; flex-wrap: wrap; gap: 4px; }
  label { display: flex; align-items: center; gap: 8px; padding: 5px 0; border-bottom: 1px solid var(--line); cursor: pointer; font-size: 13px; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .dot { width: 26px; height: 26px; border: 2px solid; border-radius: 50%; display: grid; place-items: center; font-weight: 600; flex: none; }
</style>
