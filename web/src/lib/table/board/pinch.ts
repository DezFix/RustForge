// Жест двумя пальцами на телефоне: масштаб и сдвиг карты.
//
// Касание карты действует сразу (шаг по подсвеченной клетке, цель, шаблон), а
// двумя пальцами редко касаются строго одновременно. Поэтому первое касание
// ждёт: если подоспел второй палец — это жест, и доска касания не увидит;
// палец поднят, сдвинут или прошло `HOLD` мс — касание отдаётся доске.

type Pt = { x: number; y: number }

const HOLD = 110
const SLOP = 8

export interface PinchHandlers {
  /** Начался жест: доска бросает то, что делал первый палец. */
  start(): void
  /** Точка карты под `from` должна оказаться под `to`, масштаб — умножиться на `k`. */
  move(from: Pt, to: Pt, k: number): void
}

/** Слушает касания на `host` раньше, чем их получит `canvas`. Возвращает отписку. */
export function pinchZoom(host: HTMLElement, canvas: HTMLCanvasElement, on: PinchHandlers): () => void {
  const fingers = new Map<number, Pt>()
  const replayed = new WeakSet<Event>()
  let held: PointerEvent | null = null
  let timer: ReturnType<typeof setTimeout> | undefined
  let pinching = false
  let last: { mid: Pt; dist: number } | null = null

  const at = (e: PointerEvent): Pt => {
    const r = canvas.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }
  const span = () => {
    const [a, b] = [...fingers.values()]
    return { mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, dist: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y)) }
  }
  function replay(e: PointerEvent, type: 'pointerdown' | 'pointerup') {
    const copy = new PointerEvent(type, {
      bubbles: true, cancelable: true, composed: true,
      pointerId: e.pointerId, pointerType: e.pointerType, isPrimary: e.isPrimary,
      clientX: e.clientX, clientY: e.clientY, screenX: e.screenX, screenY: e.screenY,
      width: e.width, height: e.height, pressure: type === 'pointerdown' ? 0.5 : 0,
      button: 0, buttons: type === 'pointerdown' ? 1 : 0,
    })
    replayed.add(copy)
    canvas.dispatchEvent(copy)
  }
  function drop(): PointerEvent | null {
    const e = held
    held = null
    clearTimeout(timer)
    return e
  }
  function release() {
    const e = drop()
    if (e) replay(e, 'pointerdown')
  }

  function down(e: PointerEvent) {
    if (e.pointerType !== 'touch' || e.target !== canvas || replayed.has(e)) return
    e.stopPropagation()
    fingers.set(e.pointerId, at(e))
    if (pinching) return
    if (fingers.size === 1) {
      held = e
      timer = setTimeout(release, HOLD)
    } else {
      drop()
      pinching = true
      on.start()
      last = span()
    }
  }
  function move(e: PointerEvent) {
    const was = fingers.get(e.pointerId)
    if (!was) return
    const p = at(e)
    if (held) {
      // Начало касания остаётся в `fingers`: от него считается сдвиг.
      if (Math.hypot(p.x - was.x, p.y - was.y) > SLOP) release()
      else return
    }
    fingers.set(e.pointerId, p)
    if (!pinching || fingers.size < 2 || !last) return
    const now = span()
    on.move(last.mid, now.mid, now.dist / last.dist)
    last = now
  }
  function up(e: PointerEvent) {
    if (replayed.has(e) || !fingers.delete(e.pointerId)) return
    if (held && e.type === 'pointerup') {
      // Короткий тычок: сначала касание, потом отпускание.
      release()
      replay(e, 'pointerup')
    } else drop()
    // Оставшийся палец карту не двигает: жест кончится, когда поднимут все.
    if (fingers.size >= 2) last = span()
    else last = null
    if (!fingers.size) pinching = false
  }

  host.addEventListener('pointerdown', down, true)
  host.addEventListener('pointermove', move, true)
  host.addEventListener('pointerup', up, true)
  host.addEventListener('pointercancel', up, true)
  return () => {
    drop()
    host.removeEventListener('pointerdown', down, true)
    host.removeEventListener('pointermove', move, true)
    host.removeEventListener('pointerup', up, true)
    host.removeEventListener('pointercancel', up, true)
  }
}
