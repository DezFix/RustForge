// Состояние интерфейса стола (не сервера): слой и инструмент, выбранное,
// цели, боковая панель, окна. Одно на экран стола.
import type { IconName } from '../ui/Icon.svelte'
import { Windows } from '../ui/windows.svelte'
import type { FogBrush, Selection, Tool } from './Board.svelte'
import type { WallBlocks } from '../protocol/WallBlocks'
import type { AreaShape } from '../protocol/AreaShape'

/** Слои инструментов слева (как в Foundry). */
export type LayerId = 'token' | 'measure' | 'tiles' | 'draw' | 'walls' | 'zones' | 'lights' | 'surface' | 'sounds' | 'notes' | 'fog'

/** Инструмент слоя: что делает доска и что ещё включается. */
export interface ToolDef {
  id: string
  icon: IconName
  title: string
  key?: string
  /** Инструмент доски. */
  board?: Tool
  /** Шаблон области. */
  area?: AreaShape
  /** Только мастеру. */
  master?: boolean
  /** Кнопка-действие (не остаётся выбранной). */
  action?: string
  /** Излучение: шаблон вокруг выбранного токена, идёт вместе с ним. */
  follow?: boolean
}

export interface LayerDef {
  id: LayerId
  icon: IconName
  title: string
  /** Доступен игроку. */
  player?: boolean
  /** Слой правки сцены (у мастера доска в режиме «Редактирование»). */
  edit?: boolean
  tools: ToolDef[]
}

export const LAYERS: LayerDef[] = [
  {
    id: 'token', icon: 'user', title: 'Токены', player: true, tools: [
      { id: 'select', icon: 'select', title: 'Выбор и перемещение', key: 'V', board: 'select' },
      { id: 'target', icon: 'target', title: 'Выбор цели', key: 'Y', board: 'target' },
      { id: 'ruler', icon: 'ruler', title: 'Линейка', key: 'R', board: 'ruler' },
      { id: 'ping', icon: 'ping', title: 'Пинг (или Alt+щелчок)', key: 'P', board: 'ping' },
      { id: 'token', icon: 'token', title: 'Поставить токен', key: 'T', board: 'token', master: true },
    ],
  },
  {
    id: 'measure', icon: 'shapes', title: 'Шаблоны областей', player: true, tools: [
      { id: 'circle', icon: 'circle', title: 'Круг (сфера)', area: 'sphere' },
      { id: 'cone', icon: 'cone', title: 'Конус', area: 'cone' },
      { id: 'line', icon: 'line', title: 'Линия', area: 'line' },
      { id: 'cube', icon: 'rect', title: 'Куб', area: 'cube' },
      { id: 'cylinder', icon: 'height', title: 'Цилиндр: круг на карте, высота не рисуется', area: 'cylinder' },
      { id: 'emanation', icon: 'broadcast', title: 'Излучение: вокруг выбранного токена, идёт вместе с ним', area: 'sphere', follow: true },
      { id: 'clear', icon: 'trash', title: 'Убрать мой шаблон', action: 'clearArea' },
    ],
  },
  {
    id: 'tiles', icon: 'tile', title: 'Тайлы и картинки', edit: true, tools: [
      { id: 'select', icon: 'select', title: 'Выбор и перемещение', key: 'V', board: 'select' },
      { id: 'object', icon: 'image', title: 'Поставить картинку', key: 'B', board: 'object' },
      { id: 'chest', icon: 'chest', title: 'Сундук', key: 'C', board: 'chest' },
      { id: 'erase', icon: 'trash', title: 'Ластик', key: 'E', board: 'erase' },
      { id: 'calibrate', icon: 'grid', title: 'Калибровка сетки: рамка по одной клетке', key: 'G', board: 'calibrate' },
      { id: 'assets', icon: 'image', title: 'Медиатека: карты, картинки и звуки мира', action: 'assets' },
    ],
  },
  {
    id: 'draw', icon: 'pen', title: 'Рисунки', player: true, tools: [
      { id: 'pen', icon: 'pen', title: 'Карандаш', key: 'D', board: 'drawFree' },
      { id: 'rect', icon: 'rect', title: 'Прямоугольник', board: 'drawRect' },
      { id: 'ellipse', icon: 'ellipse', title: 'Эллипс', board: 'drawEllipse' },
      { id: 'text', icon: 'text', title: 'Подпись', board: 'drawText' },
      { id: 'eraser', icon: 'eyeoff', title: 'Стереть рисунок', board: 'drawErase' },
      { id: 'clear', icon: 'trash', title: 'Очистить мои рисунки', action: 'clearDrawings' },
    ],
  },
  {
    id: 'walls', icon: 'wall', title: 'Стены', edit: true, tools: [
      { id: 'select', icon: 'select', title: 'Выбор', key: 'V', board: 'select' },
      { id: 'wall', icon: 'wall', title: 'Обычная стена', key: 'W', board: 'wall' },
      { id: 'window', icon: 'window', title: 'Окно: видно, но не пройти', board: 'wall' },
      { id: 'door', icon: 'door', title: 'Дверь', board: 'door' },
      { id: 'lever', icon: 'lever', title: 'Рычаг: держит положение', board: 'mechanism' },
      { id: 'button', icon: 'button', title: 'Кнопка: срабатывает при нажатии', board: 'mechanism' },
      { id: 'erase', icon: 'trash', title: 'Ластик', key: 'E', board: 'erase' },
    ],
  },
  {
    id: 'zones', icon: 'zone', title: 'Зоны', edit: true, tools: [
      { id: 'select', icon: 'select', title: 'Выбор', key: 'V', board: 'select' },
      { id: 'passage', icon: 'stairs', title: 'Переход: лестница, люк, портал', key: 'Z', board: 'zone' },
      { id: 'event', icon: 'zone', title: 'Событие: текст, звук, свет, дверь, проверка или урон', board: 'zone' },
      { id: 'plate', icon: 'plate', title: 'Нажимная плита: включена, пока на ней стоят', board: 'mechanism' },
      { id: 'trap', icon: 'bolt', title: 'Ловушка: останавливает героя, её можно найти и обезвредить', board: 'note' },
      { id: 'erase', icon: 'trash', title: 'Ластик', key: 'E', board: 'erase' },
    ],
  },
  {
    id: 'lights', icon: 'light', title: 'Освещение', edit: true, tools: [
      { id: 'select', icon: 'select', title: 'Выбор', key: 'V', board: 'select' },
      { id: 'light', icon: 'light', title: 'Источник света', key: 'L', board: 'light' },
      { id: 'erase', icon: 'trash', title: 'Ластик', key: 'E', board: 'erase' },
      { id: 'daylight', icon: 'sparkle', title: 'Время суток и тьма', action: 'atmo:weather' },
      { id: 'weather', icon: 'fog', title: 'Погода', action: 'atmo:weather' },
      { id: 'lightList', icon: 'more', title: 'Список источников света и дверей', action: 'atmo:light' },
    ],
  },
  {
    id: 'surface', icon: 'grid', title: 'Поверхности', edit: true, tools: [
      { id: 'surfaceSlow', icon: 'wall', title: 'Трудная местность: шаг вдвое дороже', board: 'surface' },
      { id: 'surfaceIce', icon: 'fog', title: 'Лёд: проверка Ловкости (Акробатика) СЛ 10, при провале — падение', board: 'surface' },
      { id: 'surfaceErase', icon: 'trash', title: 'Стереть поверхность', board: 'surface' },
    ],
  },
  {
    id: 'sounds', icon: 'sound', title: 'Звуки на карте', edit: true, tools: [
      { id: 'select', icon: 'select', title: 'Выбор', key: 'V', board: 'select' },
      { id: 'sound', icon: 'sound', title: 'Источник звука', action: 'atmo:sound' },
    ],
  },
  {
    id: 'notes', icon: 'note', title: 'Заметки', edit: true, tools: [
      { id: 'select', icon: 'select', title: 'Выбор', key: 'V', board: 'select' },
      { id: 'note', icon: 'pin', title: 'Поставить заметку', key: 'N', board: 'note' },
      { id: 'erase', icon: 'trash', title: 'Ластик', key: 'E', board: 'erase' },
      { id: 'show', icon: 'eye', title: 'Показать или скрыть заметки', action: 'toggleNotes' },
    ],
  },
  {
    id: 'fog', icon: 'fog', title: 'Туман войны', tools: [
      { id: 'reveal', icon: 'eye', title: 'Открыть кистью', key: 'F', board: 'fog' },
      { id: 'hide', icon: 'eyeoff', title: 'Закрыть кистью', board: 'fog' },
      { id: 'all', icon: 'sparkle', title: 'Открыть всё', action: 'fogAll' },
      { id: 'none', icon: 'trash', title: 'Сбросить туман (закрыть всё)', action: 'fogNone' },
    ],
  },
]

export type SideTab = 'chat' | 'combat' | 'scenes' | 'actors' | 'items' | 'journal' | 'tables' | 'sound' | 'compendium' | 'settings'

const WALL: WallBlocks = { movement: true, sight: true, light: true, sound: true }
const WINDOW: WallBlocks = { movement: true, sight: false, light: false, sound: true }

export class TableUi {
  layer = $state<LayerId>('token')
  toolId = $state('select')
  selected = $state<Selection>(null)
  /** Мои цели (только у себя: на них идут атаки из «Действий» и хотбара). */
  targets = $state<string[]>([])
  fogBrush = $state<FogBrush>({ reveal: true, size: 1 })
  wallBlocks = $state<WallBlocks>({ ...WALL })
  areaFeet = $state(20)
  /** Подписи под значками вкладок боковой панели (настройка этого браузера). */
  tabLabels = $state(localStorage.getItem('rf.tabLabels') === '1')
  /** Цвет рисунков (`''` — мой цвет игрока) и толщина линии (доля клетки). */
  drawColor = $state(localStorage.getItem('rf.drawColor') ?? '')
  drawWidth = $state(Number(localStorage.getItem('rf.drawWidth')) || 0.1)
  tab = $state<SideTab>('chat')
  collapsed = $state(false)
  readonly windows = new Windows()

  get layerDef(): LayerDef {
    return LAYERS.find((l) => l.id === this.layer) ?? LAYERS[0]
  }

  get toolDef(): ToolDef | undefined {
    return this.layerDef.tools.find((t) => t.id === this.toolId)
  }

  /** Инструмент доски для текущего выбора. */
  get tool(): Tool {
    return this.toolDef?.board ?? 'select'
  }

  setLayer(id: LayerId) {
    if (this.layer === id) return
    this.layer = id
    this.toolId = LAYERS.find((l) => l.id === id)?.tools.find((t) => t.board)?.id ?? 'select'
    this.selected = null
    this.#sync()
  }

  setTool(id: string) {
    this.toolId = id
    this.#sync()
  }

  /** Окно и дверь — те же стены с другими свойствами; кисть тумана — открыть или закрыть. */
  #sync() {
    if (this.layer === 'walls') this.wallBlocks = this.toolId === 'window' ? { ...WINDOW } : { ...WALL }
    if (this.layer === 'fog') this.fogBrush = { ...this.fogBrush, reveal: this.toolId !== 'hide' }
  }

  toggleTarget(id: string) {
    this.targets = this.targets.includes(id) ? this.targets.filter((t) => t !== id) : [...this.targets, id]
  }
}
