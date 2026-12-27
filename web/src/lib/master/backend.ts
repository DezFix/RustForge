// Канал окна мастера к Rust. В приложении — Tauri (invoke/listen).
// В разработке (`npm run dev`, адрес с `?master=dev`) — тот же интерфейс поверх
// WebSocket отладочного сервера (`npm run gate`, feature `dev-master`).
import { invoke as tauriInvoke, type InvokeOptions } from '@tauri-apps/api/core'
import { listen as tauriListen } from '@tauri-apps/api/event'
import { isDevMaster } from '../env'
import type { SystemEntry } from '../protocol/SystemEntry'
import type { TableView } from '../protocol/TableView'
import type { WorldInfo } from '../protocol/WorldInfo'

type Unlisten = () => void

export interface Backend {
  invoke<T>(cmd: string, args?: Record<string, unknown> | Uint8Array, opts?: InvokeOptions): Promise<T>
  listen<T>(event: string, cb: (payload: T) => void): Promise<Unlisten>
}

const tauri: Backend = {
  invoke: (cmd, args, opts) => tauriInvoke(cmd === 'read_sound' ? 'media' : cmd, args as Record<string, unknown>, opts),
  listen: (event, cb) => tauriListen(event, (e) => cb(e.payload as never)),
}

function dev(): Backend {
  const handlers = new Map<string, Set<(p: unknown) => void>>()
  const pending = new Map<number, (v: unknown) => void>()
  let nextId = 0
  let ws: WebSocket
  let ready: Promise<void>

  function connect() {
    ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/dev/master`)
    ready = new Promise((ok) => ws.addEventListener('open', () => ok(), { once: true }))
    ws.onmessage = (e) => {
      const m = JSON.parse(e.data as string)
      if (typeof m.id === 'number') pending.get(m.id)?.(m.result)
      else handlers.get(m.event)?.forEach((h) => h(m.payload))
    }
    ws.onclose = () => setTimeout(() => {
      connect()
      ready.then(() => handlers.get('world://changed')?.forEach((h) => h(null)))
    }, 1000)
  }
  connect()

  const send = async (v: unknown) => {
    await ready
    ws.send(JSON.stringify(v))
  }

  const status = () => ({
    running: true,
    port: Number(location.port) || 80,
    password: '',
    interfaces: [{ name: 'отладка', ip: location.hostname, label: 'Локальная сеть' }],
    players: [],
  })

  return {
    async invoke<T>(cmd: string, args?: Record<string, unknown> | Uint8Array, opts?: InvokeOptions): Promise<T> {
      const a = (args ?? {}) as Record<string, unknown>
      switch (cmd) {
        case 'table_snapshot': {
          const id = ++nextId
          const result = new Promise<T>((ok) => pending.set(id, ok as (v: unknown) => void))
          await send({ cmd: 'snapshot', id, sceneId: a.sceneId ?? null })
          return result
        }
        case 'table_send':
          await send({ cmd: 'send', msg: a.msg })
          return undefined as T
        case 'upload_image': {
          const headers = (opts?.headers ?? {}) as Record<string, string>
          const scene = headers['x-scene'] ? `?scene=${encodeURIComponent(headers['x-scene'])}` : ''
          const r = await fetch(`/dev/upload${scene}`, { method: 'POST', body: args as Uint8Array<ArrayBuffer>, headers: { 'x-ext': headers['x-ext'] ?? 'png' } })
          if (!r.ok) throw await r.text()
          return (await r.json()) as T
        }
        case 'import_uvtt': {
          const headers = (opts?.headers ?? {}) as Record<string, string>
          const r = await fetch(`/dev/uvtt?scene=${encodeURIComponent(headers['x-scene'] ?? '')}`, { method: 'POST', body: args as Uint8Array<ArrayBuffer> })
          if (!r.ok) throw await r.text()
          return (await r.json()) as T
        }
        case 'media':
          return (await (await fetch(`/media/${encodeURIComponent(String(a.name))}`)).arrayBuffer()) as T
        case 'read_sound': {
          const r = await fetch(`/dev/sound/${encodeURIComponent(String(a.name))}`)
          if (!r.ok) throw await r.text()
          return (await r.arrayBuffer()) as T
        }
        case 'upload_video': {
          const r = await fetch('/dev/video', { method: 'POST', body: args as Uint8Array<ArrayBuffer>, headers: opts?.headers as Record<string, string> })
          if (!r.ok) throw await r.text()
          return (await r.json()) as T
        }
        case 'upload_sound': {
          const r = await fetch('/dev/sound', { method: 'POST', body: args as Uint8Array<ArrayBuffer> })
          if (!r.ok) throw await r.text()
          return (await r.json()) as T
        }
        // В отладке обновлений нет; `?update=0.2.0` показывает, как выглядит новая версия.
        case 'update_check': {
          const v = new URLSearchParams(location.search).get('update')
          return (v ? { version: v, current: '0.1.0', notes: 'Проверка вида: так выглядит список изменений.' } : null) as T
        }
        case 'update_install':
          throw 'В отладке обновление недоступно: соберите приложение.'
        // Настройки мастера в отладке хранит браузер.
        case 'prefs_get': {
          const saved = JSON.parse(localStorage.getItem('rustforge.prefs') ?? '{}') as Record<string, unknown>
          return { masterName: '', lang: null, welcome: false, ...saved } as T
        }
        case 'prefs_set': {
          const saved = JSON.parse(localStorage.getItem('rustforge.prefs') ?? '{}') as Record<string, unknown>
          localStorage.setItem('rustforge.prefs', JSON.stringify({ ...saved, ...a }))
          if ('masterName' in a) await send({ cmd: 'send', msg: { type: 'setMasterName', name: a.masterName } })
          return undefined as T
        }
        case 'gate_status':
        case 'gate_open':
        case 'gate_close':
          return status() as T
        case 'qr_svg':
          return '' as T
        // Один мир — тот, что открыт во вратах отладки.
        case 'worlds_list': {
          const v = await this.invoke<TableView>('table_snapshot', {})
          const lib = v.library
          if (!lib) return [] as T
          const map = lib.scenes.find((s) => s.map)?.map
          const picture = lib.worldPicture ?? map?.still ?? map?.asset ?? null
          const info: WorldInfo = {
            id: 'dev', name: lib.worldName, campaigns: lib.campaigns.length, scenes: lib.scenes.length, modified: Date.now(), open: true,
            systemId: v.gameSystem.id, system: v.gameSystem.title, picture,
          }
          return [info] as T
        }
        case 'world_picture':
          return (await (await fetch(`/media/${encodeURIComponent(String(a.name))}`)).arrayBuffer()) as T
        case 'systems_list': {
          const v = await this.invoke<TableView>('table_snapshot', {})
          const s = v.gameSystem
          const list: SystemEntry[] = [{ id: s.id, title: s.title, version: s.version, description: 'Система отладочного мира.', author: '', builtin: true, problem: s.readOnly ?? null }]
          return list as T
        }
        default:
          throw `В отладке в браузере «${cmd}» недоступно — проверьте в приложении.`
      }
    },
    async listen<T>(event: string, cb: (payload: T) => void) {
      let set = handlers.get(event)
      if (!set) handlers.set(event, (set = new Set()))
      const h = cb as (p: unknown) => void
      set.add(h)
      return () => set.delete(h)
    },
  }
}

export const backend: Backend = isDevMaster ? dev() : tauri
