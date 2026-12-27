// Состояние стола на клиенте: применяет события сервера. Источник правды — сервер.
import type { Encounter } from '../protocol/Encounter'
import type { Handout } from '../protocol/Handout'
import type { NotesVersion } from '../protocol/NotesVersion'
import type { PartyNotes } from '../protocol/PartyNotes'
import type { Quest } from '../protocol/Quest'
import type { SessionRecap } from '../protocol/SessionRecap'
import type { MediaLibrary } from '../protocol/MediaLibrary'
import type { DungeonPreview } from '../protocol/DungeonPreview'
import type { SettingValues } from '../protocol/SettingValues'
import type { RollTable } from '../protocol/RollTable'
import type { HouseRules } from '../protocol/dnd5e/HouseRules'
import type { Stash } from '../protocol/dnd5e/Stash'
import type { OwnContent } from '../protocol/dnd5e/OwnContent'
import { registerOwn } from '../own/own.svelte'
import { economyOf, houseRulesOf, levelAfterRestOf, stashOf, shopOf, spellOpportunityOf } from '../economy/data'
import { registerHomebrew, type Homebrew } from '../hero/srd'
import { asHero, type Character } from '../hero/character'
import type { CompendiumPack } from '../protocol/CompendiumPack'
import type { GameSystemInfo } from '../protocol/GameSystemInfo'
import type { ChatEntry } from '../protocol/ChatEntry'
import type { HeroSummary } from '../protocol/HeroSummary'
import type { Area } from '../protocol/Area'
import type { Article } from '../protocol/Article'
import type { ArticleMeta } from '../protocol/ArticleMeta'
import type { WikiHit } from '../protocol/WikiHit'
import type { WikiFilter } from '../protocol/WikiFilter'
import { shownHits, shownMeta } from '../i18n/wiki'
import { keepNames } from '../i18n/screen'
import type { CombatView } from '../protocol/CombatView'
import type { CombatReward } from '../protocol/dnd5e/CombatReward'
import type { Calendar } from '../protocol/Calendar'
import type { RollResult } from '../protocol/RollResult'
import type { Boundary } from '../protocol/Boundary'
import type { CombatPrompt } from '../protocol/CombatPrompt'
import type { MovementView } from '../protocol/MovementView'
import type { PlacedArea } from '../protocol/PlacedArea'
import type { Incoming, Intent } from '../intent'
import type { Library } from '../protocol/Library'
import type { Me } from '../protocol/Me'
import type { Note } from '../protocol/Note'
import type { PlayerPublic } from '../protocol/PlayerPublic'
import type { Scene } from '../protocol/Scene'
import type { SceneContent } from '../protocol/SceneContent'
import type { SceneObject } from '../protocol/SceneObject'
import type { ServerMsg } from '../protocol/ServerMsg'
import type { Token } from '../protocol/Token'
import type { Actor } from '../protocol/Actor'
import type { TemplateData } from '../protocol/TemplateData'

/** Заготовка токена: запись персонажа мастера (тип `npc`). */
export type TokenTemplate = Actor<TemplateData>
import type { Recipe } from '../protocol/dnd5e/Recipe'
import type { Light } from '../protocol/Light'
import type { Mechanism } from '../protocol/Mechanism'
import type { PassageCard } from '../protocol/PassageCard'
import type { Zone } from '../protocol/Zone'
import type { ZoneCheck } from '../protocol/ZoneCheck'
import type { MechanismCheck } from '../protocol/MechanismCheck'
import type { TrapMark } from '../protocol/TrapMark'
import type { Drawing } from '../protocol/Drawing'
import type { VisionView } from '../protocol/VisionView'
import type { Wall } from '../protocol/Wall'
import type { AudibleTrack } from '../protocol/AudibleTrack'
import type { BattleVisual } from '../protocol/dnd5e/BattleVisual'
import type { AttackChoice } from '../protocol/dnd5e/AttackChoice'
import type { TokenDefense } from '../protocol/dnd5e/TokenDefense'

/** Канал к серверу: у игрока — WebSocket, у мастера — Tauri. */
export interface TableLink {
  send(msg: Intent): void
  /** Адрес картинки мира, пригодный для загрузки текстуры. */
  mediaUrl(asset: string): Promise<string>
  /** Загрузить картинку в мир (портрет); вернёт имя ассета или `null`. */
  uploadImage(blob: Blob, ext: string): Promise<string | null>
  readSound(asset: string): Promise<ArrayBuffer>
  uploadSound?(blob: Blob): Promise<string>
}

/** Линейка: концы — клетки [col1, row1, col2, row2]. */
export interface Ruler { color: string; points: [number, number, number, number] }
export interface MapPing { id: number; color: string; x: number; y: number; at: number }

const CHAT_LIMIT = 300

export class TableState {
  me = $state<Me | null>(null)
  /** Игровая система мира; `readOnly` — почему мир открыт только для чтения. */
  gameSystem = $state<GameSystemInfo | null>(null)
  /** Параметры мира. */
  settings = $state<SettingValues>({ values: {} })
  /** Медиатека мира (только у мастера). */
  media = $state<MediaLibrary | null>(null)
  /** Последний предпросмотр генератора подземелий (форма мастера). */
  dungeonPreview = $state<DungeonPreview | null>(null)
  /** Сцена на экране (у игрока — всегда активная). */
  scene = $state<Scene | null>(null)
  calendar = $state<Calendar | null>(null)
  tokens = $state<Token[]>([])
  objects = $state<SceneObject[]>([])
  notes = $state<Note[]>([])
  /** Стены и двери, источники света (только у мастера). */
  walls = $state<Wall[]>([])
  lights = $state<Light[]>([])
  /** Механизмы сцены (игрокам — видимые и без связей). */
  mechanisms = $state<Mechanism[]>([])
  /** Последняя проверка связей механизма (у мастера). */
  mechanismCheck = $state<MechanismCheck | null>(null)
  /** Зоны сцены (игрокам — только открытые и без содержимого). */
  zones = $state<Zone[]>([])
  /** Последняя проверка зоны (у мастера). */
  zoneCheck = $state<ZoneCheck | null>(null)
  /** Карточка перехода, на который встал токен. */
  passage = $state<PassageCard | null>(null)
  /** Разовый звук зоны: играется, когда меняется номер. */
  cue = $state<{ n: number; asset: string; volume: number } | null>(null)
  /** Найденные ловушки (игрокам — метки без описания). */
  traps = $state<TrapMark[]>([])
  /** Рисунки сцены (видят все на сцене). */
  drawings = $state<Drawing[]>([])
  /** Туман и зрение: что видят игроки (у мастера — для предпросмотра). */
  vision = $state<VisionView>({ revealed: [], eyes: [], lights: [], doors: [], explored: [] })
  /** Активная сцена глазами героя, в которого вселился мастер. */
  eyes = $state<SceneContent | null>(null)
  library = $state<Library | null>(null)
  templates = $state<TokenTemplate[]>([])
  /** Таблицы случайных результатов (только у мастера). */
  rollTables = $state<RollTable[]>([])
  roster = $state<PlayerPublic[]>([])
  /** Все герои мира кратко (видят все). */
  heroes = $state<HeroSummary[]>([])
  /** Герои целиком: игроку — свои, мастеру — все. */
  characters = $state<Character[]>([])
  chat = $state<ChatEntry[]>([])
  /** Новый бросок, который видит этот участник: катятся 3D-кубики. */
  onRoll: ((roll: RollResult) => void) | null = null
  /** Кто-то попросил остановить сцену (только у мастера). */
  xCard = $state(false)
  /** «Границы и вуали» стола. */
  boundaries = $state<Boundary[]>([])
  /** Реакция, которую сейчас решает этот участник. */
  prompt = $state<CombatPrompt | null>(null)
  whisperSound = $state(localStorage.getItem('rustforge.whisperSound') !== 'off')
  whisperCount = $state(0)
  /** Линейки других участников (своя рисуется локально). */
  rulers = $state<Record<string, Ruler>>({})
  /** Ответ сервера на предпросмотр маршрута перетаскиваемого токена. */
  pathPreview = $state<{ token: string; to: [number, number]; path: [number, number][]; feet: number; reachable: boolean } | null>(null)
  pings = $state<MapPing[]>([])
  notice = $state<string | null>(null)
  /** Вики: оглавление (null — ещё не запрошено), результаты поиска, открытая статья. */
  wikiCatalog = $state<ArticleMeta[] | null>(null)
  /** Пакеты компендиумов (системы и мира). */
  wikiPacks = $state<CompendiumPack[]>([])
  wikiHits = $state<{ req: number; hits: WikiHit[]; total: number; micros: number } | null>(null)
  /** Последний запрос поиска: по-английски ответ дополняется здесь же. */
  wikiAsk: { req: number; query: string; filter: WikiFilter } | null = null
  wikiTarget = $state<string | null>(null)
  monsterArt = $state<Record<string, string>>({})
  soundMix = $state<AudibleTrack[]>([])
  playbackReports = $state<Record<string, Extract<ServerMsg, { type: 'playbackReport' }>>>({})
  recipes = $state<Recipe[]>([])
  economyActive = $state(false)
  /** Домашнее правило: уровень только после долгого отдыха. */
  levelAfterRest = $state(false)
  spellOpportunity = $state(false)
  stash = $state<Stash>({ items: [], coins: { gp: 0, sp: 0, cp: 0 } })
  /** Своё содержимое мастера: ему — всё, игрокам — открытое. */
  own = $state.raw<OwnContent[]>([])
  houseRules = $state<HouseRules>({ pickBreaks: false, failSprings: false, singleClass: false })
  /** Статья, которую мастер показал игрокам. */
  wikiShown = $state<Article | null>(null)
  /** Картинка поверх стола; `to` — кому показана (у мастера, пусто — всем; после входа неизвестно). */
  shownImage = $state<{ asset: string; to?: string[] } | null>(null)
  /** Сохранённые встречи (только у мастера). */
  encounters = $state<Encounter[]>([])
  /** Задания: игрокам — только открытые цели и награды. */
  quests = $state<Quest[]>([])
  /** Показанное и оставленное в журнале. */
  handouts = $state<Handout[]>([])
  partyNotes = $state<PartyNotes>({ text: '', by: '', at: 0, writer: null })
  notesVersions = $state<NotesVersion[]>([])
  /** Черновик итогов сессии (только у мастера). */
  recap = $state<SessionRecap | null>(null)
  /** Бой на столе. */
  combat = $state<CombatView | null>(null)
  /** Мастеру: что отменит кнопка «Отменить» в бою. */
  combatUndo = $state<string | null>(null)
  combatReward = $state<CombatReward | null>(null)
  movement = $state<MovementView | null>(null)
  /** Как зовут мастера. */
  masterName = $state('Мастер')
  /** Мастер поставил игру на паузу. */
  paused = $state(false)
  /** Шаблоны областей других участников. */
  areas = $state<Record<string, { color: string; area: PlacedArea }>>({})
  /** Статьи вики, уже приходившие (монстры для карточек токенов). */
  wikiCache = $state<Record<string, Article>>({})
  /** Шаблон области заклинания, который ставят на карту (только у себя). */
  /** `action` — действие героя из списка системы (сотворить по шаблону). */
  /** `ability` — способность существа с областью (дыхание). */
  areaTemplate = $state<{ ability?: { source: string; name: string; legendary?: boolean }; moveImage?: { source: string; key: string }; area: Area; label: string; spell?: string; hero?: string; run?: unknown } | null>(null)
  placedArea = $state<PlacedArea | null>(null)
  areaPreviewRequest = $state(0)
  areaPreview = $state<{ request: number; area: PlacedArea; targets: string[] } | null>(null)
  /** Ждём щелчка по цели: действие героя (`hero` + `action`) или атака монстра. */
  /** Призыв: существо выбрано, ждём щелчок по клетке. `run` — намерение с `$cell`. */
  summonPick = $state<{ knock?: boolean; hand?: { guide: boolean; cell?: [number, number] }; hero: string; label: string; hint?: string; choices: { id: string; name: string }[]; choice: string; run: unknown } | null>(null)
  attackPick = $state<{ source: string; attack?: AttackChoice; hero?: string; run?: unknown
    group?: { hero: string; spell: string; label: string; circle: number | null; max: number; repeat: boolean; ids: string[]; area?: string; center: [number, number] | null; variant?: string }
  } | null>(null)
  /** КЗ и скорость токенов, как их посчитал сервер. */
  defense = $state<Record<string, TokenDefense>>({})
  /** Почему засада и захват сейчас невозможны: токен → действие → причина. */
  limits = $state<Record<string, Record<string, string>>>({})
  /** Чей токен готовит действие (открыто окно «Подготовка»). */
  readyFor = $state<string | null>(null)
  /** Действия персонажей, присланные системой по запросу листа. */
  systemActions = $state<Record<string, unknown[]>>({})
  battleVisuals = $state<{ id: number; at: number; visual: BattleVisual }[]>([])
  #visualId = 0
  /** Сцена на экране удалена — мастеру нужно перейти на другую. */
  lostScene = $state(false)

  #pingId = 0
  #noticeTimer: ReturnType<typeof setTimeout> | null = null
  #walks = new Map<string, [number, number][]>()

  #here(sceneId: string) {
    return this.scene?.id === sceneId
  }

  #show(c: SceneContent) {
    if (this.scene?.id !== c.scene.id) {
      this.areaTemplate = null
      this.placedArea = null
      this.areaPreview = null
      this.attackPick = null
      this.summonPick = null
      this.battleVisuals = []
      this.passage = null
    }
    this.scene = c.scene
    this.calendar = c.calendar
    this.tokens = c.tokens
    this.objects = c.objects
    this.walls = c.walls
    this.lights = c.lights
    this.mechanisms = c.mechanisms ?? []
    this.mechanismCheck = null
    this.zones = c.zones ?? []
    this.zoneCheck = null
    this.traps = c.traps ?? []
    this.drawings = c.drawings ?? []
    this.vision = c.vision
    this.soundMix = []
    this.playbackReports = {}
    this.rulers = {}
    this.areas = {}
    this.#walks.clear()
    this.lostScene = false
  }

  apply(msg: Incoming) {
    this.#take(msg)
    keepNames([...new Set([...this.roster, ...this.heroes, ...this.characters].map((x) => x.name).filter((n) => n && n !== 'Безымянный герой'))])
  }

  /** Сообщения, которые к столу не относятся (вход, ping), игнорируются. */
  #take(msg: Incoming) {
    // Ответ системы на запрос действий персонажа (системы из пакета).
    const raw = msg as unknown as { event?: string; actor?: string; actions?: unknown[] }
    if (raw.event === 'actions' && raw.actor && Array.isArray(raw.actions)) {
      this.systemActions = { ...this.systemActions, [raw.actor]: raw.actions }
      return
    }
    switch (msg.type) {
      case 'snapshot':
        this.me = msg.table.me
        this.paused = msg.table.paused ?? false
        this.masterName = msg.table.masterName || 'Мастер'
        this.#show(msg.table.content)
        this.eyes = msg.table.eyes ?? null
        this.notes = msg.table.notes
        this.library = msg.table.library
        this.templates = msg.table.templates
        this.rollTables = msg.table.rollTables ?? []
        this.roster = msg.table.roster
        this.heroes = msg.table.heroes
        this.characters = msg.table.characters.map(asHero)
        this.chat = msg.table.chat
        this.combat = msg.table.combat
        this.movement = msg.table.movement
        this.prompt = msg.table.prompt ?? null
        this.boundaries = msg.table.boundaries
        this.monsterArt = msg.table.monsterArt ?? {}
        this.soundMix = msg.table.soundMix ?? []
        this.gameSystem = msg.table.gameSystem
        if (this.shownImage?.asset !== msg.table.shownImage) {
          this.shownImage = msg.table.shownImage ? { asset: msg.table.shownImage } : null
        }
        this.encounters = msg.table.encounters ?? []
        this.quests = msg.table.quests ?? []
        this.handouts = msg.table.handouts ?? []
        if (msg.table.partyNotes) this.partyNotes = msg.table.partyNotes
        this.settings = msg.table.settings ?? { values: {} }
        this.media = msg.table.media ?? null
        ;({ recipes: this.recipes, economyActive: this.economyActive } = economyOf(msg.table))
        registerHomebrew((msg.table as { homebrewSpells?: Homebrew[] }).homebrewSpells ?? [])
        this.setOwn((msg.table as { ownContent?: OwnContent[] }).ownContent ?? [])
        this.levelAfterRest = levelAfterRestOf(msg.table)
        this.spellOpportunity = spellOpportunityOf(msg.table)
        this.stash = stashOf(msg.table)
        this.houseRules = houseRulesOf(msg.table)
        break
      case 'trapTriggered':
        this.flash(`Ловушка остановила движение: ${msg.token}`)
        break
      case 'eyes':
        this.eyes = msg.content
        break
      case 'sceneSwitch':
        this.#show(msg.content)
        this.notes = []
        break
      case 'soundMix':
        if (this.#here(msg.sceneId)) this.soundMix = msg.tracks
        break
      case 'playbackReport':
        if (this.#here(msg.sceneId)) this.playbackReports[msg.player] = msg
        break
      case 'scene':
        if (this.#here(msg.scene.id)) this.scene = msg.scene
        break
      case 'calendar':
        if (this.scene?.campaignId === msg.campaignId) this.calendar = msg.calendar
        break
      case 'tokenUpsert':
        if (this.#here(msg.sceneId)) upsert(this.tokens, msg.token)
        break
      case 'pathPreview':
        this.pathPreview = { token: msg.token, to: msg.to, path: msg.path, feet: msg.feet, reachable: msg.reachable }
        break
      case 'tokenWalk':
        if (this.#here(msg.sceneId)) {
          // Владелец уже получил полный маршрут: та же клетка без пути (его
          // часть скрыта от остальных) не должна оборвать шаги.
          const now = this.tokens.find((t) => t.id === msg.token.id)
          if (!msg.path.length && now?.col === msg.token.col && now.row === msg.token.row) {
            upsert(this.tokens, msg.token)
            break
          }
          const previous = this.#walks.get(msg.token.id)
          const end = previous?.at(-1)
          const start = msg.path[0]
          const path = previous && end && start && end[0] === start[0] && end[1] === start[1]
            ? [...previous, ...msg.path.slice(1)]
            : msg.path
          this.#walks.set(msg.token.id, path)
          upsert(this.tokens, msg.token)
        }
        break
      case 'tokenRemove':
        if (this.#here(msg.sceneId)) {
          this.#walks.delete(msg.id)
          this.tokens = this.tokens.filter((t) => t.id !== msg.id)
        }
        break
      case 'objectUpsert':
        if (this.#here(msg.sceneId)) upsert(this.objects, msg.object)
        break
      case 'objectRemove':
        if (this.#here(msg.sceneId)) this.objects = this.objects.filter((o) => o.id !== msg.id)
        break
      case 'wallUpsert':
        if (this.#here(msg.sceneId)) upsert(this.walls, msg.wall)
        break
      case 'wallRemove':
        if (this.#here(msg.sceneId)) this.walls = this.walls.filter((w) => w.id !== msg.id)
        break
      case 'lightUpsert':
        if (this.#here(msg.sceneId)) upsert(this.lights, msg.light)
        break
      case 'lightRemove':
        if (this.#here(msg.sceneId)) this.lights = this.lights.filter((l) => l.id !== msg.id)
        break
      case 'mechanismUpsert':
        if (this.#here(msg.sceneId)) upsert(this.mechanisms, msg.mechanism)
        break
      case 'mechanismRemove':
        if (this.#here(msg.sceneId)) this.mechanisms = this.mechanisms.filter((m) => m.id !== msg.id)
        break
      case 'trapMarks':
        if (this.#here(msg.sceneId)) this.traps = msg.traps
        break
      case 'zoneUpsert':
        if (this.#here(msg.sceneId)) upsert(this.zones, msg.zone)
        break
      case 'zoneRemove':
        if (this.#here(msg.sceneId)) this.zones = this.zones.filter((z) => z.id !== msg.id)
        break
      case 'zoneCheck':
        this.zoneCheck = msg.check
        break
      case 'passage':
        this.passage = msg.card
        break
      case 'soundCue':
        this.cue = { n: (this.cue?.n ?? 0) + 1, asset: msg.asset, volume: msg.volume }
        break
      case 'mechanismCheck':
        this.mechanismCheck = msg.check
        break
      case 'drawingUpsert':
        if (this.#here(msg.sceneId)) upsert(this.drawings, msg.drawing)
        break
      case 'drawingRemove':
        if (this.#here(msg.sceneId)) {
          const gone = new Set(msg.ids)
          this.drawings = this.drawings.filter((d) => !gone.has(d.id))
        }
        break
      case 'vision':
        if (this.#here(msg.sceneId)) this.vision = msg.vision
        break
      case 'noteUpsert':
        if (this.#here(msg.sceneId)) upsert(this.notes, msg.note)
        break
      case 'noteRemove':
        if (this.#here(msg.sceneId)) this.notes = this.notes.filter((n) => n.id !== msg.id)
        break
      case 'sceneRemove':
        if (this.#here(msg.sceneId)) this.lostScene = true
        break
      case 'library':
        this.library = msg.library
        break
      case 'rollTables':
        this.rollTables = msg.tables
        break
      case 'templates':
        this.templates = msg.templates
        break
      case 'roster':
        this.roster = msg.players
        break
      case 'heroes':
        this.heroes = msg.heroes
        break
      case 'characterUpsert':
        upsert(this.characters, asHero(msg.character))
        break
      case 'characterRemove':
        this.characters = this.characters.filter((c) => c.id !== msg.id)
        break
      case 'chat':
        if (this.me && msg.entry.body.kind === 'text' && msg.entry.author.id !== this.me.id
          && ((msg.entry.audience.kind === 'whisper' && msg.entry.audience.to.includes(this.me.id))
            || (msg.entry.audience.kind === 'master' && this.me.isMaster))
          && !this.chat.some((entry) => entry.id === msg.entry.id)) {
          this.whisperCount++
        }
        if (this.onRoll && !this.chat.some((entry) => entry.id === msg.entry.id)) {
          const body = msg.entry.body
          if (body.kind === 'roll') this.onRoll(body.roll)
          else if (body.kind === 'strike') this.onRoll(body.outcome.roll)
        }
        upsert(this.chat, msg.entry)
        if (this.chat.length > CHAT_LIMIT) this.chat.splice(0, this.chat.length - CHAT_LIMIT)
        break
      case 'combatReward':
        if (this.#here(msg.reward.sceneId)) this.combatReward = msg.reward
        break
      case 'tokenDefense':
        this.defense[msg.token] = msg.defense
        break
      case 'limits':
        this.limits[msg.token] = msg.reasons
        break
      case 'battleAreaPreview':
        if (this.#here(msg.sceneId) && this.placedArea && this.areaPreviewRequest === msg.request) {
          this.areaPreview = { request: msg.request, area: msg.area, targets: msg.targets }
        }
        break
      case 'battleVisual':
        if (this.#here(msg.sceneId)) {
          this.battleVisuals = [...this.battleVisuals.slice(-11), { id: ++this.#visualId, at: performance.now(), visual: msg.visual }]
        }
        break
      case 'ruler':
        if (msg.by === this.me?.id) break
        if (msg.points && this.#here(msg.sceneId)) this.rulers[msg.by] = { color: msg.color, points: msg.points }
        else delete this.rulers[msg.by]
        break
      case 'mapPing':
        if (!this.#here(msg.sceneId)) break
        this.pings.push({ id: ++this.#pingId, color: msg.color, x: msg.x, y: msg.y, at: performance.now() })
        setTimeout(() => (this.pings = this.pings.filter((p) => performance.now() - p.at < 1900)), 2000)
        break
      case 'wikiCatalog':
        this.wikiCatalog = msg.articles
        this.wikiPacks = msg.packs
        break
      case 'recipes':
        this.recipes = msg.recipes
        this.economyActive = msg.economyActive
        break
      case 'levelRule':
        this.levelAfterRest = msg.levelAfterRest
        break
      case 'stash':
        this.stash = msg.stash
        break
      case 'ownContent':
        this.setOwn(msg.content)
        break
      case 'houseRules':
        this.houseRules = msg.rules
        break
      case 'opportunityRule':
        this.spellOpportunity = msg.spellOpportunity
        break
      case 'wikiResults':
        // Ответ на устаревший запрос не нужен.
        if (!this.wikiHits || msg.req >= this.wikiHits.req) {
          const ask = this.wikiAsk?.req === msg.req ? this.wikiAsk : null
          const found = ask ? shownHits(this.wikiCatalog, msg.hits, msg.total, ask.query, ask.filter) : msg
          this.wikiHits = { req: msg.req, hits: found.hits, total: found.total, micros: msg.micros }
        }
        break
      case 'wikiArticle':
        this.wikiCache[msg.article.meta.id] = msg.article
        break
      case 'combat':
        this.combat = msg.combat
        if (!msg.combat) this.combatUndo = null
        break
      case 'combatUndo':
        this.combatUndo = msg.label
        break
      case 'masterName':
        this.masterName = msg.name
        if (this.me?.isMaster) this.me = { ...this.me, name: msg.name }
        break
      case 'paused':
        this.paused = msg.paused
        if (!this.me?.isMaster) this.flash(msg.paused ? 'Мастер поставил игру на паузу.' : 'Игра продолжается.')
        break
      case 'xCard':
        this.xCard = true
        break
      case 'boundaries':
        this.boundaries = msg.boundaries
        break
      case 'combatPrompt':
        this.prompt = msg.prompt
        break
      case 'movement':
        this.movement = msg.movement
        break
      case 'areaTemplate':
        if (msg.by === this.me?.id) break
        if (msg.template && this.#here(msg.sceneId)) this.areas[msg.by] = { color: msg.color, area: msg.template }
        else delete this.areas[msg.by]
        break
      case 'wikiChanged': {
        // Игроку о закрытой статье существа приходит только картинка для токена.
        if (this.wikiCatalog && (this.me?.isMaster || msg.meta.visible)) upsert(this.wikiCatalog, msg.meta)
        const hit = this.wikiHits?.hits.find((h) => h.meta.id === msg.meta.id)
        if (hit) hit.meta = shownMeta(msg.meta)
        if (this.wikiShown?.meta.id === msg.meta.id) this.wikiShown.meta = msg.meta
        if (this.wikiCache[msg.meta.id]) this.wikiCache[msg.meta.id].meta = msg.meta
        if (msg.meta.id.startsWith('monster/')) {
          const id = msg.meta.id.slice('monster/'.length)
          if (msg.meta.art) this.monsterArt[id] = msg.meta.art.asset
          else delete this.monsterArt[id]
        }
        break
      }
      case 'wikiRemoved':
        if (this.wikiCatalog) this.wikiCatalog = this.wikiCatalog.filter((m) => m.id !== msg.id)
        if (this.wikiHits?.hits.some((h) => h.meta.id === msg.id)) {
          this.wikiHits.hits = this.wikiHits.hits.filter((h) => h.meta.id !== msg.id)
          this.wikiHits.total--
        }
        if (this.wikiShown?.meta.id === msg.id) this.wikiShown = null
        delete this.wikiCache[msg.id]
        break
      case 'wikiShown':
        this.wikiShown = msg.article
        break
      case 'imageShown':
        this.shownImage = msg.asset ? { asset: msg.asset, to: msg.to ?? [] } : null
        break
      case 'encounters':
        this.encounters = msg.encounters
        break
      case 'quests':
        this.quests = msg.quests
        break
      case 'handouts':
        this.handouts = msg.handouts
        break
      case 'partyNotes':
        this.partyNotes = msg.notes
        break
      case 'notesVersions':
        this.notesVersions = msg.versions
        break
      case 'recap':
        this.recap = msg.recap
        break
      case 'settings':
        this.settings = msg.settings
        break
      case 'media':
        this.media = msg.media
        break
      case 'dungeonPreview':
        this.dungeonPreview = msg.preview
        break
      case 'denied':
        this.flash(msg.reason)
        break
    }
  }

  setOwn(list: OwnContent[]) {
    registerOwn(list)
    this.own = list
  }

  resetWiki() {
    this.wikiCatalog = null
    this.wikiHits = null
    this.wikiShown = null
    this.shownImage = null
    this.wikiTarget = null
    this.wikiCache = {}
    this.monsterArt = {}
  }

  /** Параметр мира (раздел `core`) или значение по умолчанию. */
  setting<T>(scope: string, key: string, fallback: T): T {
    const v = this.settings.values[scope]?.[key]
    return v === undefined || v === null ? fallback : (v as T)
  }

  flash(text: string) {
    this.notice = text
    if (this.#noticeTimer) clearTimeout(this.#noticeTimer)
    this.#noticeTimer = setTimeout(() => (this.notice = null), 3500)
  }

  guideHand(token: Token) {
    if (!this.canMove(token) || !token.character) return
    this.attackPick = this.areaTemplate = null
    this.summonPick = { hero: token.character, label: 'Управление рукой', choices: [], choice: '', run: null, hand: { guide: true } }
  }

  /** Может ли текущий участник двигать токен (сервер всё равно проверит). */
  canMove(t: Token): boolean {
    if (!this.me) return false
    if (this.me.isMaster) return true
    // Токен героя слушается владельца героя, даже если у самого токена владельца нет.
    const hero = this.character(t.character)
    return !t.hidden && (t.owner === this.me.id || (!!hero && hero.owner === this.me.id)) && !hero?.masterControlled
  }

  /** Токен этого игрока: свой или своего героя, кто бы им сейчас ни управлял. */
  isMine(t: Token): boolean {
    const me = this.me?.id
    return !!me && (t.owner === me || this.character(t.character)?.owner === me)
  }

  /** Доступно ли перемещение по карте в текущем ходу. */
  canWalk(t: Token): boolean {
    if (this.paused && !this.me?.isMaster) return false
    return !shopOf(t) && this.canMove(t) && (!this.inCombat || this.turnMovement?.token === t.id)
  }

  playerName(id: string | null): string {
    if (!id || id === 'master') return this.masterName
    return this.roster.find((p) => p.id === id)?.name ?? '—'
  }

  character(id: string | null | undefined): Character | undefined {
    return id ? this.characters.find((c) => c.id === id) : undefined
  }

  hero(id: string | null | undefined): HeroSummary | undefined {
    return id ? this.heroes.find((h) => h.id === id) : undefined
  }

  /** Токен, чей сейчас ход. */
  get turnToken(): string | null {
    return this.inCombat ? this.combat!.turn : null
  }

  /** Бой идёт на этой сцене: начат здесь или сюда перешёл его участник. */
  get inCombat(): boolean {
    const c = this.combat
    return !!c && (c.sceneId === this.scene?.id || c.order.some((x) => this.tokens.some((t) => t.id === x.token)))
  }

  get turnMovement(): MovementView | null {
    return this.movement?.sceneId === this.scene?.id && this.movement?.token === (this.combat?.loose ?? this.turnToken)
      ? this.movement
      : null
  }

  takeWalk(id: string) {
    const path = this.#walks.get(id)
    this.#walks.delete(id)
    return path
  }

  get isActiveScene(): boolean {
    return !this.library || this.library.activeSceneId === this.scene?.id
  }
}

function upsert<T extends { id: string | number }>(list: T[], item: T) {
  const i = list.findIndex((x) => x.id === item.id)
  if (i >= 0) list[i] = item
  else list.push(item)
}

/** id для новых сущностей мастера (нужен заранее для отмены/повтора). */
export function newId(): string {
  // getRandomValues доступен и игрокам, открывшим стол по HTTP в локальной сети.
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, '0')).join('')
}
