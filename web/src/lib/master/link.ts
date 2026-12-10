// Стол в окне мастера: намерения — командой Tauri, события — из `table://msg`.
import { backend } from './backend'
import type { MapImage } from '../protocol/MapImage'
import type { Incoming } from '../intent'
import type { TableView } from '../protocol/TableView'
import { MasterActions } from '../table/actions'
import { History } from '../table/history.svelte'
import { TableState, type TableLink } from '../table/state.svelte'
import type { MasterCtl } from '../table/TableScreen.svelte'

/** Файлы карт Universal VTT: картинка, сетка, стены, двери и свет одним файлом. */
const UVTT = ['dd2vtt', 'uvtt', 'df2vtt']

export interface MasterTable extends MasterCtl {
  table: TableState
  link: TableLink
  dispose(): void
}

export function openMasterTable(): MasterTable {
  const table = new TableState()
  const media = new Map<string, string>()
  /** Какую сцену мастер смотрит у себя (null — активную). */
  let viewing: string | null = null

  const link: TableLink = {
    send: (msg) => void backend.invoke('table_send', { msg }).catch((e) => table.flash(String(e))),
    readSound: (asset) => backend.invoke<ArrayBuffer>('read_sound', { name: asset }),
    pluginFile: (id, path) => backend.invoke<string>('plugin_file', { id, path }),
    uploadSound: async (blob) => backend.invoke<string>('upload_sound', new Uint8Array(await blob.arrayBuffer())),
    async mediaUrl(asset) {
      const cached = media.get(asset)
      if (cached) return cached
      const bytes = await backend.invoke<ArrayBuffer>('media', { name: asset })
      const url = URL.createObjectURL(new Blob([bytes]))
      media.set(asset, url)
      return url
    },
    async uploadImage(blob, ext) {
      const bytes = new Uint8Array(await blob.arrayBuffer())
      try {
        const img = await backend.invoke<MapImage>('upload_image', bytes, { headers: { 'x-ext': ext } })
        return img.asset
      } catch (e) {
        table.flash(String(e))
        return null
      }
    },
  }
  const history = new History(link)
  const actions = new MasterActions(table, history)

  const resync = () =>
    backend.invoke<TableView>('table_snapshot', { sceneId: viewing }).then((t) => {
      table.apply({ type: 'snapshot', table: t })
      viewing = t.content.scene.id
    })

  const offTable = backend.listen<Incoming | { type: 'resync' }>('table://msg', (msg) => {
    if (msg.type === 'resync') return void resync()
    if (msg.type === 'travelSwitch') {
      viewing = msg.sceneId
      void resync()
      return
    }
    table.apply(msg)
    // Сцену, которую смотрел мастер, удалили — переходим на активную.
    if (table.lostScene) {
      viewing = null
      void resync()
    }
  })
  // Открыт другой мир: картинки и сцена — уже его.
  const offWorld = backend.listen('world://changed', () => {
    viewing = null
    media.forEach((u) => URL.revokeObjectURL(u))
    media.clear()
    table.resetWiki()
    void resync()
  })
  // Снимок берём после подписки, чтобы не потерять события между ними.
  void Promise.all([offTable, offWorld]).then(resync)

  return {
    table,
    link,
    history,
    actions,
    view(sceneId) {
      viewing = sceneId
      void resync()
    },
    resync() {
      void resync()
    },
    async upload(file, sceneId) {
      const ext = file.name.split('.').pop()?.toLowerCase() ?? 'png'
      const bytes = new Uint8Array(await file.arrayBuffer())
      const headers: Record<string, string> = { 'x-ext': ext }
      if (sceneId) headers['x-scene'] = sceneId
      if (sceneId && UVTT.includes(ext)) {
        try {
          table.flash(await backend.invoke<string>('import_uvtt', bytes, { headers }))
          history.touch()
        } catch (e) {
          table.flash(String(e))
        }
        return null
      }
      try {
        const img = await backend.invoke<MapImage>('upload_image', bytes, { headers })
        history.touch()
        return img
      } catch (e) {
        table.flash(String(e))
        return null
      }
    },
    dispose() {
      void offTable.then((f) => f())
      void offWorld.then((f) => f())
      media.forEach((u) => URL.revokeObjectURL(u))
    },
  }
}
