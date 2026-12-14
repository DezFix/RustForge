import type { Sheet } from '../protocol/dnd5e/Sheet'
import type { TokenDraft } from '../protocol/TokenDraft'
import type { TableLink } from '../table/state.svelte'
import { newId } from '../table/state.svelte'

export type CardKind = 'Герой' | 'NPC' | 'Злодей'
export interface Entry {
  id: string
  kind: 'Изображение' | 'Аудио' | 'Видео' | 'Папка' | CardKind
  name: string
  tags: string
  path: string
  /** Виртуальная папка медиатеки; пусто — корень. */
  folder?: string
  thumb: string
  details?: string
}
export interface Card {
  token: TokenDraft
  sheet?: Sheet
  assets: Record<string, Blob>
}
type Payload = File | Card
let opening: Promise<IDBDatabase> | undefined

function database() {
  return opening ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open('rustforge-master-library', 1)
    request.onupgradeneeded = () => {
      const db = request.result
      db.createObjectStore('entries', { keyPath: 'id' })
      db.createObjectStore('files')
      db.createObjectStore('folders')
    }
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => { opening = undefined; reject(request.error) }
  })
}

async function read<T>(store: string, key?: string): Promise<T> {
  const db = await database()
  return new Promise((resolve, reject) => {
    const source = db.transaction(store).objectStore(store)
    const request = key === undefined ? source.getAll() : source.get(key)
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}

async function write(stores: string[], action: (tx: IDBTransaction) => void) {
  const db = await database()
  await new Promise<void>((resolve, reject) => {
    const tx = db.transaction(stores, 'readwrite')
    tx.oncomplete = () => resolve()
    tx.onabort = () => reject(tx.error ?? new Error('Не удалось записать библиотеку.'))
    action(tx)
  })
}

export const entries = () => read<Entry[]>('entries')
export const payload = (id: string) => read<Payload>('files', id)
export const setTags = (entry: Entry, tags: string) => write(['entries'], tx => tx.objectStore('entries').put({ ...entry, tags }))
export const folders = () => read<Folder[]>('folders')
export const keepFolder = (folder: Folder) => write(['folders'], tx => tx.objectStore('folders').put(folder, folder.id))

interface Directory extends FileSystemDirectoryHandle {
  values(): AsyncIterableIterator<Directory | FileSystemFileHandle>
  requestPermission(): Promise<PermissionState>
}
export interface Folder { id: string; handle: Directory }
export const folderPicker = (window as Window & { showDirectoryPicker?: () => Promise<Directory> }).showDirectoryPicker
const IMAGE = /\.(png|jpe?g|webp|gif)$/i
const AUDIO = /\.(mp3|wav|ogg|oga|m4a)$/i
const VIDEO = /\.(mp4|webm|ogv)$/i
export const supported = (name: string) => IMAGE.test(name) || AUDIO.test(name) || VIDEO.test(name)
export const mediaKind = (name: string): 'Изображение' | 'Аудио' | 'Видео' =>
  IMAGE.test(name) ? 'Изображение' : AUDIO.test(name) ? 'Аудио' : 'Видео'
export async function* walk(dir: Directory, prefix = dir.name): AsyncGenerator<{file: File; path: string}> {
  for await (const handle of dir.values()) {
    const path = prefix + '/' + handle.name
    if (handle.kind === 'directory') yield* walk(handle as Directory, path)
    else if (supported(handle.name)) yield { file: await handle.getFile(), path }
  }
}

async function draw(blob: Blob, limit: number) {
  const url = URL.createObjectURL(blob)
  try {
    const img = new Image()
    img.src = url
    await img.decode()
    const scale = Math.min(1, limit / Math.max(img.naturalWidth, img.naturalHeight))
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.round(img.naturalWidth * scale))
    canvas.height = Math.max(1, Math.round(img.naturalHeight * scale))
    canvas.getContext('2d')!.drawImage(img, 0, 0, canvas.width, canvas.height)
    return canvas
  } finally { URL.revokeObjectURL(url) }
}

async function save(entry: Entry, data: Payload) {
  await write(['entries', 'files'], tx => {
    tx.objectStore('entries').put(entry)
    tx.objectStore('files').put(data, entry.id)
  })
}
export async function saveImage(file: File, path: string, source: string, folder = '') {
  if (!supported(file.name) || file.size > 40 * 1024 * 1024) throw new Error('Нужна картинка, музыка или видео до 40 МБ.')
  const id = source ? JSON.stringify([source, path]) : newId()
  const old = await read<Entry | undefined>('entries', id)
  const copy = new File([await file.arrayBuffer()], file.name, { type: file.type, lastModified: file.lastModified })
  const kind = mediaKind(file.name)
  const thumb = kind === 'Изображение' ? (await draw(copy, 128)).toDataURL('image/webp') : ''
  await save({ id, kind, name: file.name, tags: old?.tags ?? '', path, folder: old?.folder ?? folder, thumb }, copy)
}

/** Создать виртуальную папку; `parent` — путь родителя. */
export async function createFolder(name: string, parent: string) {
  const clean = name.trim().replaceAll('/', ' ').slice(0, 60)
  if (!clean) throw new Error('У папки должно быть название.')
  const folder = parent ? `${parent}/${clean}` : clean
  const all = await entries()
  if (all.some((e) => e.kind === 'Папка' && (e.folder ?? '') === parent && e.name === clean)) {
    throw new Error('Такая папка уже есть.')
  }
  await save({ id: newId(), kind: 'Папка', name: clean, tags: '', path: folder, folder: parent, thumb: '' }, new File([], clean))
  return folder
}

/** Удалить папку; её содержимое поднимается на уровень выше. */
export async function deleteFolder(entry: Entry) {
  const full = entry.folder ? `${entry.folder}/${entry.name}` : entry.name
  const parent = entry.folder ?? ''
  const all = await entries()
  const siblings = new Set(all.filter(e => e.id !== entry.id && e.kind === 'Папка' && (e.folder ?? '') === parent).map(e => e.name))
  if (all.some(e => e.kind === 'Папка' && e.folder === full && siblings.has(e.name))) {
    throw new Error('В родительской папке уже есть одноимённая подпапка. Сначала переместите её.')
  }
  await write(['entries', 'files'], (tx) => {
    for (const e of all) {
      const at = e.folder ?? ''
      if (at !== full && !at.startsWith(full + '/')) continue
      const next = [parent, at.slice(full.length + 1)].filter(Boolean).join('/')
      tx.objectStore('entries').put({ ...e, folder: next, path: e.kind === 'Папка' ? [next, e.name].filter(Boolean).join('/') : e.path })
    }
    tx.objectStore('entries').delete(entry.id)
    tx.objectStore('files').delete(entry.id)
  })
}

export async function deleteEntry(entry: Entry) {
  if (entry.kind === 'Папка') return deleteFolder(entry)
  await write(['entries', 'files'], (tx) => {
    tx.objectStore('entries').delete(entry.id)
    tx.objectStore('files').delete(entry.id)
  })
}

/** Переложить запись или папку в другую папку. */
export async function moveEntry(entry: Entry, folder: string) {
  if (entry.kind === 'Папка') {
    const oldFull = entry.folder ? `${entry.folder}/${entry.name}` : entry.name
    const newFull = folder ? `${folder}/${entry.name}` : entry.name
    if (folder === (entry.folder ?? '') || folder === oldFull || folder.startsWith(`${oldFull}/`)) return
    const all = await entries()
    if (all.some(e => e.kind === 'Папка' && (e.folder ?? '') === folder && e.name === entry.name)) {
      throw new Error('В этом месте уже есть папка с таким названием.')
    }
    await write(['entries'], (tx) => {
      for (const e of all) {
        const at = e.folder ?? ''
        if (e.id !== entry.id && at !== oldFull && !at.startsWith(`${oldFull}/`)) continue
        const next = e.id === entry.id ? folder : newFull + at.slice(oldFull.length)
        tx.objectStore('entries').put({ ...e, folder: next, path: e.kind === 'Папка' ? [next, e.name].filter(Boolean).join('/') : e.path })
      }
    })
    return
  }
  await write(['entries'], (tx) => tx.objectStore('entries').put({ ...entry, folder, path: entry.path }))
}

async function fetchBlob(url: string) {
  const r = await fetch(url)
  if (!r.ok) throw new Error('Не удалось прочитать изображение карточки.')
  return r.blob()
}
export async function saveCard(kind: CardKind, token: TokenDraft, sheet: Sheet | undefined, portraitUrl: string | undefined, link: TableLink, heroDetails?: string, folder = '') {
  const assets: Record<string, Blob> = {}
  let thumb = ''
  if (portraitUrl) {
    let portrait = await fetchBlob(portraitUrl)
    let key = sheet?.portrait?.kind === 'upload' ? sheet.portrait.asset : token.image
    if (!key) {
      const canvas = await draw(portrait, 512)
      portrait = await new Promise<Blob>((resolve, reject) => canvas.toBlob(b => b ? resolve(b) : reject(new Error('Не удалось сохранить портрет.'))))
      key = 'portrait.png'
    }
    assets[key] = portrait
    thumb = (await draw(portrait, 128)).toDataURL('image/webp')
    if (sheet) sheet.portrait = { kind: 'upload', asset: key }
    else token.image = key
  }
  for (const item of sheet?.inventory ?? []) {
    for (const key of [item.image, item.instance?.template.image]) {
      if (key && !assets[key]) assets[key] = await fetchBlob(await link.mediaUrl(key))
    }
  }
  const details = heroDetails ?? [token.stat, token.resources.hp && `Хиты ${token.resources.hp.current}/${token.resources.hp.max}`, `${token.size}×${token.size}`].filter(Boolean).join(' · ')
  await save({ id: newId(), kind, name: sheet?.name || token.name, tags: '', path: '', folder, thumb, details }, { token, sheet, assets })
}

export async function restoreCard(card: Card, link: TableLink) {
  const names = new Map<string, string>()
  for (const [key, blob] of Object.entries(card.assets)) {
    const name = await link.uploadImage(blob, key.split('.').pop()!)
    if (!name) throw new Error('Не удалось перенести изображение на сцену.')
    names.set(key, name)
  }
  if (card.token.image) card.token.image = names.get(card.token.image)
  if (card.sheet?.portrait?.kind === 'upload') card.sheet.portrait.asset = names.get(card.sheet.portrait.asset)!
  for (const item of card.sheet?.inventory ?? []) {
    if (item.image) item.image = names.get(item.image)
    if (item.instance?.template.image) item.instance.template.image = names.get(item.instance.template.image) ?? null
  }
  return card
}
