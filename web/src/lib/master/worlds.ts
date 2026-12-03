// Миры мастера (Rust: app/src-tauri/src/worlds.rs) и системные диалоги.
import { backend } from './backend'
import { ask, open, save } from '@tauri-apps/plugin-dialog'
import type { WorldInfo } from '../protocol/WorldInfo'
import { isDevMaster } from '../env'

export const worldsList = () => backend.invoke<WorldInfo[]>('worlds_list')
export const worldCreate = (name: string) => backend.invoke<WorldInfo>('world_create', { name })
export const worldOpen = (id: string) => backend.invoke<WorldInfo>('world_open', { id })
export const worldDelete = (id: string) => backend.invoke<void>('world_delete', { id })

const ARCHIVE = [{ name: 'Архив мира RustForge', extensions: ['zip'] }]

/** Сохранить открытый мир в архив. `false` — пользователь передумал. */
export async function exportWorld(name: string): Promise<boolean> {
  const safe = name.replace(/[\\/:*?"<>|]+/g, ' ').trim() || 'мир'
  const path = await save({ title: 'Сохранить мир архивом', defaultPath: `${safe}.zip`, filters: ARCHIVE })
  if (!path) return false
  await backend.invoke('world_export', { path })
  return true
}

/** Добавить мир из архива. `null` — пользователь передумал. */
export async function importWorld(): Promise<WorldInfo | null> {
  const path = await open({ title: 'Открыть архив мира', multiple: false, directory: false, filters: ARCHIVE })
  if (!path || Array.isArray(path)) return null
  return backend.invoke<WorldInfo>('world_import', { path })
}

export const confirmDanger = async (message: string): Promise<boolean> =>
  isDevMaster ? confirm(message) : ask(message, { title: 'Подтвердите', kind: 'warning', okLabel: 'Удалить', cancelLabel: 'Отмена' })
