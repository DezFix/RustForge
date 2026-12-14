// Перенос старой медиатеки (IndexedDB окна мастера) в медиатеку мира.
// Картинки и звуки загружаются в мир с папками и тегами и удаляются из браузера.
// Видео и карточки персонажей остаются в браузере нетронутыми.
import type { TableLink, TableState } from '../state.svelte'
import type { MasterCtl } from '../TableScreen.svelte'
import { label, uploadFile } from './media'

const DB = 'rustforge-master-library'

interface OldEntry { id: string; kind: string; name: string; tags?: string; folder?: string }

function request<T>(r: IDBRequest<T>) {
  return new Promise<T>((ok, fail) => {
    r.onsuccess = () => ok(r.result)
    r.onerror = () => fail(r.error)
  })
}

/** Есть ли что переносить (базу не создаём, если её нет). */
async function exists() {
  const list = await indexedDB.databases?.().catch(() => [])
  return !!list?.some((d) => d.name === DB)
}

/** Перенести; вернуть число перенесённых файлов (0 — нечего). */
export async function migrateOldLibrary(table: TableState, link: TableLink, master: MasterCtl): Promise<number> {
  if (!(await exists())) return 0
  const db = await request(indexedDB.open(DB))
  try {
    if (!db.objectStoreNames.contains('entries') || !db.objectStoreNames.contains('files')) return 0
    const entries = await request(db.transaction('entries').objectStore('entries').getAll()) as OldEntry[]
    for (const e of entries.filter((e) => e.kind === 'Папка')) {
      const path = [e.folder, e.name].filter(Boolean).join('/')
      if (path && !table.media?.folders.includes(path)) link.send({ type: 'media', action: { kind: 'newFolder', path } })
    }
    let moved = 0
    const done: string[] = entries.filter((e) => e.kind === 'Папка').map((e) => e.id)
    for (const e of entries.filter((e) => e.kind === 'Изображение' || e.kind === 'Аудио')) {
      const data = await request(db.transaction('files').objectStore('files').get(e.id))
      if (!(data instanceof Blob)) continue
      const file = data instanceof File ? data : new File([data], e.name)
      const asset = await uploadFile(table, link, master, file, e.folder ?? '')
      if (!asset) continue
      label(table, link, asset, e.name.replace(/\.[^.]+$/, '').slice(0, 80) || 'Файл', e.folder ?? '', e.tags ?? '')
      done.push(e.id)
      moved++
    }
    const tx = db.transaction(['entries', 'files'], 'readwrite')
    for (const id of done) {
      tx.objectStore('entries').delete(id)
      tx.objectStore('files').delete(id)
    }
    await new Promise<void>((ok, fail) => { tx.oncomplete = () => ok(); tx.onerror = () => fail(tx.error) })
    const left = entries.length - done.length
    db.close()
    if (!left) await request(indexedDB.deleteDatabase(DB)).catch(() => {})
    return moved
  } finally {
    db.close()
  }
}
