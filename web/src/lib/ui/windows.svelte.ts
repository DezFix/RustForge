// Менеджер плавающих окон стола: лист персонажа, статьи, диалоги.
// Положение и размер каждого окна запоминаются для пользователя (по его id).

export interface Win {
  /** Ключ окна: одно окно на ключ ('sheet:<id>', 'request'). */
  id: string
  /** Что показывает окно. */
  kind: string
  title: string
  /** Данные содержимого (id героя, статьи и т. п.). */
  data?: Record<string, unknown>
  x: number
  y: number
  w: number
  h: number
  min: boolean
  z: number
  /** Обычный размер окна — к нему возвращает сброс положений. */
  size: { w: number; h: number }
}

type Rect = { x: number; y: number; w: number; h: number }

/** Сколько окна должно оставаться на экране, чтобы его можно было ухватить. */
const KEEP = 60
const HEADER = 32

export class Windows {
  list = $state<Win[]>([])
  #key = ''
  #saved: Record<string, Rect> = {}
  #z = 50

  /** Запомненные положения — свои у каждого пользователя. */
  setUser(id: string | undefined) {
    const key = id ? `rustforge.windows.${id}` : ''
    if (key === this.#key) return
    this.#key = key
    try {
      this.#saved = key ? JSON.parse(localStorage.getItem(key) ?? '{}') : {}
    } catch {
      this.#saved = {}
    }
  }

  /** Открыть окно; уже открытое разворачивается и выходит вперёд. */
  open(id: string, kind: string, title: string, data?: Record<string, unknown>, size = { w: 420, h: 360 }) {
    const have = this.list.find((w) => w.id === id)
    if (have) {
      have.min = false
      have.title = title
      have.data = data
      this.focus(id)
      return
    }
    const saved = this.#saved[this.#slot(id, kind)]
    const n = this.list.length
    const rect = saved ?? { x: 120 + n * 28, y: 60 + n * 28, w: size.w, h: size.h }
    this.list.push({ id, kind, title, data, ...this.#fit(rect), min: false, z: ++this.#z, size })
  }

  close(id: string) {
    this.list = this.list.filter((w) => w.id !== id)
  }

  closeKind(kind: string) {
    this.list = this.list.filter((w) => w.kind !== kind)
  }

  has(id: string) {
    return this.list.some((w) => w.id === id)
  }

  focus(id: string) {
    const w = this.list.find((x) => x.id === id)
    if (w && w.z !== this.#z) w.z = ++this.#z
  }

  get top(): string | null {
    let best: Win | null = null
    for (const w of this.list) if (!best || w.z > best.z) best = w
    return best?.id ?? null
  }

  toggleMin(id: string) {
    const w = this.list.find((x) => x.id === id)
    if (w) w.min = !w.min
  }

  move(id: string, x: number, y: number) {
    const w = this.list.find((v) => v.id === id)
    if (!w) return
    Object.assign(w, this.#fit({ x, y, w: w.w, h: w.h }))
  }

  resize(id: string, width: number, height: number) {
    const w = this.list.find((v) => v.id === id)
    if (!w) return
    w.w = Math.max(260, Math.min(width, window.innerWidth))
    w.h = Math.max(120, Math.min(height, window.innerHeight))
  }

  /** Сохранить положение (после перетаскивания или изменения размера). */
  remember(id: string) {
    const w = this.list.find((v) => v.id === id)
    if (!w || !this.#key) return
    this.#saved[this.#slot(w.id, w.kind)] = { x: w.x, y: w.y, w: w.w, h: w.h }
    try {
      localStorage.setItem(this.#key, JSON.stringify(this.#saved))
    } catch {
      // Хранилище браузера переполнено или запрещено — положение просто не запомнится.
    }
  }

  /** Сбросить положения: открытые окна возвращаются к обычной лесенке и размеру. */
  forget() {
    this.#saved = {}
    if (this.#key) localStorage.removeItem(this.#key)
    this.list.forEach((w, i) => {
      const r = this.#fit({ x: 120 + i * 28, y: 60 + i * 28, ...w.size })
      Object.assign(w, r)
      w.min = false
    })
  }

  /** После поворота экрана или смены размера окна — вернуть окна в видимую область. */
  clampAll() {
    for (const w of this.list) {
      const r = this.#fit(w)
      w.x = r.x
      w.y = r.y
      w.w = r.w
      w.h = r.h
    }
  }

  /** Листы героев запоминаются одним местом на всех героев, остальные — по ключу. */
  #slot(id: string, kind: string) {
    return kind === 'sheet' || kind === 'article' || kind === 'token' ? kind : id
  }

  #fit(r: Rect): Rect {
    const vw = window.innerWidth
    const vh = window.innerHeight
    const w = Math.max(260, Math.min(r.w, vw))
    const h = Math.max(120, Math.min(r.h, vh))
    const x = Math.max(KEEP - w, Math.min(r.x, vw - KEEP))
    const y = Math.max(0, Math.min(r.y, vh - HEADER))
    return { x: Math.round(x), y: Math.round(y), w: Math.round(w), h: Math.round(h) }
  }
}
