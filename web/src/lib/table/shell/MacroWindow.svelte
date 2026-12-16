<!-- Макрос хотбара (макет table-real-games.html): имя и шаги по порядку. -->
<script lang="ts">
  import Modal from '../../ui/Modal.svelte'
  import Icon from '../../ui/Icon.svelte'
  import { MAX_STEPS, actorOf, choices, stepIntent, type MacroSlot, type MacroStep } from './macro'
  import type { Play } from './play.svelte'

  let { play, slot, onSave, onClose }: { play: Play; slot: MacroSlot; onSave: (s: MacroSlot) => void; onClose: () => void } = $props()

  const KINDS: [MacroStep['kind'], string][] = [['action', 'Действие'], ['attack', 'Атака'], ['roll', 'Бросок'], ['say', 'Сообщение']]
  // svelte-ignore state_referenced_locally
  let name = $state(slot.name)
  // svelte-ignore state_referenced_locally
  let steps = $state<MacroStep[]>(slot.steps.map((s) => ({ ...s })))
  let checked = $state<string[] | null>(null)

  const who = $derived(actorOf(play, slot.hero))
  const lists = $derived(choices(play, slot.hero))
  $effect(() => {
    if (who.hero) play.requestActs(who.hero)
    const stat = who.hero ? null : who.token?.stat
    if (stat && !play.table.wikiCache[`monster/${stat}`]) play.link.send({ type: 'wikiOpen', id: `monster/${stat}` })
  })

  const empty = (kind: MacroStep['kind']): MacroStep => (kind === 'roll' || kind === 'say' ? { kind, text: '' } : { kind, id: '', name: '' })
  function touch() {
    checked = null
  }
  function choose(i: number, id: string) {
    const s = steps[i]
    if (s.kind !== 'action' && s.kind !== 'attack') return
    const from = s.kind === 'action' ? lists.actions : lists.attacks
    steps[i] = { kind: s.kind, id, name: from.find((x) => x.id === id)?.name ?? s.name }
    touch()
  }
  function add() {
    steps.push(empty(lists.actions.length ? 'action' : lists.attacks.length ? 'attack' : 'roll'))
    touch()
  }
  function check() {
    checked = steps.map((s) => {
      const r = stepIntent(play, slot.hero, s)
      return 'error' in r ? r.error : ''
    })
  }
  /** Шаг без выбора сохранять незачем. */
  const ready = $derived(!!name.trim() && steps.length > 0 && steps.every((s) => ('text' in s ? s.text.trim() : s.id)))
</script>

<Modal title="Макрос" width={520} {onClose}>
  <input class="f" bind:value={name} maxlength="40" placeholder="Название: ярость и удар" aria-label="Название макроса" />
  <p class="dim">{who.hero ? `Для героя «${play.table.character(who.hero)?.name ?? ''}».` : `Для токена, который выделен при запуске.${who.token ? ` Сейчас это «${who.token.name}».` : ' Выделите токен, чтобы выбрать его атаки.'}`}</p>
  {#each steps as s, i (i)}
    <div class="row">
      <span class="n">{i + 1}</span>
      <select class="f k" aria-label="Что делает шаг {i + 1}" value={s.kind} onchange={(e) => { steps[i] = empty(e.currentTarget.value as MacroStep['kind']); touch() }}>
        {#each KINDS as [k, t] (k)}<option value={k}>{t}</option>{/each}
      </select>
      {#if s.kind === 'action' || s.kind === 'attack'}
        {@const from = s.kind === 'action' ? lists.actions : lists.attacks}
        <select class="f grow" aria-label={s.kind === 'action' ? 'Действие' : 'Атака'} value={s.id} onchange={(e) => choose(i, e.currentTarget.value)}>
          <option value="" disabled>{from.length ? 'Выберите…' : s.kind === 'action' ? 'Действий нет' : 'Атак нет'}</option>
          {#if s.id && !from.some((x) => x.id === s.id)}<option value={s.id}>{s.name}</option>{/if}
          {#each from as x (x.id)}<option value={x.id}>{x.name}{s.kind === 'attack' ? ' · по выбранной цели' : ''}</option>{/each}
        </select>
      {:else}
        <input class="f grow" bind:value={s.text} oninput={touch} maxlength={s.kind === 'roll' ? 80 : 300} placeholder={s.kind === 'roll' ? '1d6+3 # огонь' : 'За горы!'} aria-label={s.kind === 'roll' ? 'Формула броска' : 'Текст сообщения'} />
      {/if}
      <button class="b sm sq" title="Убрать шаг" aria-label="Убрать шаг {i + 1}" onclick={() => { steps.splice(i, 1); touch() }}><Icon name="close" size={13} /></button>
    </div>
    {#if checked}<p class="res" class:bad={!!checked[i]}>{checked[i] || 'Готов к запуску.'}</p>{/if}
  {/each}
  <p class="dim">Если шаг не удался, макрос останавливается и говорит почему. Заклинания с областью и несколькими целями запускайте отдельно.</p>
  {#snippet foot()}
    <button class="b" disabled={steps.length >= MAX_STEPS} onclick={add}>+ Шаг</button>
    <span class="sp"></span>
    <button class="b" disabled={!steps.length} onclick={check}>Проверить</button>
    <button class="b primary" disabled={!ready} onclick={() => onSave({ ...slot, name: name.trim(), steps: $state.snapshot(steps) })}>Сохранить</button>
  {/snippet}
</Modal>

<style>
  .row { display: flex; align-items: center; gap: 6px; margin-top: 6px; }
  .n { width: 14px; color: var(--dim); text-align: right; }
  .k { width: 122px; flex: none; }
  .grow { flex: 1; min-width: 0; }
  .dim { color: var(--dim); font-size: 12px; margin: 8px 0 0; }
  .res { margin: 2px 0 0 20px; font-size: 12px; color: var(--ok); }
  .res.bad { color: #ffb09c; }
  .sp { flex: 1; }
</style>
