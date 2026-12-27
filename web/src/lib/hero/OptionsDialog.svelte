<!-- «Не выбрано: метамагия, 2» → «Выбрать»: варианты умений готового героя.
     Недостающее добирают в любое время вне боя, прежнее меняют по правилам. -->
<script lang="ts">
  import Modal from '../ui/Modal.svelte'
  import type { TableLink } from '../table/state.svelte'
  import type { Character } from './character'
  import OptionPicker from './steps/OptionPicker.svelte'

  let { c, link, isMaster, onClose }: { c: Character; link: TableLink; isMaster: boolean; onClose: () => void } = $props()
  // svelte-ignore state_referenced_locally
  let value = $state<Record<string, string[]>>({ ...(c.sheet.options ?? {}) })
  const changed = $derived(JSON.stringify(value) !== JSON.stringify(c.sheet.options ?? {}))

  function save() {
    link.send({ type: 'chooseOptions', id: c.id, options: value })
    onClose()
  }
</script>

<Modal title="Варианты умений · {c.sheet.name}" width={860} {onClose}>
  <div class="in">
    <OptionPicker hero={c.sheet} {value} sheet={isMaster ? undefined : c.sheet} onChange={(v) => (value = v)} />
  </div>
  {#snippet foot()}
    <button class="b" onclick={onClose}>Отмена</button>
    <button class="b primary" disabled={!changed} onclick={save}>Сохранить</button>
  {/snippet}
</Modal>

<style>
  .in { max-height: 66vh; overflow-y: auto; padding-right: 6px; }
</style>
