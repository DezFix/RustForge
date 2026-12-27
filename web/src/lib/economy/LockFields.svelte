<!-- Свойства замка: сложность и ловушка. Видит и меняет только мастер. -->
<script lang="ts">
  import type { Lock } from '../protocol/dnd5e/Lock'
  import type { LockTarget } from '../protocol/dnd5e/LockTarget'
  import type { TableLink } from '../table/state.svelte'

  let { target, lock, link }: { target: LockTarget; lock?: Lock; link: TableLink } = $props()
  const now = $derived(lock ?? { dc: 15, needle: false, found: false })
  const LEVELS = [{ dc: 10, name: 'Простой 10' }, { dc: 15, name: 'Обычный 15' }, { dc: 20, name: 'Сложный 20' }]
  const save = (patch: Partial<Lock>) => link.send({ type: 'setLock', target, lock: { ...now, ...patch } })
</script>

<div class="lock">
  <span class="lab">Сложность замка</span>
  <div class="seg">
    {#each LEVELS as l (l.dc)}<button type="button" class="b sm" class:on={now.dc === l.dc} onclick={() => save({ dc: l.dc })}>{l.name}</button>{/each}
  </div>
  <label><span class="lab">Ловушка в замке</span>
    <select class="f" value={now.needle ? 'needle' : ''} onchange={(e) => save({ needle: !!e.currentTarget.value, found: false })}>
      <option value="">Нет</option>
      <option value="needle">Отравленная игла</option>
    </select>
  </label>
  {#if now.needle}<p>Бьёт того, кто откроет не ключом: спасбросок Телосложения СЛ 11, 1к10 яда и отравление на час, при успехе половина.{now.found ? ' Герои её нашли.' : ''}</p>{/if}
</div>

<style>
  .lock { display: flex; flex-direction: column; gap: 6px; margin: 6px 0; }
  .seg { display: flex; gap: 5px; }
  .seg .b { flex: 1; padding: 0 4px; }
  p { margin: 0; color: var(--dim); font-size: 12px; }
</style>
