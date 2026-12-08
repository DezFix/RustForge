// Миры мастера (Rust: app/src-tauri/src/worlds.rs) и системные диалоги.
import { backend } from './backend'
import { ask, open, save } from '@tauri-apps/plugin-dialog'
import type { WorldInfo } from '../protocol/WorldInfo'
import type { LanOffer } from '../protocol/LanOffer'
import type { SystemEntry } from '../protocol/SystemEntry'
import type { ModuleEntry } from '../protocol/ModuleEntry'
import { isDevMaster } from '../env'

export const worldsList = () => backend.invoke<WorldInfo[]>('worlds_list')
export const worldCreate = (name: string, system: string, campaign: string) =>
  backend.invoke<WorldInfo>('world_create', { name, system, campaign })
export const worldOpen = (id: string) => backend.invoke<WorldInfo>('world_open', { id })
export const worldDelete = (id: string) => backend.invoke<void>('world_delete', { id })

export const systemsList = () => backend.invoke<SystemEntry[]>('systems_list')
export const systemRemove = (id: string) => backend.invoke<void>('system_remove', { id })

/** Установить систему из папки (`folder`) или ZIP. `null` — пользователь передумал. */
export async function installSystem(folder: boolean): Promise<SystemEntry | null> {
  const path = await open(folder
    ? { title: 'Папка системы (с system.json)', directory: true, multiple: false }
    : { title: 'Архив системы', directory: false, multiple: false, filters: [{ name: 'Пакет системы', extensions: ['zip'] }] })
  if (!path || Array.isArray(path)) return null
  return backend.invoke<SystemEntry>('system_install', { path })
}

export const modulesList = () => backend.invoke<ModuleEntry[]>('modules_list')
export const moduleRemove = (id: string) => backend.invoke<void>('module_remove', { id })

/** Установить модуль из папки (`folder`, с module.json) или ZIP. `null` — пользователь передумал. */
export async function installModule(folder: boolean): Promise<ModuleEntry | null> {
  const path = await open(folder
    ? { title: 'Папка модуля (с module.json)', directory: true, multiple: false }
    : { title: 'Архив модуля', directory: false, multiple: false, filters: [{ name: 'Пакет модуля', extensions: ['zip'] }] })
  if (!path || Array.isArray(path)) return null
  return backend.invoke<ModuleEntry>('module_install', { path })
}

const pictures = new Map<string, string>()
/** Картинка карточки мира (URL в памяти окна). */
export async function worldPicture(w: WorldInfo): Promise<string | null> {
  if (!w.picture) return null
  const key = `${w.id}/${w.picture}`
  const cached = pictures.get(key)
  if (cached) return cached
  const bytes = await backend.invoke<ArrayBuffer>('world_picture', { id: w.id, name: w.picture })
  const url = URL.createObjectURL(new Blob([bytes]))
  pictures.set(key, url)
  return url
}

const ARCHIVE = [{ name: 'Архив RustForge', extensions: ['zip'] }]

/** Сохранить открытый мир или выбранную кампанию в архив. */
export async function exportWorld(name: string, campaignId: string | null = null): Promise<boolean> {
  const safe = name.replace(/[\\/:*?"<>|]+/g, ' ').trim() || 'мир'
  const title = campaignId ? 'Сохранить кампанию архивом' : 'Сохранить мир архивом'
  const path = await save({ title, defaultPath: `${safe}.zip`, filters: ARCHIVE })
  if (!path) return false
  await backend.invoke('world_export', { path, campaignId })
  return true
}

/** Добавить мир из архива. `null` — пользователь передумал. */
export async function importWorld(): Promise<WorldInfo | null> {
  const path = await open({ title: 'Открыть архив мира или кампании', multiple: false, directory: false, filters: ARCHIVE })
  if (!path || Array.isArray(path)) return null
  return backend.invoke<WorldInfo>('world_import', { path })
}

export const shareStart = (campaignId: string | null) => backend.invoke<LanOffer>('share_start', { campaignId })
export const shareStop = () => backend.invoke<void>('share_stop')
export const shareDiscover = () => backend.invoke<LanOffer[]>('share_discover')
export const shareImport = (offer: LanOffer) => backend.invoke<WorldInfo>('share_import', { offer })

export const confirmDanger = async (message: string): Promise<boolean> =>
  isDevMaster ? confirm(message) : ask(message, { title: 'Подтвердите', kind: 'warning', okLabel: 'Удалить', cancelLabel: 'Отмена' })
