// Действия мастера с отменой: каждое знает, как себя откатить.
import type { Grid } from '../protocol/Grid'
import type { Note } from '../protocol/Note'
import type { NoteDraft } from '../protocol/NoteDraft'
import type { ObjectDraft } from '../protocol/ObjectDraft'
import type { SceneObject } from '../protocol/SceneObject'
import type { Token } from '../protocol/Token'
import type { TokenDraft } from '../protocol/TokenDraft'
import type { Light } from '../protocol/Light'
import type { LightDraft } from '../protocol/LightDraft'
import type { Lighting } from '../protocol/Lighting'
import type { Atmosphere } from '../protocol/Atmosphere'
import type { Wall } from '../protocol/Wall'
import type { WallDraft } from '../protocol/WallDraft'
import type { History } from './history.svelte'
import type { Encounter } from '../protocol/Encounter'
import { newId, type TableState } from './state.svelte'

export const tokenDraft = (t: Token): TokenDraft => ({
  image: t.image,
  name: t.name, col: t.col, row: t.row, size: t.size, color: t.color, owner: t.owner, hidden: t.hidden, character: t.character,
  resources: { ...t.resources }, bars: [...t.bars], conditions: t.conditions, stat: t.stat, vision: t.vision ?? undefined, template: t.template,
  aura: t.aura ? { ...t.aura } : undefined, facing: t.facing, disposition: t.disposition,
})
export const wallDraft = (w: Wall): WallDraft => ({ x1: w.x1, y1: w.y1, x2: w.x2, y2: w.y2, blocks: { ...w.blocks }, door: w.door ? { ...w.door } : null })
const lightDraft = (l: Light): LightDraft => ({ x: l.x, y: l.y, bright: l.bright, dim: l.dim, color: l.color, flame: l.flame, disabled: l.disabled, hidden: l.hidden })
const cellKey = (c: [number, number]) => `${c[0]},${c[1]}`
const objectDraft = (o: SceneObject): ObjectDraft => ({ asset: o.asset, x: o.x, y: o.y, w: o.w, h: o.h, rotation: o.rotation, hidden: o.hidden, roof: o.roof, order: o.order })
const noteDraft = (n: Note): NoteDraft => ({ x: n.x, y: n.y, title: n.title, text: n.text, mechanism: n.mechanism })

export class MasterActions {
  constructor(private table: TableState, private history: History) {}

  private get sceneId(): string {
    return this.table.scene?.id ?? ''
  }

  // --- токены ---
  createToken(token: TokenDraft): string {
    const id = newId()
    this.history.do('Новый токен', [{ type: 'createToken', sceneId: this.sceneId, id, token }], [{ type: 'deleteToken', id }])
    return id
  }

  /** Сохранённая встреча на карту одним шагом отмены; вернёт id токенов. */
  placeEncounter(e: Encounter, at: [number, number]): string[] {
    const ids = e.tokens.map(() => newId())
    this.history.do('Встреча', [{ type: 'placeEncounter', id: e.id, sceneId: this.sceneId, at, ids }], ids.map((id) => ({ type: 'deleteToken', id })))
    return ids
  }

  updateToken(t: Token, patch: Partial<TokenDraft>) {
    const before = tokenDraft(t)
    const after = { ...before, ...patch }
    Object.assign(t, patch) // сразу на экране; сервер подтвердит
    this.history.do('Правка токена', [{ type: 'updateToken', id: t.id, token: after }], [{ type: 'updateToken', id: t.id, token: before }])
  }

  moveToken(t: Token, col: number, row: number) {
    const from = { col: t.col, row: t.row }
    this.history.do('Перемещение', [{ type: 'moveToken', id: t.id, col, row }], [{ type: 'moveToken', id: t.id, ...from }])
  }

  deleteToken(t: Token) {
    this.history.do(
      'Удаление токена',
      [{ type: 'deleteToken', id: t.id }],
      [{ type: 'createToken', sceneId: this.sceneId, id: t.id, token: tokenDraft(t) }],
    )
  }

  // --- объекты ---
  createObject(object: ObjectDraft): string {
    const id = newId()
    this.history.do('Новый объект', [{ type: 'createObject', sceneId: this.sceneId, id, object }], [{ type: 'deleteObject', id }])
    return id
  }

  updateObject(o: SceneObject, patch: Partial<ObjectDraft>) {
    const before = objectDraft(o)
    const after = { ...before, ...patch }
    Object.assign(o, patch)
    this.history.do('Правка объекта', [{ type: 'updateObject', id: o.id, object: after }], [{ type: 'updateObject', id: o.id, object: before }])
  }

  deleteObject(o: SceneObject) {
    this.history.do(
      'Удаление объекта',
      [{ type: 'deleteObject', id: o.id }],
      [{ type: 'createObject', sceneId: this.sceneId, id: o.id, object: objectDraft(o) }],
    )
  }

  // --- заметки ---
  createNote(note: NoteDraft): string {
    const id = newId()
    this.history.do('Новая заметка', [{ type: 'createNote', sceneId: this.sceneId, id, note }], [{ type: 'deleteNote', id }])
    return id
  }

  updateNote(n: Note, patch: Partial<NoteDraft>) {
    const before = noteDraft(n)
    const after = { ...before, ...patch }
    Object.assign(n, patch)
    this.history.do('Правка заметки', [{ type: 'updateNote', id: n.id, note: after }], [{ type: 'updateNote', id: n.id, note: before }])
  }

  deleteNote(n: Note) {
    this.history.do(
      'Удаление заметки',
      [{ type: 'deleteNote', id: n.id }],
      [{ type: 'createNote', sceneId: this.sceneId, id: n.id, note: noteDraft(n) }],
    )
  }

  // --- стены и двери ---
  /** Ломаная стен одним шагом отмены. */
  createWalls(walls: WallDraft[]): string[] {
    const items = walls.map((wall) => ({ id: newId(), wall }))
    this.history.do(
      items.length > 1 ? 'Стены' : walls[0]?.door ? 'Новая дверь' : 'Новая стена',
      items.map(({ id, wall }) => ({ type: 'createWall' as const, sceneId: this.sceneId, id, wall })),
      items.map(({ id }) => ({ type: 'deleteWall' as const, id })),
    )
    return items.map((x) => x.id)
  }

  updateWall(w: Wall, patch: Partial<WallDraft>, label = 'Правка стены') {
    const before = wallDraft(w)
    const after = { ...before, ...patch }
    Object.assign(w, patch)
    this.history.do(label, [{ type: 'updateWall', id: w.id, wall: after }], [{ type: 'updateWall', id: w.id, wall: before }])
  }

  deleteWall(w: Wall) {
    this.history.do('Удаление стены', [{ type: 'deleteWall', id: w.id }], [{ type: 'createWall', sceneId: this.sceneId, id: w.id, wall: wallDraft(w) }])
  }

  // --- свет ---
  createLight(light: LightDraft): string {
    const id = newId()
    this.history.do('Новый свет', [{ type: 'createLight', sceneId: this.sceneId, id, light }], [{ type: 'deleteLight', id }])
    return id
  }

  updateLight(l: Light, patch: Partial<LightDraft>) {
    const before = lightDraft(l)
    const after = { ...before, ...patch }
    Object.assign(l, patch)
    this.history.do('Правка света', [{ type: 'updateLight', id: l.id, light: after }], [{ type: 'updateLight', id: l.id, light: before }])
  }

  deleteLight(l: Light) {
    this.history.do('Удаление света', [{ type: 'deleteLight', id: l.id }], [{ type: 'createLight', sceneId: this.sceneId, id: l.id, light: lightDraft(l) }])
  }

  // --- туман ---
  /** Открыть или закрыть клетки; отмена возвращает только то, что реально поменялось. */
  fog(cells: [number, number][], reveal: boolean) {
    const open = new Set(this.table.vision.revealed.map(cellKey))
    const changed = cells.filter((c) => open.has(cellKey(c)) !== reveal)
    if (!changed.length) return
    const sceneId = this.sceneId
    this.history.do(
      reveal ? 'Туман: открыто' : 'Туман: закрыто',
      [{ type: 'fog', sceneId, cells: changed, reveal }],
      [{ type: 'fog', sceneId, cells: changed, reveal: !reveal }],
    )
  }

  fogAll(reveal: boolean) {
    const sceneId = this.sceneId
    const before = this.table.vision.revealed.map((c) => [c[0], c[1]] as [number, number])
    this.history.do(
      reveal ? 'Туман: открыть всё' : 'Туман: закрыть всё',
      [{ type: 'fogAll', sceneId, reveal }],
      [{ type: 'fogAll', sceneId, reveal: false }, { type: 'fog', sceneId, cells: before, reveal: true }],
    )
  }

  setAtmosphere(patch: Partial<Atmosphere>, darkness?: number) {
    const s = this.table.scene
    if (!s) return
    const before = { ...s.atmosphere }
    const after = { ...before, ...patch }
    this.history.do('Атмосфера', [{ type: 'setAtmosphere', sceneId: s.id, atmosphere: after, darkness: darkness ?? s.lighting.darkness }],
      [{ type: 'setAtmosphere', sceneId: s.id, atmosphere: before, darkness: s.lighting.darkness }])
  }

  setLighting(patch: Partial<Lighting>) {
    const s = this.table.scene
    if (!s) return
    const before = { ...s.lighting }
    const after = { ...before, ...patch }
    s.lighting = after
    this.history.do('Освещение', [{ type: 'setLighting', sceneId: s.id, lighting: after }], [{ type: 'setLighting', sceneId: s.id, lighting: before }])
  }

  // --- сцена ---
  setGrid(grid: Grid) {
    const before = this.table.scene?.grid
    if (!before) return
    this.history.do(
      'Сетка',
      [{ type: 'setGrid', sceneId: this.sceneId, grid }],
      [{ type: 'setGrid', sceneId: this.sceneId, grid: { ...before } }],
    )
  }
}
