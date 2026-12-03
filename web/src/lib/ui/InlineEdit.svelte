<!-- Текст, который правится по месту: двойной клик или кнопка-карандаш. -->
<script lang="ts">
  import { tick } from 'svelte'
  import Icon from './Icon.svelte'

  let {
    value,
    onSave,
    max = 60,
    editing = $bindable(false),
    pencil = true,
  }: { value: string; onSave: (v: string) => void; max?: number; editing?: boolean; pencil?: boolean } = $props()

  let draft = $state('')
  let input = $state<HTMLInputElement>()

  $effect(() => {
    if (editing) {
      draft = value
      tick().then(() => input?.select())
    }
  })

  function commit() {
    const v = draft.trim()
    editing = false
    if (v && v !== value) onSave(v)
  }
</script>

{#if editing}
  <input
    class="ie"
    bind:this={input}
    bind:value={draft}
    maxlength={max}
    onblur={commit}
    onkeydown={(e) => {
      if (e.key === 'Enter') commit()
      if (e.key === 'Escape') editing = false
    }}
  />
{:else}
  <span class="txt" role="button" tabindex="-1" ondblclick={() => (editing = true)}>{value}</span>
  {#if pencil}<button class="pen" onclick={() => (editing = true)} title="Переименовать"><Icon name="edit" size={14} /></button>{/if}
{/if}

<style>
  .ie { font: inherit; color: inherit; background: rgba(0, 0, 0, .35); border: 0; border-bottom: 1px solid var(--accent); outline: none; padding: 0 4px; width: 100%; min-width: 0; letter-spacing: inherit; font-variant: inherit; }
  .pen { background: none; border: 0; color: var(--dim); cursor: pointer; padding: 2px; vertical-align: middle; opacity: .6; }
  .pen:hover { color: var(--accent); opacity: 1; }
</style>
