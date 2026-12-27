<!-- Кнопка из разметки системы. Если ей нужен ввод (сколько, кому, какое
     заклинание), сначала раскрывается маленькая форма. -->
<script lang="ts">
  import { both } from '../i18n/screen'
  import type { SheetButton } from '../protocol/SheetButton'
  import { get, render, tr, type Scope } from './layout'

  let { button, scope, disabled = false, heroes, onSend }: {
    button: SheetButton
    scope: Scope
    disabled?: boolean
    /** Другие персонажи мира — для выбора «кому». */
    heroes: { id: string; name: string }[]
    onSend: (input?: unknown) => void
  } = $props()

  let open = $state(false)
  let value = $state<string>('')
  let filter = $state('')

  const input = $derived(button.input)
  const max = $derived(input?.max ? Number(render(input.max, scope)) || undefined : undefined)
  const options = $derived.by(() => {
    if (!input || input.kind !== 'choice') return []
    const all = input.options === 'heroes' ? heroes.map((h) => ({ id: h.id, name: h.name, hint: '' }))
      : input.options.startsWith('row.') ? ((get(scope.row, input.options.slice(4)) ?? []) as { id: string; name: string; hint?: string }[])
      : input.options.startsWith('list:') ? (scope.lists?.[input.options.slice(5)] ?? []) as { id: string; name: string; hint?: string }[] : []
    const q = filter.trim().toLowerCase()
    return (q ? all.filter((o) => both(o.name).toLowerCase().includes(q)) : all).slice(0, 200)
  })

  function start() {
    if (!input) return onSend()
    value = input.kind === 'number' ? String(max ?? 1) : ''
    filter = ''
    open = true
  }

  function ok() {
    if (!input) return
    const v = input.kind === 'number' ? Math.max(1, Math.min(max ?? Infinity, Math.floor(Number(value) || 0))) : value
    if (input.kind !== 'number' && !String(v).trim()) return
    open = false
    onSend(v)
  }
</script>

<span class="wrap">
  <button class="b sm" {disabled} onclick={start}>{render(button.label, scope)}</button>
  {#if open && input}
    <div class="ask" role="dialog" aria-label={tr(input.label, scope.lang)}>
      <span class="l">{tr(input.label, scope.lang)}</span>
      {#if input.kind === 'number'}
        <input class="f" type="number" min="1" max={max} bind:value onkeydown={(e) => e.key === 'Enter' && ok()} />
      {:else if input.kind === 'text'}
        <input class="f" type="text" maxlength="64" bind:value onkeydown={(e) => e.key === 'Enter' && ok()} />
      {:else}
        {#if input.options !== 'heroes' && !input.options.startsWith('row.')}<input class="f" type="search" placeholder="Поиск…" bind:value={filter} />{/if}
        <select class="f" bind:value size={Math.min(8, Math.max(2, options.length))}>
          {#each options as o (o.id)}<option value={o.id}>{o.name}{o.hint ? ` · ${o.hint}` : ''}</option>{/each}
        </select>
        {#if !options.length}<span class="l">Выбирать не из чего.</span>{/if}
      {/if}
      <span class="row">
        <button class="b sm primary" onclick={ok}>Готово</button>
        <button class="b sm ghost" onclick={() => (open = false)}>Отмена</button>
      </span>
    </div>
  {/if}
</span>

<style>
  .wrap { display: contents; }
  .ask { flex-basis: 100%; order: 10; display: flex; flex-direction: column; gap: 4px; padding: 8px; margin-top: 4px; background: #0006; border: 1px solid var(--line); border-radius: 5px; }
  .l { font-size: 12px; color: var(--muted); }
  .row { display: flex; gap: 4px; justify-content: flex-end; }
  select { height: auto; padding: 3px 5px; background-image: none; }
</style>
