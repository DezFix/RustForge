import type { Incoming, Intent } from '../intent'
import type { PlayerInfo } from '../protocol/PlayerInfo'
import type { RejectReason } from '../protocol/RejectReason'
import type { RoomInfo } from '../protocol/RoomInfo'
import type { ServerMsg } from '../protocol/ServerMsg'
import { TableState, type TableLink } from '../table/state.svelte'

const TOKEN_KEY = 'rustforge.token'
const NAME_KEY = 'rustforge.name'

/**
 * form         — показываем приглашение (ввод имени и пароля);
 * connecting   — отправили join/resume, ждём ответа;
 * online       — за столом;
 * reconnecting — связь пропала, переподключаемся по токену.
 */
export type Phase = 'form' | 'connecting' | 'online' | 'reconnecting'

/** Ошибка для показа на форме: отказ сервера или «мастер недоступен». */
export type JoinError = RejectReason | 'unreachable'

export const REJECT_TEXT: Record<JoinError, string> = {
  wrongPassword: 'Неверное слово-пропуск.',
  nameEmpty: 'Назовитесь, путник.',
  nameTooLong: 'Слишком длинное имя.',
  nameTaken: 'За столом уже есть кто-то с таким именем.',
  unknownToken: 'Мастер начал новую сессию — войдите заново.',
  protocol: 'Сервер не понял запрос. Обновите страницу.',
  unreachable: 'Не удалось связаться с мастером. Проверьте, что врата открыты.',
}

function wsUrl(): string {
  const proto = location.protocol === 'https:' ? 'wss' : 'ws'
  return `${proto}://${location.host}/ws`
}

export class PlayerConnection {
  phase = $state<Phase>('form')
  error = $state<JoinError | null>(null)
  me = $state<PlayerInfo | null>(null)
  room = $state<RoomInfo | null>(null)
  lastName = $state(localStorage.getItem(NAME_KEY) ?? '')

  /** Стол глазами игрока; наполняется снимком после входа. */
  readonly table = new TableState()
  readonly link: TableLink = {
    send: (msg) => {
      if (this.#ws) this.#send(this.#ws, msg)
    },
    mediaUrl: async (asset) => `/media/${encodeURIComponent(asset)}`,
    pluginFile: async (id, path) => {
      const r = await fetch(`/plugins/${encodeURIComponent(id)}/${path.split('/').map(encodeURIComponent).join('/')}`)
      if (!r.ok) throw new Error(`Модуль ${id}: файл ${path} недоступен`)
      return r.text()
    },
    readSound: async (asset) => {
      const response = await fetch(`/media/${encodeURIComponent(asset)}`, {
        headers: { 'x-session': localStorage.getItem(TOKEN_KEY) ?? '' },
        cache: 'no-store',
      })
      if (!response.ok) throw new Error('Звук недоступен.')
      return response.arrayBuffer()
    },
    uploadImage: async (blob) => {
      const r = await fetch('/upload', {
        method: 'POST',
        body: blob,
        headers: { 'x-session': localStorage.getItem(TOKEN_KEY) ?? '' },
      })
      if (!r.ok) {
        this.table.flash(await r.text())
        return null
      }
      return (await r.json()) as string
    },
  }

  #ws: WebSocket | null = null
  #attempt = 0
  #retry: ReturnType<typeof setTimeout> | null = null

  constructor() {
    // Экран входа: мир, система и сцена ещё до того, как игрок назовётся.
    fetch('/room')
      .then((r) => (r.ok ? (r.json() as Promise<RoomInfo>) : null))
      .then((room) => room && !this.room && (this.room = room))
      .catch(() => {})
    const token = localStorage.getItem(TOKEN_KEY)
    if (token) {
      this.phase = 'connecting'
      this.#open({ type: 'resume', token })
    }
  }

  join(name: string, password: string) {
    this.error = null
    this.lastName = name.trim()
    localStorage.setItem(NAME_KEY, this.lastName)
    this.phase = 'connecting'
    this.#open({ type: 'join', name, password })
  }

  /** Встать из-за стола: забыть токен и закрыть соединение. */
  leave() {
    localStorage.removeItem(TOKEN_KEY)
    this.#stop()
    this.me = null
    this.phase = 'form'
  }

  #open(hello: Intent) {
    this.#stop()
    const ws = new WebSocket(wsUrl())
    this.#ws = ws
    let welcomed = false
    let rejected = false

    ws.onopen = () => this.#send(ws, hello)

    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data as string) as Incoming
      switch (msg.type) {
        case 'welcome':
          welcomed = true
          this.#attempt = 0
          localStorage.setItem(TOKEN_KEY, msg.token)
          this.me = msg.player
          this.room = msg.room
          this.error = null
          this.phase = 'online'
          break
        case 'rejected':
          rejected = true
          if (msg.reason === 'unknownToken') localStorage.removeItem(TOKEN_KEY)
          this.error = msg.reason
          this.phase = 'form'
          break
        case 'ping':
          this.#send(ws, { type: 'pong', nonce: msg.nonce })
          break
        default:
          this.table.apply(msg)
      }
    }

    ws.onclose = () => {
      if (this.#ws !== ws || rejected) return
      this.#ws = null
      const token = localStorage.getItem(TOKEN_KEY)
      // Был за столом (или входил по токену) — тихо переподключаемся.
      if (token && (welcomed || this.phase !== 'form')) {
        this.phase = 'reconnecting'
        const delay = Math.min(1000 * 2 ** this.#attempt, 5000)
        this.#attempt += 1
        this.#retry = setTimeout(() => this.#open({ type: 'resume', token }), delay)
      } else {
        this.error = 'unreachable'
        this.phase = 'form'
      }
    }
  }

  #send(ws: WebSocket, msg: Intent) {
    if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg))
  }

  #stop() {
    if (this.#retry) clearTimeout(this.#retry)
    this.#retry = null
    const ws = this.#ws
    this.#ws = null
    ws?.close()
  }
}
