<!-- Макрос хотбара (макеты table-real-games.html и forge-auras-traders.html):
     шаги по порядку, всё выбирается кнопками — команд и формул здесь нет. -->
<script lang="ts">
  import Modal from '../../ui/Modal.svelte'
  import Icon, { type IconName } from '../../ui/Icon.svelte'
  import MacroRoll from './MacroRoll.svelte'
  import { MAX_STEPS, actorOf, choices, stepIntent, type MacroSlot, type MacroStep } from './macro'
  import type { Play } from './play.svelte'

  let { play, slot, onSave, onClose }: { play: Play; slot: MacroSlot; onSave: (s: MacroSlot) => void; onClose: () => void } = $props()

  const KINDS: Record<MacroStep['kind'], [string, IconName]> = { attack: ['Атака', 'sword'], action: ['Действие', 'bolt'], roll: ['Бросок', 'dice'], say: ['Сообщение', 'chat'] }
  const ORDER: MacroStep['kind'][] = ['attack', 'action', 'roll', 'say']
  const CRIES = ['За мной!', 'В атаку!', 'Прикройте меня!', 'Отступаем!', 'Получай!']
  /** Столько вариантов помещается кнопками; больше — списком. */
  const FEW = 8
  // svelte-ignore state_referenced_locally
  let name = $state(slot.name)
  // svelte-ignore state_referenced_locally
  let steps = $state<(MacroStep & { key: number })[]>(slot.steps.map((s, key) => ({ ...s, key })))
  // svelte-ignore state_referenced_locally
  let next = slot.steps.length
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
    steps[i] = { kind: s.kind, id, name: from.find((x) => x.id === id)?.name ?? s.name, key: s.key }
    touch()
  }
  function add(step: MacroStep) {
    if (steps.length < MAX_STEPS) steps.push({ ...step, key: next++ })
    touch()
  }
  function move(i: number, d: number) {
    const [s] = steps.splice(i, 1)
    steps.splice(i + d, 0, s)
    touch()
  }
  /** Готовые примеры: берут первую атаку, дальше их можно править. */
  function example(title: string, extra: MacroStep, cryFirst: boolean) {
    const hit = lists.attacks[0]
    const attack: MacroStep = { kind: 'attack', id: hit?.id ?? '', name: hit?.name ?? '' }
    name = title
    for (const s of cryFirst ? [extra, attack] : [attack, extra]) add(s)
  }
  function check() {
    checked = steps.map((s) => {
      const r = stepIntent(play, slot.hero, s)
      return 'error' in r ? r.error : ''
    })
  }
  /** Шаг без выбора сохранять незачем. */
  const ready = $derived(steps.length > 0 && steps.every((s) => ('text' in s ? s.text.trim() : s.id)))
  /** Без названия макрос зовётся по первому удару или действию. */
  const auto = $derived(steps.map((s) => ('name' in s ? s.name : '')).find(Boolean) || 'Макрос')
  function save() {
    const list = $state.snapshot(steps).map(({ key: _, ...s }) => s as MacroStep)
    onSave({ ...slot, name: (name.trim() || auto).slice(0, 40), steps: list })
  }
</script>

<Modal title="Макрос" width={520} {onClose}>
  <input class="f" bind:value={name} maxlength="40" placeholder="Название: {auto}" aria-label="Название макроса" />
  <p class="dim">{who.hero ? `Для героя «${play.table.character(who.hero)?.name ?? ''}».` : `Для токена, который выделен при запуске.${who.token ? ` Сейчас это «${who.token.name}».` : ' Выделите токен, чтобы выбрать его атаки.'}`}</p>
  {#if !steps.length}
    <div class="start">
      <span class="dim">Готовые примеры:</span>
      <button class="b sm" onclick={() => example('Клич и удар', { kind: 'say', text: 'За мной!' }, true)}>Клич и удар</button>
      <button class="b sm" onclick={() => example('Удар и огонь', { kind: 'roll', text: '1d6 # огонь' }, false)}>Удар и бросок огня</button>
    </div>
  {/if}
  {#each steps as s, i (s.key)}
    {@const [title, icon] = KINDS[s.kind]}
    <div class="row">
      <span class="n">{i + 1}</span>
      <span class="k"><Icon name={icon} size={14} />{title}</span>
      {#if s.kind === 'action' || s.kind === 'attack'}
        {@const from = s.kind === 'action' ? lists.actions : lists.attacks}
        {#if from.length && from.length <= FEW}
          <div class="chips grow" role="group" aria-label={title}>
            {#if s.id && !from.some((x) => x.id === s.id)}<button class="chip on" disabled>{s.name}</button>{/if}
            {#each from as x (x.id)}<button class="chip" class:on={x.id === s.id} onclick={() => choose(i, x.id)}>{x.name}</button>{/each}
          </div>
        {:else}
        <select class="f grow" aria-label={s.kind === 'action' ? 'Действие' : 'Атака'} value={s.id} onchange={(e) => choose(i, e.currentTarget.value)}>
          <option value="" disabled>{from.length ? 'Выберите…' : s.kind === 'action' ? 'Действий нет' : 'Атак нет'}</option>
          {#if s.id && !from.some((x) => x.id === s.id)}<option value={s.id}>{s.name}</option>{/if}
          {#each from as x (x.id)}<option value={x.id}>{x.name}</option>{/each}
        </select>
        {/if}
      {:else if s.kind === 'roll'}
        <MacroRoll bind:text={s.text} onchange={touch} />
      {:else}
        <div class="say grow">
          <input class="f" bind:value={s.text} oninput={touch} maxlength="300" placeholder="Своя фраза" aria-label="Текст сообщения" />
          <div class="chips">{#each CRIES as c (c)}<button class="chip" class:on={s.text === c} onclick={() => { s.text = c; touch() }}>{c}</button>{/each}</div>
        </div>
      {/if}
      <button class="b sm sq" title="Выше" aria-label="Шаг {i + 1} выше" disabled={i === 0} onclick={() => move(i, -1)}><Icon name="up" size={13} /></button>
      <button class="b sm sq" title="Убрать шаг" aria-label="Убрать шаг {i + 1}" onclick={() => { steps.splice(i, 1); touch() }}><Icon name="close" size={13} /></button>
    </div>
    {#if checked}<p class="res" class:bad={!!checked[i]}>{checked[i] || 'Готов к запуску.'}</p>{/if}
  {/each}
  <div class="add" role="group" aria-label="Добавить шаг">
    <span class="dim">Добавить:</span>
    {#each ORDER as k (k)}
      <button class="b sm" disabled={steps.length >= MAX_STEPS} onclick={() => add(empty(k))}><Icon name={KINDS[k][1]} size={13} />{KINDS[k][0]}</button>
    {/each}
  </div>
  <p class="dim">Как запустить: отметьте цель (значок прицела у токена или клавиша Y) и нажмите ячейку внизу экрана либо её цифру. Лечение и защита ложатся на отмеченного союзника, а без него — на самого героя.</p>
  <p class="dim">Если шаг не удался, макрос останавливается и говорит почему. Заклинания с областью и несколькими целями запускайте отдельно.</p>
  {#snippet foot()}
    <span class="sp"></span>
    <button class="b" disabled={!steps.length} onclick={check}>Проверить</button>
    <button class="b primary" disabled={!ready} onclick={save}>Сохранить</button>
  {/snippet}
</Modal>

<style>
  .row { display: flex; align-items: flex-start; gap: 6px; margin-top: 6px; padding-top: 6px; border-top: 1px solid #ffffff10; }
  .start, .add { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; margin-top: 10px; }
  .start .dim, .add .dim { margin: 0; }
  .say { display: grid; gap: 5px; }
  .n { width: 14px; color: var(--dim); text-align: right; line-height: 24px; }
  .k { width: 104px; flex: none; display: flex; align-items: center; gap: 5px; height: 24px; color: var(--brass-hi); }
  .grow { flex: 1; min-width: 0; }
  .dim { color: var(--dim); font-size: 12px; margin: 8px 0 0; }
  .res { margin: 2px 0 0 20px; font-size: 12px; color: var(--ok); }
  .res.bad { color: #ffb09c; }
  .sp { flex: 1; }
</style>
