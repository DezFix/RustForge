// Многогранники кубов: вершины и грани. Грани находятся сами — как плоскости,
// по одну сторону от которых лежат все вершины.

export type V3 = [number, number, number]

export interface Face {
  /** Вершины по кругу (индексы). */
  ring: number[]
  normal: V3
  center: V3
  /** Куда смотрит верх цифры на грани. */
  up: V3
  /** Радиус вписанной окружности — по нему размер цифры. */
  inner: number
}

export interface Solid {
  points: V3[]
  faces: Face[]
}

export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
export const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
export const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
export const unit = (a: V3): V3 => {
  const l = Math.hypot(...a) || 1
  return [a[0] / l, a[1] / l, a[2] / l]
}

const PHI = (1 + Math.sqrt(5)) / 2
const signs = [-1, 1]

function points(sides: number): V3[] {
  switch (sides) {
    case 4:
      return [[1, 1, 1], [1, -1, -1], [-1, 1, -1], [-1, -1, 1]]
    case 6:
      return signs.flatMap((x) => signs.flatMap((y) => signs.map((z): V3 => [x, y, z])))
    case 8:
      return signs.flatMap((s): V3[] => [[s, 0, 0], [0, s, 0], [0, 0, s]])
    case 10: {
      // Пятиугольный трапецоэдр: при такой высоте пояса грани плоские.
      const c = Math.cos(Math.PI / 5)
      const h = (1 - c) / (1 + c)
      const belt = Array.from({ length: 10 }, (_, i): V3 => [Math.cos((i * Math.PI) / 5), Math.sin((i * Math.PI) / 5), i % 2 ? h : -h])
      return [...belt, [0, 0, 1], [0, 0, -1]]
    }
    case 12:
      return [
        ...signs.flatMap((x) => signs.flatMap((y) => signs.map((z): V3 => [x, y, z]))),
        ...signs.flatMap((a) => signs.flatMap((b): V3[] => [[0, a / PHI, b * PHI], [a / PHI, b * PHI, 0], [b * PHI, 0, a / PHI]])),
      ]
    default:
      return signs.flatMap((a) => signs.flatMap((b): V3[] => [[0, a, b * PHI], [a, b * PHI, 0], [b * PHI, 0, a]]))
  }
}

function build(sides: number): Solid {
  const list = points(sides).map((p) => p)
  const size = Math.max(...list.map((p) => Math.hypot(...p)))
  const pts = list.map((p): V3 => [p[0] / size, p[1] / size, p[2] / size])
  const faces: Face[] = []
  for (let i = 0; i < pts.length; i++) {
    for (let j = i + 1; j < pts.length; j++) {
      for (let k = j + 1; k < pts.length; k++) {
        let normal = unit(cross(sub(pts[j], pts[i]), sub(pts[k], pts[i])))
        let d = dot(normal, pts[i])
        if (Math.abs(d) < 1e-6) continue
        if (d < 0) {
          normal = [-normal[0], -normal[1], -normal[2]]
          d = -d
        }
        if (pts.some((p) => dot(normal, p) > d + 1e-4)) continue
        if (faces.some((f) => dot(f.normal, normal) > 1 - 1e-6)) continue
        const ring = pts.map((p, n) => ({ p, n })).filter(({ p }) => dot(normal, p) > d - 1e-4).map(({ n }) => n)
        const center = ring.reduce((s, n): V3 => [s[0] + pts[n][0] / ring.length, s[1] + pts[n][1] / ring.length, s[2] + pts[n][2] / ring.length], [0, 0, 0] as V3)
        // Верх — самая дальняя от центра вершина (у ромба кости к10 — вершина пояса).
        const far = ring.reduce((a, b) => (Math.hypot(...sub(pts[a], center)) >= Math.hypot(...sub(pts[b], center)) ? a : b))
        const u = unit(sub(pts[far], center))
        const v = cross(normal, u)
        const angle = (n: number) => {
          const r = sub(pts[n], center)
          return Math.atan2(dot(r, v), dot(r, u))
        }
        ring.sort((a, b) => angle(a) - angle(b))
        let up = u
        if (sides === 6) up = unit([u[0] + v[0], u[1] + v[1], u[2] + v[2]])
        const inner = Math.min(...ring.map((n, at) => {
          const a = pts[n]
          const b = pts[ring[(at + 1) % ring.length]]
          const edge = unit(sub(b, a))
          const r = sub(center, a)
          const along = dot(r, edge)
          return Math.sqrt(Math.max(0, dot(r, r) - along * along))
        }))
        faces.push({ ring, normal, center, up, inner })
      }
    }
  }
  return { points: pts, faces }
}

const cache = new Map<number, Solid>()

/** Фигура для кости: к3 и к2 катятся кубиком, необычные — двадцатигранником. */
export function solid(sides: number): Solid {
  const shape = [4, 6, 8, 10, 12, 20].find((s) => s >= sides) ?? 20
  let s = cache.get(shape)
  if (!s) {
    s = build(shape)
    cache.set(shape, s)
  }
  return s
}
