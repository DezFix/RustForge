<!-- Конструктор магии: своё заклинание мастера из блоков «цель → проверка →
     эффекты → время». Сохраняется статьёй «Своё» в вики мира; сервер проверяет
     рецепт и сразу даёт заклинание героям. -->
<script lang="ts">
  import { srd, registerHomebrew, type Homebrew } from '../hero/srd'
  import { CONDITIONS } from '../table/conditions'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import type { Ability } from '../protocol/dnd5e/Ability'
  import { uploadItemImage } from '../hero/items'
  import { CREATURE_LIST, CREATURE_TYPES } from '../hero/creature'
  import type { CreatureType } from '../protocol/dnd5e/CreatureType'
  import Icon from '../ui/Icon.svelte'
  import homebrewArt from './images/homebrew.webp'

  let { table, link, edit, onDone }: {
    table: TableState
    link: TableLink
    /** Правка: id статьи и сохранённое заклинание. */
    edit?: { id: string; homebrew: Homebrew; art?: string | null } | null
    onDone: () => void
  } = $props()

  type Fx =
    | { kind: 'damage'; n: number; die: number; type: string; modifier: boolean }
    | { kind: 'heal'; n: number; die: number; modifier: boolean; downed: boolean }
    | { kind: 'tempHp'; n: number; die: number; modifier: boolean }
    | { kind: 'buff'; mod: string; value: number; n: number; die: number; type: string; condition: string }
    | { kind: 'condition'; id: string; repeat: Ability | '' }
    | { kind: 'cure'; id: string }
    | { kind: 'summon'; creatures: string[]; count: number }
    | { kind: 'teleport'; feet: number }
    | { kind: 'revive'; hp: number }
    | { kind: 'light'; bright: number; dim: number }

  const ABILITIES: [Ability, string][] = [['str', 'Сила'], ['dex', 'Ловкость'], ['con', 'Телосложение'], ['int', 'Интеллект'], ['wis', 'Мудрость'], ['cha', 'Харизма']]
  const DAMAGE: [string, string][] = [['огн', 'огонь'], ['холод', 'холод'], ['электр', 'электричество'], ['зву', 'звук'], ['кислот', 'кислота'], ['яд', 'яд'], ['силов', 'силовое поле'], ['излучен', 'излучение'], ['некрот', 'некротическая энергия'], ['псих', 'психическая энергия'], ['колющ', 'колющий'], ['дробящ', 'дробящий'], ['рубящ', 'рубящий']]
  const damageName = (k: string) => DAMAGE.find(([s]) => s === k)?.[1] ?? k
  const DICE = [4, 6, 8, 10, 12]
  const COUNTS = Array.from({ length: 12 }, (_, i) => i + 1)
  const TIMES = ['Действие', 'Бонусное действие', 'Реакция', '1 минута', '10 минут', '1 час']
  const RANGES = ['На себя', 'Касание', '30 футов', '60 футов', '90 футов', '120 футов', '150 футов', '300 футов']
  const DURATIONS: [string, string][] = [['Мгновенная', 'мгновенно'], ['1 раунд', '1 раунд'], ['1 минута', '1 минута'], ['10 минут', '10 минут'], ['1 час', '1 час'], ['8 часов', '8 часов'], ['24 часа', '24 часа']]
  const BUFFS: [string, string][] = [
    ['ac', '+ к КЗ'], ['acBase', 'КЗ без доспеха = N + Лвк'], ['saves', '+ к спасброскам'], ['allSaves', 'Преимущество на спасброски'],
    ['advantageAttacks', 'Преимущество на атаки'], ['attackersDisadvantage', 'Атаки по цели с помехой'], ['attackersAdvantage', 'Атаки по цели с преимуществом'],
    ['disadvantageAttacks', 'Помеха на свои атаки'], ['saveDice', 'Кость к спасброскам'], ['deathWard', 'Не падает до 0 хитов (один раз)'], ['speed', '+ к скорости, фт'],
    ['weapon', '+ к атаке и урону оружием'], ['weaponDice', 'Лишний урон оружием'], ['resist', 'Сопротивление урону'], ['immune', 'Иммунитет к состоянию'],
  ]
  /** Бестиарий из оглавления вики: id существа → имя. */
  const monsters = $derived((table.wikiCatalog ?? []).filter((a) => a.section === 'monsters' && a.id.startsWith('monster/'))
    .map((a) => ({ id: a.id.slice(8), name: a.title, sub: a.subtitle })))
  const monsterName = (id: string) => monsters.find((m) => m.id === id)?.name ?? id
  let monsterQuery = $state('')
  function addCreature(e: Extract<Fx, { kind: 'summon' }>) {
    const q = monsterQuery.trim().toLowerCase()
    const m = monsters.find((x) => x.name.toLowerCase() === q) ?? monsters.find((x) => x.name.toLowerCase().startsWith(q))
    monsterQuery = ''
    if (m && !e.creatures.includes(m.id)) e.creatures.push(m.id)
  }
  const casters = srd.classes.filter((c) => (c as { spellcasting?: unknown }).spellcasting)

  // svelte-ignore state_referenced_locally
  const start = edit?.homebrew
  type RecipeArea = { shape: string; feet: number; count?: number; ring?: number; wall?: { movement?: boolean; sight?: boolean } | null; zone?: { enter?: boolean; start?: boolean; end?: boolean } | null; difficult?: boolean; obscures?: boolean; aura?: { who?: string; caster?: boolean } | null }
  const r = (start?.recipe ?? {}) as { target?: string; count?: number; perCircle?: number; check?: { kind: string; ability?: Ability | null; half?: boolean }; effects?: Record<string, unknown>[]; area?: RecipeArea | null; repeat?: boolean; opportunity?: boolean; only?: CreatureType[] }
  /** Фигуры области; «стена» — линия, которая стоит на карте и задерживает. */
  const SHAPES: [string, string][] = [['none', 'Нет'], ['sphere', 'Сфера'], ['cone', 'Конус'], ['line', 'Линия'], ['cube', 'Куб'], ['cylinder', 'Цилиндр'], ['wall', 'Стена'], ['aura', 'Аура вокруг себя']]
  const AURA_WHO: [string, string][] = [['all', 'Все'], ['allies', 'Союзники'], ['enemies', 'Враги']]
  const FEET = [5, 10, 15, 20, 30, 40, 60, 100, 120]
  const ra = r.area
  let area = $state({
    shape: ra ? (ra.aura ? 'aura' : ra.wall ? 'wall' : ra.shape) : 'none', feet: ra?.feet ?? 20, count: ra?.count ?? 1, ring: ra?.ring ?? 0,
    movement: !!ra?.wall?.movement, sight: !!ra?.wall?.sight,
    enter: !!ra?.zone?.enter, start: !!ra?.zone?.start, end: !!ra?.zone?.end,
    difficult: !!ra?.difficult, obscures: !!ra?.obscures,
    who: ra?.aura?.who ?? 'allies', caster: ra?.aura ? !!ra.aura.caster : true,
  })
  /** Аура идёт за заклинателем и держится его концентрацией. */
  function pickShape(k: string) {
    area.shape = k
    if (k !== 'aura') return
    concentration = true
    if (duration === 'Мгновенная') duration = '1 минута'
    range = 'На себя'
    if (check === 'attack') check = 'none'
  }
  const isAura = $derived(area.shape === 'aura')
  let repeat = $state(!!r.repeat)
  let opportunity = $state(!!r.opportunity)
  /** На какие типы существ действует; пусто — на всех. */
  let only = $state(new Set<CreatureType>(r.only ?? []))
  const directional = $derived(['cone', 'line', 'wall'].includes(area.shape))
  let title = $state(start?.spell.name ?? '')
  let level = $state(start?.spell.level ?? 1)
  let school = $state<string>(start?.spell.school ?? 'evocation')
  let time = $state(start?.spell.time ?? 'Действие')
  let range = $state(start?.spell.range ?? '60 футов')
  let comps = $state(new Set((start?.spell.components ?? 'В, С').split(',').map((s) => s.trim()).filter(Boolean)))
  let classes = $state(new Set(start?.spell.classes ?? ['wizard']))
  let text = $state(start?.spell.text ?? '')
  let target = $state(r.target ?? 'one')
  let count = $state(r.count || 2)
  let perCircle = $state(r.perCircle ?? 0)
  let check = $state(r.check?.kind ?? 'none')
  let saveAbility = $state<Ability>(r.check?.ability ?? start?.spell.save ?? 'dex')
  let half = $state(r.check?.half ?? false)
  let duration = $state(start ? (start.spell.duration.replace(/^Концентрация, (вплоть )?до /, '').replace(/^(\d+) (минуты|часа)$/, (_, n, u) => `${n} ${u === 'минуты' ? 'минута' : 'час'}`) || 'Мгновенная') : 'Мгновенная')
  let concentration = $state(start?.spell.concentration ?? false)
  let effects = $state<Fx[]>(fromRecipe(r.effects ?? []))
  let busy = $state(false)
  // svelte-ignore state_referenced_locally
  let art = $state<string | null>(edit?.art ?? null)
  let artUrl = $state<string>()
  let file = $state<HTMLInputElement>()
  $effect(() => {
    const a = art
    artUrl = undefined
    if (a) void link.mediaUrl(a).then((u) => { if (art === a) artUrl = u }).catch(() => {})
  })
  async function pickArt(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const f = input.files?.[0]
    input.value = ''
    if (!f) return
    busy = true
    try {
      const asset = await uploadItemImage(f, link, table)
      if (asset) art = asset
    } finally {
      busy = false
    }
  }

  function dice(f: string | undefined | null) {
    const m = /^(\d+)d(\d+)/.exec(f ?? '')
    if (m) return { n: Number(m[1]), die: Number(m[2]) }
    // Ровное число хитов: «1 хит» записан без кости.
    const flat = /^\d+$/.exec(f ?? '')
    return flat ? { n: Number(flat[0]), die: 0 } : { n: 1, die: 6 }
  }
  function fromRecipe(list: Record<string, unknown>[]): Fx[] {
    const out: Fx[] = []
    for (const e of list) {
      if (e.kind === 'damage') out.push({ kind: 'damage', ...dice(e.dice as string), type: String(e.type ?? 'огн'), modifier: !!e.modifier })
      else if (e.kind === 'heal') out.push({ kind: 'heal', ...dice(e.dice as string), modifier: !!e.modifier, downed: !!e.downed })
      else if (e.kind === 'tempHp') out.push({ kind: 'tempHp', ...dice(e.dice as string), modifier: !!e.modifier })
      else if (e.kind === 'condition') out.push({ kind: 'condition', id: String(e.id), repeat: (e.repeat as Ability) ?? '' })
      else if (e.kind === 'cure') out.push({ kind: 'cure', id: String((e.ids as string[])?.[0] ?? 'poisoned') })
      else if (e.kind === 'summon') out.push({ kind: 'summon', creatures: [...((e.creatures as string[]) ?? [])], count: Number(e.count ?? 1) })
      else if (e.kind === 'teleport') out.push({ kind: 'teleport', feet: Number(e.feet ?? 30) })
      else if (e.kind === 'revive') out.push({ kind: 'revive', hp: Number(e.hp ?? 0) })
      else if (e.kind === 'light') out.push({ kind: 'light', bright: Number(e.bright ?? 20), dim: Number(e.dim ?? 20) })
      else if (e.kind === 'buff') {
        const b = { kind: 'buff' as const, value: 1, n: 1, die: 6, type: 'огн', condition: 'poisoned' }
        if (e.ac) out.push({ ...b, mod: 'ac', value: Number(e.ac) })
        if (e.acBase) out.push({ ...b, mod: 'acBase', value: Number(e.acBase) })
        if (e.saves) out.push({ ...b, mod: 'saves', value: Number(e.saves) })
        for (const k of ['allSaves', 'advantageAttacks', 'attackersDisadvantage', 'attackersAdvantage', 'disadvantageAttacks', 'deathWard']) if (e[k]) out.push({ ...b, mod: k })
        if (e.weapon) out.push({ ...b, mod: 'weapon', value: Number(e.weapon) })
        if (e.speed) out.push({ ...b, mod: 'speed', value: Number(e.speed) })
        if (e.saveDice) out.push({ ...b, mod: 'saveDice', ...dice(e.saveDice as string) })
        if (e.weaponDice) out.push({ ...b, mod: 'weaponDice', ...dice(e.weaponDice as string), type: String(e.weaponKind || 'силов') })
        for (const t of (e.resist as string[]) ?? []) out.push({ ...b, mod: 'resist', type: t })
        for (const c of (e.immune as string[]) ?? []) out.push({ ...b, mod: 'immune', condition: c })
      }
    }
    return out
  }

  function add(kind: Fx['kind']) {
    const base = { n: 2, die: 6 }
    effects.push(
      kind === 'damage' ? { kind, ...base, type: 'огн', modifier: false }
      : kind === 'heal' ? { kind, ...base, modifier: true, downed: false }
      : kind === 'tempHp' ? { kind, ...base, modifier: true }
      : kind === 'buff' ? { kind, mod: 'ac', value: 2, n: 1, die: 6, type: 'огн', condition: 'poisoned' }
      : kind === 'condition' ? { kind, id: 'blinded', repeat: '' }
      : kind === 'summon' ? { kind, creatures: [], count: 1 }
      : kind === 'teleport' ? { kind, feet: 30 }
      : kind === 'revive' ? { kind, hp: 1 }
      : kind === 'light' ? { kind, bright: 20, dim: 20 }
      : { kind, id: 'poisoned' },
    )
  }

  function toggle<T>(set: Set<T>, v: T) {
    const next = new Set(set)
    if (next.has(v)) next.delete(v)
    else next.add(v)
    return next
  }

  const amount = (e: { n: number; die: number }) => (e.die ? `${e.n}d${e.die}` : `${e.n}`)

  /** Блоки формы → рецепт сервера (все баффы — один эффект). */
  function recipe() {
    const out: Record<string, unknown>[] = []
    const buff: Record<string, unknown> = { kind: 'buff' }
    let hasBuff = false
    for (const e of effects) {
      const f = 'n' in e ? amount(e) : ''
      if (e.kind === 'damage') out.push({ kind: 'damage', dice: f, type: e.type, modifier: e.modifier })
      else if (e.kind === 'heal') out.push({ kind: 'heal', dice: f, modifier: e.modifier, ...(e.downed && { downed: true }) })
      else if (e.kind === 'tempHp') out.push({ kind: 'tempHp', dice: f, modifier: e.modifier })
      else if (e.kind === 'condition') out.push({ kind: 'condition', id: e.id, repeat: e.repeat || null })
      else if (e.kind === 'cure') out.push({ kind: 'cure', ids: [e.id] })
      else if (e.kind === 'summon') out.push({ kind: 'summon', creatures: [...e.creatures], count: e.count })
      else if (e.kind === 'teleport') out.push({ kind: 'teleport', feet: e.feet })
      else if (e.kind === 'revive') out.push({ kind: 'revive', hp: e.hp })
      else if (e.kind === 'light') out.push({ kind: 'light', bright: e.bright, dim: e.dim })
      else {
        hasBuff = true
        if (['ac', 'acBase', 'saves', 'weapon', 'speed'].includes(e.mod)) buff[e.mod] = e.value
        else if (e.mod === 'weaponDice') { buff.weaponDice = f; buff.weaponKind = e.type }
        else if (e.mod === 'saveDice') buff.saveDice = f
        else if (e.mod === 'resist') buff.resist = [...((buff.resist as string[]) ?? []), e.type]
        else if (e.mod === 'immune') buff.immune = [...((buff.immune as string[]) ?? []), e.condition]
        else buff[e.mod] = true
      }
    }
    if (hasBuff) out.push(buff)
    const zone = area.enter || area.start || area.end
    const teleport = effects.some((e) => e.kind === 'teleport')
    return {
      target: teleport || (isAura && !summoning) ? 'caster' : target, count: target === 'many' && !teleport && !isAura ? count : 0, perCircle: isAura ? 0 : perCircle,
      check: check === 'save' ? { kind: 'save', ability: saveAbility, half } : check === 'attack' ? { kind: 'attack' } : { kind: 'none' },
      effects: out,
      area: area.shape === 'none' || summoning ? null : {
        shape: area.shape === 'wall' ? 'line' : isAura ? 'sphere' : area.shape, feet: area.feet,
        count: directional || isAura ? 1 : area.count, ring: area.shape === 'wall' ? area.ring : 0,
        wall: area.shape === 'wall' ? { movement: area.movement, sight: area.sight } : null,
        zone: zone && duration !== 'Мгновенная' ? { enter: area.enter, start: area.start, end: area.end } : null,
        difficult: area.shape !== 'wall' && !isAura && area.difficult, obscures: area.shape !== 'wall' && !isAura && area.obscures,
        ...(isAura && { aura: { who: area.who, caster: area.caster } }),
      },
      repeat: repeat && concentration && area.shape === 'none' && !summoning,
      ...(opportunity && canReact && { opportunity: true }),
      only: summoning ? [] : [...only],
    }
  }

  const durationText = $derived(duration === 'Мгновенная' ? 'Мгновенная' : concentration ? `Концентрация, вплоть до ${duration.replace('минута', 'минуты').replace(/^1 час$/, '1 часа').replace(/^(\d+) часов$/, '$1 часов')}` : duration)
  const hasDamage = $derived(effects.some((e) => e.kind === 'damage'))
  const summoning = $derived(effects.some((e) => e.kind === 'summon'))
  /** Вместо атаки по возможности: «Действие», одна цель, без области. */
  const canReact = $derived(time === 'Действие' && target === 'one' && area.shape === 'none' && range !== 'На себя' && !summoning && !effects.some((e) => e.kind === 'teleport'))
  const areaText = $derived(area.shape === 'none' ? '' : isAura
    ? `аура ${area.feet} фт: ${AURA_WHO.find(([k]) => k === area.who)?.[1].toLowerCase()}${area.caster ? ' и сам заклинатель' : ''}`
    : area.shape === 'wall'
    ? `стена ${area.feet} фт${area.ring ? ` или кольцо ${area.ring} фт` : ''}${area.movement ? ', не пройти' : ''}${area.sight ? ', не видно' : ''}`
    : `${SHAPES.find(([k]) => k === area.shape)?.[1].toLowerCase()} ${area.feet} фт${!directional && area.count > 1 ? ` ×${area.count}` : ''}`)
  const summary = $derived([
    time, summoning ? '' : area.shape !== 'none' ? areaText : target === 'caster' ? 'на себя' : target === 'one' ? 'одно существо' : `до ${count} существ`,
    !summoning && area.shape === 'none' && perCircle ? `+${perCircle} за круг` : '', !summoning && check === 'save' ? `спасбросок: ${ABILITIES.find(([a]) => a === saveAbility)?.[1]}` : !summoning && check === 'attack' ? 'атака заклинанием' : '',
    area.shape !== 'none' && (area.enter || area.start || area.end) ? `зона: ${[area.enter && 'при входе', area.start && 'в начале хода', area.end && 'в конце хода'].filter(Boolean).join(', ')}` : '',
    repeat && concentration && area.shape === 'none' ? 'повтор бонусным действием' : '',
    opportunity && canReact ? 'можно вместо атаки по возможности' : '',
    !summoning && only.size ? `только: ${[...only].map((k) => CREATURE_TYPES[k].toLowerCase()).join(', ')}` : '',
    ...effects.map(describe), durationText.toLowerCase(),
  ].filter(Boolean).join(' · '))

  function describe(e: Fx) {
    const f = 'n' in e ? amount(e) : ''
    switch (e.kind) {
      case 'damage': return `${f}${e.modifier ? ' + мод.' : ''} ${damageName(e.type)}`
      case 'heal': return `лечение ${f}${e.modifier ? ' + мод.' : ''}${e.downed ? ' (только с 0 хитов)' : ''}`
      case 'tempHp': return `${f}${e.modifier ? ' + мод.' : ''} врем. хитов`
      case 'condition': return CONDITIONS.find((c) => c.id === e.id)?.name ?? e.id
      case 'cure': return `снять «${CONDITIONS.find((c) => c.id === e.id)?.name ?? e.id}»`
      case 'buff': return BUFFS.find(([k]) => k === e.mod)?.[1] ?? e.mod
      case 'summon': return `призыв${e.count > 1 ? ` ×${e.count}` : ''}: ${e.creatures.map(monsterName).join(' / ') || '—'}`
      case 'teleport': return `телепорт до ${e.feet} фт`
      case 'light': return `свет ${e.bright}/${e.dim} фт`
      case 'revive': return e.hp ? `возвращение к жизни с ${e.hp} хитами` : 'возвращение к жизни с полными хитами'
    }
  }

  function save() {
    if (!title.trim()) return table.flash('Дайте заклинанию название.')
    if (!effects.length) return table.flash('Добавьте хотя бы один эффект.')
    if (effects.some((e) => e.kind === 'summon' && !e.creatures.length)) return table.flash('Выберите, кого призывает заклинание.')
    if (isAura && !summoning) {
      if (!concentration || duration === 'Мгновенная') return table.flash('Аура держится концентрацией: выберите длительность.')
      if (check === 'attack') return table.flash('Аура не бросает атаку: выберите спасбросок или «Нет».')
      const waits = effects.some((e) => e.kind !== 'buff' || check !== 'none')
      if (waits && !(area.enter || area.start || area.end)) return table.flash('Выберите, когда аура действует: при входе, в начале или в конце хода.')
      if (effects.some((e) => ['teleport', 'light', 'revive'].includes(e.kind))) return table.flash('Телепорт, свет и воскрешение аурой не действуют.')
    }
    const id = edit?.id ?? `world/${newId()}`
    const spell = {
      id, name: title.trim(), level, school: school as Homebrew['spell']['school'], classes: [...classes], time, range,
      components: ['В', 'С', 'М'].filter((c) => comps.has(c)).join(', '), duration: durationText, concentration,
      ritual: false, summary: text.trim().slice(0, 160) || summary, text: text.trim(), attack: false,
      save: check === 'save' ? saveAbility : null, damage: null,
    }
    const homebrew = { spell, recipe: recipe() }
    busy = true
    link.send({ type: 'wikiSave', id, draft: { section: 'homebrew', title: spell.name, summary: spell.summary, body: spell.text, visible: false, pages: [], homebrewSpell: homebrew } } as never)
    if (art !== (edit?.art ?? null)) link.send({ type: 'wikiArtwork', id, asset: art })
    registerHomebrew([homebrew])
    table.flash(`«${spell.name}» сохранено в вики мира («Своё»).`)
    onDone()
  }
</script>

<div class="sf">
  <div class="card">
    <div class="pic">
      <button class="art" onclick={() => file?.click()} disabled={busy} title="Своя картинка заклинания: PNG, JPEG или WebP до 2 МБ">
        <img src={artUrl ?? homebrewArt} alt="" />
        <span class="up"><Icon name="upload" size={16} /></span>
      </button>
      {#if art}<button class="b sm ghost" onclick={() => (art = null)} title="Вернуть заглушку">Убрать</button>{/if}
      <input type="file" accept="image/png,image/jpeg,image/webp" bind:this={file} onchange={pickArt} hidden />
    </div>
    <input class="f name" bind:value={title} placeholder="Название заклинания" maxlength="60" aria-label="Название" />
    <div class="two">
      <select class="f" bind:value={level} aria-label="Круг">
        <option value={0}>Заговор</option>
        {#each [1, 2, 3, 4, 5, 6, 7, 8, 9] as l (l)}<option value={l}>{l} круг</option>{/each}
      </select>
      <select class="f" bind:value={school} aria-label="Школа">
        {#each srd.meta.schools as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
      </select>
    </div>
    <div class="two">
      <select class="f" bind:value={time} aria-label="Время сотворения">{#each TIMES as t (t)}<option>{t}</option>{/each}</select>
      <select class="f" bind:value={range} aria-label="Дистанция">{#each RANGES as t (t)}<option>{t}</option>{/each}</select>
    </div>
    <div class="chips" aria-label="Компоненты">
      <button class="chip" class:on={comps.has('В')} onclick={() => (comps = toggle(comps, 'В'))} title="Нельзя сотворить в «Тишине»">Голос</button>
      <button class="chip" class:on={comps.has('С')} onclick={() => (comps = toggle(comps, 'С'))} title="Нужна свободная рука">Жест</button>
      <button class="chip" class:on={comps.has('М')} onclick={() => (comps = toggle(comps, 'М'))} title="Фокусировка или мешочек">Материал</button>
    </div>
    <div class="chips" aria-label="Классы">
      {#each casters as c (c.id)}
        <button class="chip" class:on={classes.has(c.id)} onclick={() => (classes = toggle(classes, c.id))}>{c.name}</button>
      {/each}
    </div>
    <textarea class="f" rows="5" bind:value={text} placeholder="Описание для игроков" aria-label="Описание"></textarea>
  </div>

  <div class="blocks">
    {#if !summoning}
    <section>
      <h4>Область</h4>
      <div class="chips">
        {#each SHAPES as [k, n] (k)}
          <button class="chip" class:on={area.shape === k} onclick={() => pickShape(k)}>{n}</button>
        {/each}
      </div>
      {#if area.shape !== 'none'}
        <div class="chips row">
          <select class="f sm" bind:value={area.feet} aria-label="Размер">{#each FEET as n (n)}<option value={n}>{area.shape === 'sphere' || area.shape === 'cylinder' || isAura ? 'радиус' : area.shape === 'cube' ? 'сторона' : 'длина'} {n} фт</option>{/each}</select>
          {#if isAura}
            {#each AURA_WHO as [k, n] (k)}<button class="chip" class:on={area.who === k} onclick={() => (area.who = k)}>{n}</button>{/each}
            <button class="chip" class:on={area.caster} onclick={() => (area.caster = !area.caster)}>и сам заклинатель</button>
          {:else if !directional}
            <select class="f sm" bind:value={area.count} aria-label="Сколько областей">{#each COUNTS.slice(0, 10) as n (n)}<option value={n}>{n === 1 ? 'одна область' : `${n} областей`}</option>{/each}</select>
          {/if}
          {#if area.shape === 'wall'}
            <select class="f sm" bind:value={area.ring} aria-label="Кольцо">{#each [0, 5, 10, 15, 20, 30] as n (n)}<option value={n}>{n ? `или кольцо радиусом ${n} фт` : 'только прямая'}</option>{/each}</select>
            <button class="chip" class:on={area.movement} onclick={() => (area.movement = !area.movement)} title="Сквозь стену нельзя пройти">Не пройти</button>
            <button class="chip" class:on={area.sight} onclick={() => (area.sight = !area.sight)} title="Сквозь стену не видно">Не видно</button>
          {/if}
        </div>
        {#if duration !== 'Мгновенная'}
          <div class="chips row" aria-label="Зона действует снова">
            <span class="dim">Действует снова:</span>
            <button class="chip" class:on={area.enter} onclick={() => (area.enter = !area.enter)}>при входе</button>
            <button class="chip" class:on={area.start} onclick={() => (area.start = !area.start)}>в начале хода</button>
            <button class="chip" class:on={area.end} onclick={() => (area.end = !area.end)}>в конце хода</button>
          </div>
          {#if isAura}
            <p class="hint">Круг идёт за заклинателем. Бафф без проверки действует на всех внутри постоянно, остальное — по выбранному поводу, не чаще раза за ход.</p>
          {:else if area.shape !== 'wall'}
            <div class="chips row" aria-label="Местность">
              <span class="dim">Местность:</span>
              <button class="chip" class:on={area.difficult} onclick={() => (area.difficult = !area.difficult)}>труднопроходимая</button>
              <button class="chip" class:on={area.obscures} onclick={() => (area.obscures = !area.obscures)}>заслоняет обзор</button>
            </div>
          {/if}
        {/if}
      {/if}
    </section>
    {#if area.shape === 'none'}
    <section>
      <h4>Цель</h4>
      <div class="chips">
        {#each [['caster', 'На себя'], ['one', 'Одно существо'], ['many', 'Несколько']] as [k, n] (k)}
          <button class="chip" class:on={target === k} onclick={() => (target = k)}>{n}</button>
        {/each}
        {#if target === 'many'}
          <select class="f sm" bind:value={count} aria-label="Сколько существ">{#each COUNTS.slice(1) as n (n)}<option value={n}>{n} существ</option>{/each}</select>
        {/if}
        {#if target !== 'caster' && level > 0}
          <select class="f sm" bind:value={perCircle} aria-label="Прибавка за круг">{#each [0, 1, 2, 3] as n (n)}<option value={n}>{n ? `+${n} за круг` : 'без прибавки'}</option>{/each}</select>
        {/if}
      </div>
    </section>
    {/if}
    <section>
      <h4>Действует на типы</h4>
      <div class="chips">
        <button class="chip" class:on={!only.size} onclick={() => (only = new Set())}>Все существа</button>
        {#each CREATURE_LIST as [id, name] (id)}
          <button class="chip" class:on={only.has(id)} onclick={() => (only = toggle(only, id))}>{name}</button>
        {/each}
      </div>
    </section>
    {/if}

    {#if summoning}
      <p class="note">Призыв: заклинатель выбирает одно существо из списка и клетку на карте; остальные встают рядом.</p>
    {:else}
    <section>
      <h4>Проверка</h4>
      <div class="chips">
        <button class="chip" class:on={check === 'none'} onclick={() => (check = 'none')}>Нет</button>
        <button class="chip" class:on={check === 'save'} onclick={() => (check = 'save')}>Спасбросок</button>
        {#if !isAura}<button class="chip" class:on={check === 'attack'} onclick={() => (check = 'attack')} title="Бросок атаки заклинанием против КЗ цели">Атака заклинанием</button>{/if}
        {#if check === 'save'}
          <select class="f sm" bind:value={saveAbility} aria-label="Характеристика">{#each ABILITIES as [a, n] (a)}<option value={a}>{n}</option>{/each}</select>
          {#if hasDamage}
            <select class="f sm" bind:value={half} aria-label="При успехе"><option value={false}>Успех: ничего</option><option value={true}>Успех: половина урона</option></select>
          {/if}
        {/if}
      </div>
    </section>
    {/if}

    <section>
      <h4>Эффекты</h4>
      {#each effects as e, i (i)}
        <div class="fx">
          {#if e.kind === 'damage' || e.kind === 'heal' || e.kind === 'tempHp'}
            <b>{e.kind === 'damage' ? 'Урон' : e.kind === 'heal' ? 'Лечение' : 'Врем. хиты'}</b>
            <select class="f sm" bind:value={e.n} aria-label="Кубов">{#each COUNTS as n (n)}<option value={n}>{n}</option>{/each}</select>
            <select class="f sm" bind:value={e.die} aria-label="Кость">{#if e.kind === 'heal'}<option value={0}>ровно</option>{/if}{#each DICE as d (d)}<option value={d}>d{d}</option>{/each}</select>
            {#if e.kind === 'damage'}
              <select class="f sm" bind:value={e.type} aria-label="Вид урона">{#each DAMAGE as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>
              <button class="chip" class:on={e.modifier} onclick={() => (e.modifier = !e.modifier)} title="Прибавить модификатор заклинательной характеристики">+ мод.</button>
            {:else}
              <button class="chip" class:on={e.modifier} onclick={() => (e.modifier = !e.modifier)} title="Прибавить модификатор заклинательной характеристики">+ мод.</button>
            {/if}
            {#if e.kind === 'heal'}<button class="chip" class:on={e.downed} onclick={() => (e.downed = !e.downed)} title="Лечит только упавших: у кого 0 хитов">только с 0 хитов</button>{/if}
          {:else if e.kind === 'buff'}
            <b>Бафф</b>
            <select class="f sm" bind:value={e.mod} aria-label="Что даёт">{#each BUFFS as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>
            {#if e.mod === 'speed'}
              <select class="f sm" bind:value={e.value} aria-label="Сколько футов">{#each [5, 10, 15, 20, 30] as n (n)}<option value={n}>+{n} фт</option>{/each}</select>
            {:else if e.mod === 'ac' || e.mod === 'saves' || e.mod === 'weapon'}
              <select class="f sm" bind:value={e.value} aria-label="Сколько">{#each [1, 2, 3, 4, 5] as n (n)}<option value={n}>+{n}</option>{/each}</select>
            {:else if e.mod === 'acBase'}
              <select class="f sm" bind:value={e.value} aria-label="Базовая КЗ">{#each [11, 12, 13, 14, 15, 16] as n (n)}<option value={n}>{n}</option>{/each}</select>
            {:else if e.mod === 'weaponDice'}
              <select class="f sm" bind:value={e.n} aria-label="Кубов">{#each COUNTS.slice(0, 6) as n (n)}<option value={n}>{n}</option>{/each}</select>
              <select class="f sm" bind:value={e.die} aria-label="Кость">{#each DICE as d (d)}<option value={d}>d{d}</option>{/each}</select>
              <select class="f sm" bind:value={e.type} aria-label="Вид урона">{#each DAMAGE as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>
            {:else if e.mod === 'saveDice'}
              <select class="f sm" bind:value={e.die} aria-label="Кость">{#each DICE as d (d)}<option value={d}>+1d{d}</option>{/each}</select>
            {:else if e.mod === 'resist'}
              <select class="f sm" bind:value={e.type} aria-label="Вид урона"><option value="all">всему урону</option>{#each DAMAGE as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>
            {:else if e.mod === 'immune'}
              <select class="f sm" bind:value={e.condition} aria-label="Состояние">{#each CONDITIONS as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select>
            {/if}
          {:else if e.kind === 'condition'}
            <b>Состояние</b>
            <select class="f sm" bind:value={e.id} aria-label="Состояние">{#each CONDITIONS as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select>
            <select class="f sm" bind:value={e.repeat} aria-label="Повторный спасбросок">
              <option value="">без повтора</option>
              {#each ABILITIES as [a, n] (a)}<option value={a}>повтор: {n}</option>{/each}
            </select>
          {:else if e.kind === 'summon'}
            <b>Призыв</b>
            <select class="f sm" bind:value={e.count} aria-label="Сколько существ">{#each COUNTS.slice(0, 8) as n (n)}<option value={n}>{n === 1 ? 'одно' : `${n} шт.`}</option>{/each}</select>
            <input class="f sm find" list="forge-monsters" bind:value={monsterQuery} placeholder="Существо из бестиария…" aria-label="Добавить существо"
              onchange={() => addCreature(e)} onkeydown={(ev) => ev.key === 'Enter' && (ev.preventDefault(), addCreature(e))} />
            <div class="picked">
              {#each e.creatures as id, k (id)}
                <span class="chip on">{monsterName(id)}<button class="x" onclick={() => e.creatures.splice(k, 1)} aria-label="Убрать {monsterName(id)}">✕</button></span>
              {:else}
                <span class="dim">Выберите хотя бы одно: при сотворении заклинатель возьмёт одно из списка.</span>
              {/each}
            </div>
          {:else if e.kind === 'teleport'}
            <b>Телепорт</b>
            <select class="f sm" bind:value={e.feet} aria-label="Дальность телепорта">{#each [10, 15, 30, 60, 90, 120, 300, 500, 1000] as n (n)}<option value={n}>до {n} фт</option>{/each}</select>
            <span class="dim">заклинатель переносится в свободную клетку</span>
          {:else if e.kind === 'light'}
            <b>Свет</b>
            <select class="f sm" bind:value={e.bright} aria-label="Яркий свет">{#each [0, 10, 20, 30, 60] as n (n)}<option value={n}>яркий {n} фт</option>{/each}</select>
            <select class="f sm" bind:value={e.dim} aria-label="Тусклый свет">{#each [10, 20, 30, 60] as n (n)}<option value={n}>тусклый ещё {n} фт</option>{/each}</select>
          {:else if e.kind === 'revive'}
            <b>Возвращение к жизни</b>
            <select class="f sm" bind:value={e.hp} aria-label="Сколько хитов">{#each [1, 0] as n (n)}<option value={n}>{n ? 'с 1 хитом' : 'с полными хитами'}</option>{/each}</select>
          {:else}
            <b>Снять</b>
            <select class="f sm" bind:value={e.id} aria-label="Состояние">{#each CONDITIONS as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select>
          {/if}
          <span class="sp"></span>
          <button class="b sm sq ghost" onclick={() => effects.splice(i, 1)} title="Убрать эффект" aria-label="Убрать эффект">✕</button>
        </div>
      {/each}
      <div class="menu">
        <button class="b sm" onclick={() => add('damage')}>+ Урон</button>
        <button class="b sm" onclick={() => add('heal')}>+ Лечение</button>
        <button class="b sm" onclick={() => add('tempHp')}>+ Врем. хиты</button>
        <button class="b sm" onclick={() => add('buff')}>+ Бафф / дебафф</button>
        <button class="b sm" onclick={() => add('condition')}>+ Состояние</button>
        <button class="b sm" onclick={() => add('cure')}>+ Снять состояние</button>
        <button class="b sm" onclick={() => add('summon')} disabled={summoning}>+ Призыв</button>
        <button class="b sm" onclick={() => add('light')} disabled={effects.some((e) => e.kind === 'light')}>+ Свет</button>
        <button class="b sm" onclick={() => add('revive')} disabled={effects.some((e) => e.kind === 'revive')}>+ Воскрешение</button>
        <button class="b sm" onclick={() => add('teleport')} disabled={effects.some((e) => e.kind === 'teleport')}>+ Телепорт</button>
      </div>
      <datalist id="forge-monsters">{#each monsters as m (m.id)}<option value={m.name}>{m.sub}</option>{/each}</datalist>
    </section>

    <section>
      <h4>Время</h4>
      <div class="chips">
        <select class="f sm" bind:value={duration} aria-label="Длительность">{#each DURATIONS as [v, n] (v)}<option value={v}>{n}</option>{/each}</select>
        {#if duration !== 'Мгновенная'}
          <button class="chip" class:on={concentration} onclick={() => (concentration = !concentration)} title="Эффект снимается, когда заклинатель теряет концентрацию">Концентрация</button>
          {#if concentration && area.shape === 'none' && !summoning}
            <button class="chip" class:on={repeat} onclick={() => (repeat = !repeat)} title="Призванное оружие: пока держится концентрация, заклинание повторяется бонусным действием без ячейки">Повтор бонусным действием</button>
          {/if}
        {/if}
      </div>
    </section>

    {#if canReact}
      <section>
        <h4>Реакция</h4>
        <div class="chips">
          <button class="chip" class:on={opportunity} onclick={() => (opportunity = !opportunity)}>Можно вместо атаки по возможности</button>
        </div>
        <p class="hint">{table.spellOpportunity ? 'Домашнее правило мира включено: заклинание появится в карточке реакции рядом с оружием.' : 'Заработает, когда в «Параметрах» мира включено домашнее правило «Заклинания вместо атаки по возможности».'}</p>
      </section>
    {/if}

    <p class="sum">{summary}</p>
  </div>
</div>
<div class="foot">
  <button class="b" onclick={onDone}>Отмена</button>
  <button class="b primary" disabled={busy} onclick={save}>Сохранить в вики мира</button>
</div>

<style>
  .sf { display: grid; grid-template-columns: 230px 1fr; gap: 12px; padding: 10px 12px; overflow: auto; flex: 1; min-height: 0; align-content: start; }
  @container forge (max-width: 640px) { .sf { grid-template-columns: 1fr; } }
  .card { display: flex; flex-direction: column; gap: 8px; }
  .card .name { font-size: 15px; }
  .pic { display: flex; align-items: flex-end; gap: 6px; }
  .art { position: relative; width: 84px; height: 84px; padding: 0; border: 1px solid var(--line); border-radius: 6px; overflow: hidden; cursor: pointer; background: var(--panel-2); }
  .art img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .art .up { position: absolute; inset: auto 0 0 0; display: grid; place-items: center; height: 22px; background: #000a; color: var(--text); opacity: 0; transition: opacity .12s; }
  .art:hover .up { opacity: 1; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .blocks { min-width: 0; }
  section { border: 1px solid var(--line); border-radius: 6px; padding: 8px 10px; margin-bottom: 8px; background: #0003; }
  h4 { margin: 0 0 6px; font: 600 12px var(--sans); text-transform: uppercase; letter-spacing: .6px; color: var(--brass); }
  .chips { align-items: center; }
  .chips.row { margin-top: 6px; }
  .f.sm { height: 24px; padding: 0 6px; font-size: 12px; width: auto; }
  .fx { display: flex; flex-wrap: wrap; gap: 5px; align-items: center; border: 1px solid var(--line); border-radius: 5px; padding: 5px 7px; margin-bottom: 5px; background: var(--panel-2); font-size: 12px; }
  .fx b { min-width: 74px; color: var(--text); }
  .sp { flex: 1; }
  .find { flex: 1 1 160px; }
  .picked { flex-basis: 100%; display: flex; flex-wrap: wrap; gap: 4px; }
  .picked .x { background: none; border: 0; color: inherit; cursor: pointer; padding: 0 0 0 2px; font-size: 11px; }
  .dim { color: var(--dim); }
  .hint { margin: 6px 0 0; font-size: 12px; color: var(--dim); }
  .note { margin: 0 0 8px; font-size: 12px; color: var(--muted); }
  .menu { display: grid; grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); gap: 4px; margin-top: 6px; }
  .sum { margin: 0; font-size: 12px; color: var(--text); background: #ff640012; border: 1px dashed #ff640066; border-radius: 6px; padding: 7px 9px; }
  .foot { display: flex; justify-content: flex-end; gap: 6px; padding: 8px 12px; border-top: 1px solid var(--line); }
</style>
