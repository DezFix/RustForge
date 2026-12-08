// Плагин «Анимации атак»: по записи «удар» в летописи (её видят все) —
// снаряд от атакующего к цели, вспышка и звук. Данные системы не нужны:
// летопись ядра уже говорит, кто, по кому и попал ли.
const canvas = rf.canvas()
const g = canvas.getContext('2d')
let view = null
const tokens = new Map()
const shots = []

rf.on('view', (v) => { view = v })
rf.on('tokens', (list) => {
  tokens.clear()
  for (const t of list) tokens.set(t.id, t)
})
rf.on('chat', (entry) => {
  if (!entry.body || entry.body.kind !== 'strike') return
  const o = entry.body.outcome
  const from = tokens.get(o.source)
  const to = tokens.get(o.target)
  if (!from || !to) return
  const speed = Number(rf.settings.speed) || 1
  shots.push({ from, to, hit: o.hit, critical: o.critical, start: performance.now(), fly: 420 / speed, burst: 520 / speed, sounded: false })
})

function sound(shot) {
  if (rf.settings.sound === false) return
  if (!shot.hit) {
    rf.tone({ freq: 900, dur: 0.12, type: 'sine', gain: 0.06 })
    return
  }
  rf.tone({ noise: true, dur: 0.16, gain: 0.12 })
  rf.tone({ freq: shot.critical ? 320 : 180, dur: 0.22, type: 'square', gain: 0.08 })
  if (shot.critical) setTimeout(() => rf.tone({ freq: 520, dur: 0.25, type: 'triangle', gain: 0.08 }), 90)
}

function draw(now) {
  const k = window.devicePixelRatio || 1
  g.setTransform(1, 0, 0, 1, 0, 0)
  g.clearRect(0, 0, canvas.width, canvas.height)
  if (!view) return
  g.setTransform(view.scale * k, 0, 0, view.scale * k, view.x * k, view.y * k)
  for (let i = shots.length - 1; i >= 0; i--) {
    const s = shots[i]
    const t = now - s.start
    if (t > s.fly + s.burst) {
      shots.splice(i, 1)
      continue
    }
    const color = s.hit ? (s.critical ? '255,214,96' : '255,110,64') : '200,210,220'
    if (t <= s.fly) {
      const p = t / s.fly
      const ease = p * p * (3 - 2 * p)
      const x = s.from.x + (s.to.x - s.from.x) * ease
      const y = s.from.y + (s.to.y - s.from.y) * ease
      const tail = 0.18
      const tx = s.from.x + (s.to.x - s.from.x) * Math.max(0, ease - tail)
      const ty = s.from.y + (s.to.y - s.from.y) * Math.max(0, ease - tail)
      const grad = g.createLinearGradient(tx, ty, x, y)
      grad.addColorStop(0, `rgba(${color},0)`)
      grad.addColorStop(1, `rgba(${color},0.95)`)
      g.strokeStyle = grad
      g.lineWidth = Math.max(3, s.from.r * 0.22)
      g.lineCap = 'round'
      g.beginPath()
      g.moveTo(tx, ty)
      g.lineTo(x, y)
      g.stroke()
      g.fillStyle = `rgba(${color},1)`
      g.beginPath()
      g.arc(x, y, Math.max(3, s.from.r * 0.16), 0, Math.PI * 2)
      g.fill()
    } else {
      if (!s.sounded) {
        s.sounded = true
        sound(s)
      }
      const p = (t - s.fly) / s.burst
      const r = s.to.r * (s.hit ? (s.critical ? 1.9 : 1.4) : 0.9) * (0.4 + p * 0.8)
      g.strokeStyle = `rgba(${color},${(1 - p) * 0.9})`
      g.lineWidth = Math.max(2, s.to.r * 0.18 * (1 - p))
      g.beginPath()
      g.arc(s.to.x, s.to.y, r, 0, Math.PI * 2)
      g.stroke()
      if (s.hit) {
        g.fillStyle = `rgba(${color},${(1 - p) * 0.35})`
        g.beginPath()
        g.arc(s.to.x, s.to.y, r * 0.8, 0, Math.PI * 2)
        g.fill()
      }
    }
  }
}

requestAnimationFrame(function frame(now) {
  draw(now)
  requestAnimationFrame(frame)
})
