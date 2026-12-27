<script lang="ts">
  import { locale } from '../i18n/lang'
  import { tick } from 'svelte'
  import { findSpell } from '../hero/srd'
  import Icon from '../ui/Icon.svelte'
  import Die from './Die.svelte'
  import type { ChatEntry } from '../protocol/ChatEntry'
  import type { RollResult } from '../protocol/RollResult'
  import type { CardButton } from '../protocol/CardButton'
  import type { PlacedArea } from '../protocol/PlacedArea'
  import type { Token } from '../protocol/Token'
  import type { TableLink, TableState } from './state.svelte'
  import { parseRollCommand, toAudience, type AudienceChoice } from './audience'
  import { chatParts } from './chatLinks'
  import { phrase, tr } from '../i18n/screen'

  let {
    table,
    link,
    audience = $bindable(),
    target = null,
    onArticle,
  }: { table: TableState; link: TableLink; audience: AudienceChoice; target?: Token | null; onArticle?: (id: string) => void } = $props()

  // Ссылкам в чате нужно оглавление вики.
  $effect(() => {
    if (onArticle && !table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  /** Записи мастера подписаны его нынешним именем, старые тоже. */
  const author = (e: ChatEntry) => (e.author.id === 'master' ? table.masterName : e.author.name)

  /** Кнопку карточки объявила система; сервер ещё раз проверит, можно ли её нажать. */
  function canPress(e: ChatEntry, b: CardButton) {
    if (b.id.startsWith('discerned:')) return false
    if (b.id.startsWith('move:image:') || b.id.startsWith('study:') || b.id.startsWith('dispel:')) {
      const key = b.id.slice(b.id.indexOf('image:'))
      if (!table.tokens.some(t => t.effects?.some(e => e.condition === key))) return false
    }
    if (b.id.startsWith('react-')) return !!table.prompt && b.id.endsWith(`:${table.prompt.id}`)
    return meIsMaster || b.who === 'everyone' || (b.who === 'author' && e.author.id === table.me?.id)
  }

  function press(e: ChatEntry, b: CardButton) {
    if (b.id.startsWith('move:image:')) {
      const key = b.id.slice(5)
      const caster = table.tokens.find(t => t.effects.some(effect => effect.condition === key))
      const image = (caster as { images?: Record<string, PlacedArea> } | undefined)?.images?.[key]
      if (!caster || !image) return table.flash('Образ уже исчез.')
      table.attackPick = null
      table.summonPick = null
      table.placedArea = null
      table.areaTemplate = {
        area: { shape: image.shape, feet: image.feet }, label: image.label,
        moveImage: { source: caster.id, key },
      }
      return
    }
    if (b.targets && !target) return table.flash('Выберите цель на карте — щёлкните по токену.')
    link.send({ type: 'chatButton', entry: e.id, button: b.id, tokens: b.targets && target ? [target.id] : [] })
  }

  let text = $state('')
  let list: HTMLDivElement

  const meIsMaster = $derived(table.me?.isMaster ?? false)
  const whisperTargets = $derived([
    ...(meIsMaster ? [] : [{ id: 'master', name: table.masterName }]),
    ...table.roster.filter((p) => p.id !== table.me?.id).map((p) => ({ id: p.id, name: p.name })),
  ])

  // Прокрутка вниз при новых записях.
  $effect(() => {
    void table.chat.length
    tick().then(() => list?.scrollTo({ top: list.scrollHeight }))
  })

  function submit(e: SubmitEvent) {
    e.preventDefault()
    const t = text.trim()
    if (!t) return
    const aud = toAudience(audience)
    const roll = parseRollCommand(t)
    if (roll) link.send({ type: 'roll', formula: roll.formula, label: roll.label, audience: aud })
    else link.send({ type: 'say', text: t, audience: aud })
    text = ''
  }

  function initial(name: string) {
    return (name.trim()[0] ?? '?').toUpperCase()
  }

  /** Единственный d20 выпал на 20 / на 1 — подсветить. */
  function d20Face(r: RollResult): 'crit' | 'fumble' | null {
    const d20 = r.terms.flatMap((t) => (t.kind === 'dice' && t.sides === 20 ? t.dice.filter((d) => d.kept) : []))
    if (d20.length !== 1) return null
    return d20[0].value === 20 ? 'crit' : d20[0].value === 1 ? 'fumble' : null
  }

  /** Грани первого куба в формуле — для иконки. */
  function mainSides(r: RollResult): number {
    for (const t of r.terms) if (t.kind === 'dice') return t.sides
    return 20
  }

  function audienceTag(e: ChatEntry): string | null {
    if (e.audience.kind === 'master') return e.author.id === 'master' ? 'тайно' : 'мастеру'
    if (e.audience.kind === 'whisper') return `шёпот → ${e.audience.to.map((id) => table.playerName(id)).join(', ')}`
    return null
  }

  const time = (at: number) => new Date(at).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
</script>

{#snippet linked(text: string, said = false)}
  {#each chatParts(said ? phrase(text) : tr(text), onArticle ? table.wikiCatalog : null) as p, i (i)}{#if p.id && onArticle}{@const id = p.id}<button class="ref" onclick={() => onArticle(id)} title="Открыть статью">{p.text}</button>{:else if p.mark}<b class="out {p.mark}">{p.text}</b>{:else}{p.text}{/if}{/each}
{/snippet}

<div class="chronicle">
  <div class="log" bind:this={list}>
    {#each table.chat as e (e.id)}
      {@const tag = audienceTag(e)}
      {@const spell = findSpell(e.buttons?.find(b => b.id.startsWith('spell-rules:'))?.id.slice(12) ?? '')}
      {@const pending = spell && e.buttons?.some(b => b.id === 'spell-close')}
      {@const buttons = (e.buttons ?? []).filter((b) => !b.id.startsWith('spell-rules:') && canPress(e, b))}
      <div class="ev">
        <div class="who">
          <span class="dot" style="--c:{e.author.color}">{initial(author(e))}</span>
          <b>{author(e)}</b>
          {#if (e.body.kind === 'roll' || e.body.kind === 'secretRoll') && e.body.label}<span class="muted">· {@render linked(e.body.label)}</span>{/if}
          {#if tag}<span class="tag gm">{tag}</span>{/if}
          <span class="at">{time(e.at)}</span>
        </div>
        {#if e.body.kind === 'text'}
          <div class="txt" translate={e.said ? 'no' : undefined}>{@render linked(e.body.text, e.said)}</div>
        {:else if e.body.kind === 'strike'}
          {@const result = e.body.outcome}
          <div class="txt">{@render linked(result.label)}</div>
          <div class="acts">
            <span class="tag" class:ok={result.hit} class:no={!result.hit}>{result.critical ? 'Критическое попадание' : result.hit ? 'Попал' : 'Промах'}</span>
            <span>{result.roll.formula} = {result.roll.total}</span>
            {#if result.damage != null}<span>{result.damage} урона</span>{/if}
          </div>
          {#if result.reason}<div class="acts"><span class="tgt">{result.reason}</span></div>{/if}
          {#if result.applied}<div class="acts"><span class="tgt">Урон применён</span></div>{/if}
        {:else if e.body.kind === 'request'}
          {@const req = e.body}
          <div class="req">
            <div class="rq-h"><b>{req.label}</b>{#if req.dc != null}<span class="tag">СЛ {req.dc}{req.hideDc ? ' · скрыта от игроков' : ''}</span>{:else if req.hideDc}<span class="tag">СЛ скрыта</span>{/if}</div>
            {#each req.answers as a (a.hero)}
              {@const hero = table.character(a.hero)}
              {@const canRoll = !!hero && (meIsMaster ? !hero.owner || hero.masterControlled : hero.owner === table.me?.id && !hero.masterControlled)}
              <div class="rq-a">
                <span class="nm">{a.name}</span>
                {#if a.total != null}
                  <b class="sum" class:ok={a.success === true} class:no={a.success === false}>{a.total}</b>
                  {#if a.success != null}<span class="tag" class:ok={a.success} class:no={!a.success}>{a.success ? 'успех' : 'провал'}</span>{/if}
                {:else if canRoll}
                  <button onclick={() => link.send({ type: 'answerRequest', entry: e.id, hero: a.hero })}>Бросить</button>
                {:else}
                  <span class="muted">ждём</span>
                {/if}
              </div>
              {#if a.fixes?.length && canRoll}
                <div class="rq-f">
                  {#each a.fixes as fix (fix.id)}
                    <button onclick={() => link.send({ type: 'answerRequest', entry: e.id, hero: a.hero, fix: fix.id })}>{fix.label}</button>
                  {/each}
                  <button onclick={() => link.send({ type: 'answerRequest', entry: e.id, hero: a.hero, fix: '' })}>Принять провал</button>
                </div>
              {/if}
            {/each}
          </div>
        {:else if e.body.kind === 'secretRoll'}
          <div class="roll secret">
            <span class="dz"><Die sides={20} color="#cbb8ff" /></span>
            <div class="lbl">бросает кубы втайне</div>
            <span class="tot">?</span>
          </div>
        {:else}
          {@const r = e.body.roll}
          {@const face = d20Face(r)}
          <div class="roll" class:crit={face === 'crit'} class:fumble={face === 'fumble'} class:secret={e.audience.kind !== 'public'}>
            <span class="dz"><Die sides={mainSides(r)} color={face === 'crit' ? '#b8f0c0' : face === 'fumble' ? '#f0a8a0' : '#c9aa71'} /></span>
            <div class="fx">{r.formula}{#if face === 'crit'} <span class="tag ok">крит!</span>{:else if face === 'fumble'} <span class="tag no">провал</span>{/if}</div>
            <div class="dice">
              {#each r.terms as t, i}
                {#if i > 0 || t.negative}<span class="op">{t.negative ? '−' : '+'}</span>{/if}
                {#if t.kind === 'dice'}
                  {#each t.dice as d}<span class="dc" class:drop={!d.kept} class:max={d.kept && d.value === t.sides}>{d.value}</span>{/each}
                {:else}
                  <span class="flat">{t.value}</span>
                {/if}
              {/each}
            </div>
            <span class="tot">{r.total}</span>
          </div>
        {/if}
        {#if spell}
          <div class="muted">{spell.range} · {spell.duration}</div>
          {#if pending}
            <div class="txt">{spell.summary}</div>
          {/if}
        {/if}
        {#if buttons.length}
          <div class="acts">
            {#each buttons as b (b.id)}
              <button onclick={() => press(e, b)}>{b.label}</button>
            {/each}
            {#if pending && e.author.id !== table.me?.id && (meIsMaster || e.author.id !== 'master')}
              <button onclick={() => { audience = meIsMaster ? { mode: 'whisper', to: e.author.id } : { mode: 'master', to: '' }; list.parentElement?.querySelector<HTMLTextAreaElement | HTMLInputElement>('.say textarea, .say input')?.focus() }}>{meIsMaster ? 'Ответить шёпотом' : 'Уточнить у мастера'}</button>
            {:else if pending && !meIsMaster}
              <button onclick={() => { audience = { mode: 'master', to: '' } }}>Спросить мастера</button>
            {/if}
            {#if buttons.some((b) => b.targets)}<span class="tgt">{target ? `→ ${target.name}` : 'выберите цель на карте'}</span>{/if}
          </div>
        {/if}
      </div>
    {:else}
      <p class="empty">Летопись пуста. Бросьте кубы или скажите слово.</p>
    {/each}
  </div>

  <form class="say" onsubmit={submit}>
    <div class="aud">
      <button type="button" class="b sq" aria-label="Звук личных сообщений" aria-pressed={table.whisperSound}
        title={table.whisperSound ? 'Отключить звук личных сообщений' : 'Включить звук личных сообщений'}
        onclick={() => {
          table.whisperSound = !table.whisperSound
          localStorage.setItem('rustforge.whisperSound', table.whisperSound ? 'on' : 'off')
        }}><Icon name="sound" size={15} /></button>
      <select class="f" bind:value={audience.mode} title="Кому">
        <option value="public">Всем</option>
        <option value="master">{meIsMaster ? 'Тайно' : 'Мастеру'}</option>
        <option value="whisper" disabled={!whisperTargets.length}>Шёпот…</option>
      </select>
      {#if audience.mode === 'whisper'}
        <select class="f" bind:value={audience.to}>
          {#each whisperTargets as w (w.id)}<option value={w.id}>{w.name}</option>{/each}
        </select>
      {/if}
    </div>
    <div class="row">
      <input class="f" bind:value={text} maxlength="2000" placeholder="Сообщение" />
      <button class="b primary sq" title="Отправить"><Icon name="send" size={16} /></button>
    </div>
  </form>
</div>

<style>
  .aud button[aria-pressed="false"] { opacity: .45; }
  .chronicle { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .log { flex: 1; overflow-y: auto; padding: 4px 14px 10px; min-height: 0; }
  .ev { margin-bottom: 12px; }
  .who { display: flex; align-items: center; gap: 7px; font-size: 12px; color: var(--muted); margin-bottom: 4px; flex-wrap: wrap; }
  .who b { color: var(--text); font-weight: 600; }
  .dot { width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center; font: 10px var(--serif); color: #fff; background: var(--c); box-shadow: 0 0 0 1px #000, 0 0 0 2px var(--brass-lo); flex: none; }
  .at { margin-left: auto; color: var(--dim); font-size: 11px; }
  .tag.gm { border-color: #5a4a8a; color: #cbb8ff; }
  .out { font-weight: 700; }
  .out.ok { color: #7fd18b; }
  .out.no { color: #ef7a6a; }
  .txt { font-size: 14px; color: #e0d3ba; padding-left: 27px; white-space: pre-wrap; overflow-wrap: anywhere; }
  .roll {
    margin-left: 27px; position: relative; border-radius: 5px; padding: 8px 56px 8px 52px; min-height: 52px;
    background: var(--panel-2); border: 1px solid var(--seam2); 
  }
  .roll .dz { position: absolute; left: 9px; top: 50%; transform: translateY(-50%); display: flex; }
  .roll .lbl { font-size: 12px; color: var(--muted); padding-top: 8px; }
  .roll .fx { font: 12px var(--mono); color: var(--muted); overflow-wrap: anywhere; }
  .roll .dice { margin-top: 4px; display: flex; flex-wrap: wrap; gap: 3px; align-items: center; }
  .dc { display: inline-grid; place-items: center; min-width: 22px; height: 20px; padding: 0 4px; border-radius: 3px; background: #0006; border: 1px solid var(--seam2); font-size: 12px; }
  .dc.max { border-color: var(--brass); color: var(--brass-hi); }
  .dc.drop { opacity: .35; text-decoration: line-through; }
  .op { color: var(--dim); padding: 0 2px; }
  .flat { font-size: 13px; }
  .tot { position: absolute; right: 12px; top: 50%; transform: translateY(-50%); font: 30px var(--serif); color: var(--brass-hi); text-shadow: 0 0 12px rgba(240, 180, 80, .35); }
  .roll.crit { border-color: #3e6a44; background: #5fae5f14; }
  .roll.crit .tot { color: #b8f0c0; }
  .roll.fumble { border-color: #6a2a24; }
  .roll.secret { border: 1px dashed #5a4a8a; background: #5a8fd614; }
  .roll.secret .tot { color: #cbb8ff; text-shadow: 0 0 12px rgba(155, 127, 224, .5); }
  .ref { background: none; border: 0; padding: 0; font: inherit; color: var(--brass-hi); cursor: pointer; border-bottom: 1px dotted var(--brass); text-align: inherit; }
  .ref:hover { color: #fff; }
  .empty { color: var(--muted); text-align: center; margin-top: 30px; }
  .say { padding: 10px 12px 12px; border-top: 1px solid var(--seam); display: flex; flex-direction: column; gap: 6px; }
  .aud { display: flex; gap: 6px; }
  .aud .f { height: 30px; font-size: 13px; }
  .row { display: flex; gap: 8px; }
  .acts { display: flex; align-items: center; gap: 6px; margin: 4px 0 0 27px; flex-wrap: wrap; }
  .acts button { padding: 2px 10px; border-radius: 3px; border: 1px solid var(--brass-lo); background: var(--panel-2); color: var(--brass-hi); font: 13px var(--sans); cursor: pointer; }
  .acts button:hover { background: #2c2a28; }
  .tgt { font: 12px var(--sans); color: var(--muted); }
  .req { margin-top: 4px; border: 1px solid var(--line, #4a4542); border-radius: 4px; padding: 4px 6px; background: #0003; }
  .rq-h { display: flex; gap: 6px; align-items: center; justify-content: space-between; margin-bottom: 2px; }
  .rq-a { display: flex; gap: 6px; align-items: center; padding: 2px 0; border-top: 1px solid #ffffff10; }
  .rq-a .nm { flex: 1; }
  .rq-a .sum { font-size: 16px; }
  .rq-a .sum.ok { color: #8fd18f; }
  .rq-a .sum.no { color: #e08a7a; }
  .rq-f { display: flex; flex-wrap: wrap; gap: 6px; padding: 2px 0 6px; }
  .rq-a button, .rq-f button { padding: 2px 12px; border-radius: 3px; border: 1px solid var(--accent, #ff6400); background: var(--panel-2); color: #ffd9a8; cursor: pointer; }
</style>
