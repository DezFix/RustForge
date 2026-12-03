// Состояние стола на клиенте: применяет события сервера. Источник правды — сервер.
import type { Character } from '../protocol/Character'
import type { ChatEntry } from '../protocol/ChatEntry'
import type { HeroSummary } from '../protocol/HeroSummary'
import type { Area } from '../protocol/Area'
import type { Article } from '../protocol/Article'
import type { ArticleMeta } from '../protocol/ArticleMeta'
import type { WikiHit } from '../protocol/WikiHit'
import type { CombatView } from '../protocol/CombatView'
import type { PlacedArea } from '../protocol/PlacedArea'
import type { ClientMsg } from '../protocol/ClientMsg'
import type { Library } from '../protocol/Library'
import type { Me } from '../protocol/Me'
import type { Note } from '../protocol/Note'
import type { PlayerPublic } from '../protocol/PlayerPublic'
import type { Scene } from '../protocol/Scene'
import type { SceneContent } from '../protocol/SceneContent'
import type { SceneObject } from '../protocol/SceneObject'
import type { ServerMsg } from '../protocol/ServerMsg'
import type { Token } from '../protocol/Token'
import type { TokenTemplate } from '../protocol/TokenTemplate'
import type { Light } from '../protocol/Light'
import type { VisionView } from '../protocol/VisionView'
import type { Wall } from '../protocol/Wall'

/** Канал к серверу: у игрока — WebSocket, у мастера — Tauri. */
export interface TableLink {
  send(msg: ClientMsg): void
  /** Адрес картинки мира, пригодный для загрузки текстуры. */
  mediaUrl(asset: string): Promise<string>
  /** Загрузить картинку в мир (портрет); вернёт имя ассета или `null`. */
  uploadImage(blob: Blob, ext: string): Promise<string | null>
}

/** Линейка: концы — клетки [col1, row1, col2, row2]. */
export interface Ruler { color: string; points: [number, number, number, number] }
export interface MapPing { id: number; color: string; x: number; y: number; at: number }

const CHAT_LIMIT = 300

export class TableState {
  me = $state<Me | null>(null)
  /** Сцена на экране (у игрока — всегда активная). */
  scene = $state<Scene | null>(null)
  tokens = $state<Token[]>([])
  objects = $state<SceneObject[]>([])
  notes = $state<Note[]>([])
  /** Стены и двери, источники света (только у мастера). */
  walls = $state<Wall[]>([])
  lights = $state<Light[]>([])
  /** Туман и зрение: что видят игроки (у мастера — для предпросмотра). */
  vision = $state<VisionView>({ revealed: [], eyes: [], lights: [] })
  library = $state<Library | null>(null)
  templates = $state<TokenTemplate[]>([])
  roster = $state<PlayerPublic[]>([])
  /** Все герои мира кратко (видят все). */
  heroes = $state<HeroSummary[]>([])
  /** Герои целиком: игроку — свои, мастеру — все. */
  characters = $state<Character[]>([])
  chat = $state<ChatEntry[]>([])
  /** Линейки других участников (своя рисуется локально). */
  rulers = $state<Record<string, Ruler>>({})
  pings = $state<MapPing[]>([])
  notice = $state<string | null>(null)
  /** Вики: оглавление (null — ещё не запрошено), результаты поиска, открытая статья. */
  wikiCatalog = $state<ArticleMeta[] | null>(null)
  wikiHits = $state<{ req: number; hits: WikiHit[]; total: number; micros: number } | null>(null)
  wikiArticle = $state<Article | null>(null)
  /** Статья, которую мастер показал игрокам. */
  wikiShown = $state<Article | null>(null)
  /** Бой на столе. */
  combat = $state<CombatView | null>(null)
  /** Шаблоны областей других участников. */
  areas = $state<Record<string, { color: string; area: PlacedArea }>>({})
  /** Статьи вики, уже приходившие (монстры для карточек токенов). */
  wikiCache = $state<Record<string, Article>>({})
  /** Шаблон области заклинания, который ставят на карту (только у себя). */
  areaTemplate = $state<{ area: Area; label: string } | null>(null)
  /** Сцена на экране удалена — мастеру нужно перейти на другую. */
  lostScene = $state(false)

  #pingId = 0
  #noticeTimer: ReturnType<typeof setTimeout> | null = null

  #here(sceneId: string) {
    return this.scene?.id === sceneId
  }

  #show(c: SceneContent) {
    this.scene = c.scene
    this.tokens = c.tokens
    this.objects = c.objects
    this.walls = c.walls
    this.lights = c.lights
    this.vision = c.vision
    this.rulers = {}
    this.areas = {}
    this.lostScene = false
  }

  /** Сообщения, которые к столу не относятся (вход, ping), игнорируются. */
  apply(msg: ServerMsg) {
    switch (msg.type) {
      case 'snapshot':
        this.me = msg.table.me
        this.#show(msg.table.content)
        this.notes = msg.table.notes
        this.library = msg.table.library
        this.templates = msg.table.templates
        this.roster = msg.table.roster
        this.heroes = msg.table.heroes
        this.characters = msg.table.characters
        this.chat = msg.table.chat
        this.combat = msg.table.combat
        break
      case 'sceneSwitch':
        this.#show(msg.content)
        this.notes = []
        break
      case 'scene':
        if (this.#here(msg.scene.id)) this.scene = msg.scene
        break
      case 'tokenUpsert':
        if (this.#here(msg.sceneId)) upsert(this.tokens, msg.token)
        break
      case 'tokenRemove':
        if (this.#here(msg.sceneId)) this.tokens = this.tokens.filter((t) => t.id !== msg.id)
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
        upsert(this.characters, msg.character)
        break
      case 'characterRemove':
        this.characters = this.characters.filter((c) => c.id !== msg.id)
        break
      case 'chat':
        this.chat.push(msg.entry)
        if (this.chat.length > CHAT_LIMIT) this.chat.splice(0, this.chat.length - CHAT_LIMIT)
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
        break
      case 'wikiResults':
        // Ответ на устаревший запрос не нужен.
        if (!this.wikiHits || msg.req >= this.wikiHits.req) this.wikiHits = { req: msg.req, hits: msg.hits, total: msg.total, micros: msg.micros }
        break
      case 'wikiArticle':
        this.wikiArticle = msg.article
        this.wikiCache[msg.article.meta.id] = msg.article
        break
      case 'combat':
        this.combat = msg.combat
        break
      case 'areaTemplate':
        if (msg.by === this.me?.id) break
        if (msg.template && this.#here(msg.sceneId)) this.areas[msg.by] = { color: msg.color, area: msg.template }
        else delete this.areas[msg.by]
        break
      case 'wikiChanged':
        if (this.wikiCatalog) upsert(this.wikiCatalog, msg.meta)
        if (this.wikiArticle?.meta.id === msg.meta.id) this.wikiArticle.meta = msg.meta
        break
      case 'wikiRemoved':
        if (this.wikiCatalog) this.wikiCatalog = this.wikiCatalog.filter((m) => m.id !== msg.id)
        if (this.wikiArticle?.meta.id === msg.id) this.wikiArticle = null
        break
      case 'wikiShown':
        this.wikiShown = msg.article
        break
      case 'denied':
        this.flash(msg.reason)
        break
    }
  }

  flash(text: string) {
    this.notice = text
    if (this.#noticeTimer) clearTimeout(this.#noticeTimer)
    this.#noticeTimer = setTimeout(() => (this.notice = null), 3500)
  }

  /** Может ли текущий участник двигать токен (сервер всё равно проверит). */
  canMove(t: Token): boolean {
    if (!this.me) return false
    return this.me.isMaster || (!t.hidden && t.owner === this.me.id)
  }

  playerName(id: string | null): string {
    if (!id) return 'Мастер'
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
    return this.combat && this.combat.sceneId === this.scene?.id ? this.combat.turn : null
  }

  get isActiveScene(): boolean {
    return !this.library || this.library.activeSceneId === this.scene?.id
  }
}

function upsert<T extends { id: string }>(list: T[], item: T) {
  const i = list.findIndex((x) => x.id === item.id)
  if (i >= 0) list[i] = item
  else list.push(item)
}

/** id для новых сущностей мастера (нужен заранее для отмены/повтора). */
export function newId(): string {
  return crypto.randomUUID().replaceAll('-', '')
}
