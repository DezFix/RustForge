// Виды стен — готовые наборы «что задерживает» (как в макете: «Тип: Обычная ▾»).
import type { WallBlocks } from '../protocol/WallBlocks'

export interface WallKind { id: string; name: string; blocks: WallBlocks }

export const WALL_KINDS: WallKind[] = [
  { id: 'normal', name: 'Обычная', blocks: { movement: true, sight: true, light: true, sound: true } },
  { id: 'window', name: 'Окно', blocks: { movement: true, sight: false, light: false, sound: true } },
  { id: 'invisible', name: 'Невидимая', blocks: { movement: true, sight: false, light: false, sound: false } },
  { id: 'curtain', name: 'Завеса', blocks: { movement: false, sight: true, light: true, sound: false } },
]

export const BLOCK_NAMES: { key: keyof WallBlocks; name: string }[] = [
  { key: 'movement', name: 'Блокирует движение' },
  { key: 'sight', name: 'Блокирует зрение' },
  { key: 'light', name: 'Блокирует свет' },
  { key: 'sound', name: 'Блокирует звук' },
]

/** Вид стены по её флагам; `custom` — своя комбинация. */
export function wallKind(b: WallBlocks): string {
  return WALL_KINDS.find((k) => BLOCK_NAMES.every(({ key }) => k.blocks[key] === b[key]))?.id ?? 'custom'
}

/** Свет, который токен несёт с собой (футы: яркий / тусклый). */
export const CARRIED_LIGHTS = [
  { id: 'none', name: 'Нет', bright: 0, dim: 0, flame: false },
  { id: 'candle', name: 'Свеча · 5/10', bright: 5, dim: 10, flame: true },
  { id: 'torch', name: 'Факел · 20/40', bright: 20, dim: 40, flame: true },
  { id: 'lantern', name: 'Фонарь · 30/60', bright: 30, dim: 60, flame: false },
]

/** Пресеты источника света на сцене; огонь мерцает. */
export const LIGHT_PRESETS = [
  { id: 'candle', name: 'Свеча', bright: 5, dim: 10, color: '#ffb35c', flame: true },
  { id: 'torch', name: 'Факел', bright: 20, dim: 40, color: '#ffb35c', flame: true },
  { id: 'fire', name: 'Костёр', bright: 20, dim: 40, color: '#ff7a3c', flame: true },
  { id: 'lantern', name: 'Фонарь', bright: 30, dim: 60, color: '#ffd98a', flame: false },
  { id: 'magic', name: 'Магический свет', bright: 20, dim: 40, color: '#9fe6f7', flame: false },
]
