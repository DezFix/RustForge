<!-- 3D-кубики на поле (макеты table-real-games.html и forge-auras-traders.html):
     катятся по карте, показывают выпавшее и гаснут. Место и размер кости — в
     координатах сцены, поэтому камера едет мимо них, как мимо токенов.
     Итог приходит с сервера — здесь только картинка. -->
<script lang="ts">
  import type { TableState } from '../state.svelte'
  import { dice3d, diceOf, type ThrownDie } from './dice.svelte'
  import { cross, dot, solid, unit, type V3 } from './solids'

  interface Camera { x: number; y: number; scale: number }

  let { table, view, side: covered }: {
    table: TableState
    /** Камера доски; `null` — карты нет, кости катятся по экрану. */
    view: () => Camera | null
    /** Ширина боковой панели, px: под неё кости не бросаем. */
    side: number
  } = $props()

  const SCREEN: Camera = { x: 0, y: 0, scale: 1 }

  const ROLL = 1100
  const HOLD = 1500
  const FADE = 400
  const LIMIT = 28
  const COLORS: Record<number, [number, number, number]> = {
    4: [122, 78, 36], 6: [48, 84, 140], 8: [104, 92, 34], 10: [38, 104, 84], 12: [98, 56, 128], 20: [146, 48, 34],
  }

  interface Flying extends ThrownDie {
    /** Сцена, на которой лежит кость; пусто — экран без карты. */
    scene: string
    start: number
    from: [number, number]
    to: [number, number]
    /** Ось и обороты, которые остаётся докатить. */
    axis: V3
    turns: number
    /** Базис конечного положения: строки — оси экрана в осях кости. */
    rest: [V3, V3, V3]
    size: number
  }

  let canvas = $state<HTMLCanvasElement>()
  let dice: Flying[] = []
  let frame = 0
  let side = 1

  const spin = (p: V3, k: V3, a: number): V3 => {
    const c = Math.cos(a)
    const s = Math.sin(a)
    const x = cross(k, p)
    const d = dot(k, p) * (1 - c)
    return [p[0] * c + x[0] * s + k[0] * d, p[1] * c + x[1] * s + k[1] * d, p[2] * c + x[2] * s + k[2] * d]
  }

  function launch(list: ThrownDie[]) {
    if (!canvas || !list.length) return
    const camera = view()
    const cam = camera ?? SCREEN
    const scene = camera ? (table.scene?.id ?? '') : ''
    // Бросок ложится в видимую часть поля и остаётся на этом месте карты.
    const box = { width: Math.max(200, canvas.clientWidth - covered), height: canvas.clientHeight }
    const onMap = (x: number, y: number): [number, number] => [(x - cam.x) / cam.scale, (y - cam.y) / cam.scale]
    const size = Math.max(26, Math.min(46, box.width / 18)) * (list.length > 6 ? 0.8 : 1)
    const perRow = Math.min(list.length, 5)
    const rows = Math.ceil(list.length / perRow)
    const gap = size * 2.3
    // Соседние броски не ложатся друг на друга.
    const cx = box.width / 2 + (dice.length ? (Math.random() - 0.5) * box.width * 0.4 : 0)
    const cy = box.height * 0.42 + (dice.length ? (Math.random() - 0.5) * box.height * 0.3 : 0)
    side = -side
    const now = performance.now()
    for (const [i, d] of list.entries()) {
      const row = Math.floor(i / perRow)
      const inRow = row === rows - 1 ? list.length - row * perRow : perRow
      const to: [number, number] = [
        cx + ((i % perRow) - (inRow - 1) / 2) * gap + (Math.random() - 0.5) * size * 0.4,
        cy + (row - (rows - 1) / 2) * gap + (Math.random() - 0.5) * size * 0.4,
      ]
      const { normal, up } = solid(d.sides).faces[0]
      // Выпавшая грань — к зрителю, цифра вверх, с небольшим наклоном.
      const tilt: V3 = unit([1, (Math.random() - 0.5) * 1.4, 0])
      const right = cross(up, normal)
      const basis = [right, up, normal] as [V3, V3, V3]
      const lean = 0.32
      const rest = [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map((axis) => {
        const a = spin(axis as V3, tilt, lean)
        return [0, 1, 2].map((n) => a[0] * basis[0][n] + a[1] * basis[1][n] + a[2] * basis[2][n]) as V3
      }) as [V3, V3, V3]
      dice.push({
        ...d, rest, scene,
        size: size / cam.scale,
        to: onMap(...to),
        from: onMap(to[0] - side * (box.width * 0.5 + Math.random() * 120), to[1] + box.height * (0.15 + Math.random() * 0.25)),
        start: now + i * 45,
        axis: unit([0.4 + Math.random() * 0.4, side, (Math.random() - 0.5) * 0.8]),
        turns: 2 + Math.random(),
      })
    }
    if (dice.length > LIMIT) dice = dice.slice(-LIMIT)
    if (!frame) frame = requestAnimationFrame(draw)
  }

  function draw(now: number) {
    frame = 0
    const ctx = canvas?.getContext('2d')
    if (!canvas || !ctx) return
    const ratio = window.devicePixelRatio || 1
    const [w, h] = [Math.round(canvas.clientWidth * ratio), Math.round(canvas.clientHeight * ratio)]
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h]
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.clearRect(0, 0, w, h)
    const camera = view()
    const scene = camera ? (table.scene?.id ?? '') : ''
    dice = dice.filter((d) => d.scene === scene && now - d.start < ROLL + HOLD + FADE)
    for (const d of dice) if (now >= d.start) drawDie(ctx, d, now - d.start, ratio, camera ?? SCREEN)
    if (dice.length) frame = requestAnimationFrame(draw)
  }

  function drawDie(ctx: CanvasRenderingContext2D, d: Flying, t: number, ratio: number, cam: Camera) {
    const size = d.size * cam.scale
    const k = Math.min(1, t / ROLL)
    const ease = 1 - (1 - k) ** 3
    // Два затухающих подскока.
    const hop = Math.abs(Math.sin(k * Math.PI * 2.5)) * (1 - k) ** 2 * size * 2.2
    const x = cam.x + (d.from[0] + (d.to[0] - d.from[0]) * ease) * cam.scale
    const y = cam.y + (d.from[1] + (d.to[1] - d.from[1]) * ease) * cam.scale
    const angle = (1 - ease) * d.turns * Math.PI * 2
    const r = size * (1 + hop / 400)
    const shape = solid(d.sides)
    const color = COLORS[[4, 6, 8, 10, 12, 20].find((s) => s >= d.sides) ?? 20]
    const place = (p: V3): V3 => spin([dot(d.rest[0], p), dot(d.rest[1], p), dot(d.rest[2], p)], d.axis, angle)
    const alpha = Math.min(1, (ROLL + HOLD + FADE - t) / FADE) * (d.kept ? 1 : 0.45)

    ctx.setTransform(ratio, 0, 0, ratio, x * ratio, y * ratio)
    ctx.globalAlpha = alpha * 0.4
    ctx.fillStyle = '#000'
    ctx.beginPath()
    ctx.ellipse(r * 0.1 + hop * 0.15, r * 0.5, r * 0.95, r * 0.8, 0, 0, Math.PI * 2)
    ctx.fill()
    ctx.globalAlpha = alpha

    const pts = shape.points.map(place)
    for (const [i, f] of shape.faces.entries()) {
      const n = place(f.normal)
      if (n[2] <= 0.02) continue
      const light = 0.45 + 0.75 * Math.max(0, dot(n, [-0.35, 0.5, 0.79]))
      ctx.setTransform(ratio, 0, 0, ratio, x * ratio, (y - hop) * ratio)
      ctx.beginPath()
      for (const [at, v] of f.ring.entries()) {
        const [px, py] = [pts[v][0] * r, -pts[v][1] * r]
        if (at) ctx.lineTo(px, py)
        else ctx.moveTo(px, py)
      }
      ctx.closePath()
      ctx.fillStyle = `rgb(${color.map((c) => Math.min(255, Math.round(c * light))).join(',')})`
      ctx.fill()
      ctx.strokeStyle = '#e6cf9c'
      ctx.lineWidth = 1.1
      ctx.lineJoin = 'round'
      ctx.stroke()
      const label = d.faces[i]
      if (!label) continue
      // Цифра лежит на грани: оси грани проецируются вместе с ней.
      const u = place(f.up)
      const s = cross(u, n)
      const c = place(f.center)
      ctx.transform(s[0], -s[1], -u[0], u[1], c[0] * r, -c[1] * r)
      const px = f.inner * r * (label.length > 1 ? 1.05 : 1.35)
      ctx.font = `700 ${px}px Georgia, serif`
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillStyle = i === 0 ? '#fff' : '#ffffffb0'
      ctx.fillText(label, 0, px * 0.06)
      // У шестёрки и девятки снизу черта, чтобы не путать.
      if (label === '6' || label === '9') ctx.fillRect(-px * 0.22, px * 0.46, px * 0.44, Math.max(1, px * 0.06))
    }
    ctx.globalAlpha = 1
  }

  $effect(() => {
    table.onRoll = (roll) => {
      // Анимацию отключает своя галочка в «Настройках», а не система.
      if (dice3d.on && !document.hidden) launch(diceOf(roll))
    }
    return () => {
      table.onRoll = null
      cancelAnimationFrame(frame)
      frame = 0
    }
  })
</script>

<canvas class="dice3d" bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; z-index: 6; pointer-events: none; }
</style>
