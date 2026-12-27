<!-- Строка листа готового героя: «Не выбрано: метамагия, 2» с кнопкой «Выбрать».
     Когда всё выбрано, остаётся, только если что-то можно сменить после отдыха. -->
<script lang="ts">
  import type { TableLink } from '../table/state.svelte'
  import type { Character } from './character'
  import OptionsDialog from './OptionsDialog.svelte'
  import { optionCount, optionGroups, optionsMissing, optionSwaps } from './srd'

  let { c, link, isMaster, inCombat }: { c: Character; link: TableLink; isMaster: boolean; inCombat: boolean } = $props()
  const missing = $derived(optionsMissing(c.sheet))
  const swap = $derived(optionGroups.filter((g) => optionCount(c.sheet, g) > 0 && optionSwaps(c.sheet, g, false) > 0))
  let open = $state(false)
</script>

{#if missing.length || swap.length}
  <div class="opt" class:todo={missing.length > 0}>
    <span>{missing.length ? `Не выбрано: ${missing.map((m) => `${m.group.name.toLowerCase()}, ${m.left}`).join(' · ')}`
      : `Можно сменить: ${swap.map((g) => g.name.toLowerCase()).join(' · ')}`}</span>
    <button class="b sm" class:primary={missing.length > 0} disabled={inCombat && !isMaster} title={inCombat && !isMaster ? 'Варианты умений выбирают вне боя' : undefined}
      onclick={() => (open = true)}>{missing.length ? 'Выбрать' : 'Сменить'}</button>
  </div>
{/if}
{#if open}<OptionsDialog {c} {link} {isMaster} onClose={() => (open = false)} />{/if}

<style>
  .opt { display: flex; align-items: center; gap: 8px; margin: 6px 8px; padding: 5px 10px; border: 1px solid var(--line); border-radius: 4px; font-size: 13px; color: var(--muted); }
  .opt.todo { border: 1px dashed var(--accent); color: var(--text); }
  .opt span { flex: 1; }
</style>
