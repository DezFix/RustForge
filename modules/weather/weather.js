// Плагин «Погода»: осадки в координатах сцены, поверх карты.
// У игрока при тумане войны — только в открытых клетках.
const canvas = rf.canvas()
const g = canvas.getContext('2d')
let view = null
let scene = null
const LEAVES = ['#e2a24d', '#bb5d30', '#d5b46a', '#954128']
const rand = (n) => Math.abs(Math.sin(n * 973.093) * 43117.381) % 1
const wrap = (n, mod) => ((n % mod) + mod) % mod

rf.on('view', (v) => { view = v })
rf.on('scene', (s) => { scene = s })

function clip(s) {
  g.beginPath()
  if (s.fog) {
    const size = s.grid.size
    for (const [col, row] of s.revealed || []) g.rect(col * size, row * size, size, size)
  } else {
    g.rect(0, 0, s.width, s.height)
  }
  g.clip()
}

function paint(now) {
  const k = window.devicePixelRatio || 1
  g.setTransform(1, 0, 0, 1, 0, 0)
  g.clearRect(0, 0, canvas.width, canvas.height)
  const a = scene && scene.atmosphere
  if (!view || !a || a.weather === 'clear' || a.intensity <= 0) return
  if (scene.fog && !(scene.revealed || []).length) return
  const { width: w, height: h } = scene
  g.setTransform(view.scale * k, 0, 0, view.scale * k, view.x * k, view.y * k)
  g.save()
  clip(scene)
  const strength = a.intensity / 100
  const t = now / 1000
  if (a.weather === 'fog') {
    for (let i = 1; i <= 15; i++) {
      const x = wrap(rand(i + 41) * w + t * (6 + rand(i + 60) * 10), w)
      const y = rand(i + 13) * h
      const rx = w * (0.11 + rand(i + 73) * 0.16)
      const ry = h * (0.025 + rand(i + 99) * 0.08)
      for (const size of [1, 0.83, 0.66, 0.49, 0.32]) {
        g.fillStyle = `rgba(204,215,226,${strength * 0.04})`
        g.beginPath()
        g.ellipse(x, y, rx * size, ry * size, 0, 0, Math.PI * 2)
        g.fill()
      }
    }
    g.restore()
    return
  }
  const density = Number(rf.settings.density) || 1
  const rain = a.weather === 'rain'
  const count = Math.round((22 + strength * (rain ? 420 : 170)) * density)
  for (let i = 1; i <= count; i++) {
    const z = 0.5 + rand(i + 463)
    const x = wrap(rand(i) * w + t * (rain ? -145 : 32) * z + Math.sin(t * z + i) * 18, w)
    const y = wrap(rand(i + 28) * h + t * (rain ? 530 : 66) * z, h)
    if (rain) {
      g.strokeStyle = `rgba(184,220,241,${0.24 + z * 0.17})`
      g.lineWidth = 1.6 * z
      g.beginPath()
      g.moveTo(x, y)
      g.lineTo(x - 9 * z, y + 33 * z)
      g.stroke()
    } else if (a.weather === 'snow') {
      g.fillStyle = `rgba(244,248,255,${0.38 + z * 0.23})`
      g.beginPath()
      g.arc(x, y, 2.1 * z, 0, Math.PI * 2)
      g.fill()
    } else {
      const tilt = Math.sin(t * z * 2 + i) * 8 * z
      g.globalAlpha = 0.7
      g.fillStyle = LEAVES[i % LEAVES.length]
      g.beginPath()
      g.moveTo(x, y)
      g.lineTo(x + 5 * z + tilt, y - 7 * z)
      g.lineTo(x + tilt, y - 13 * z)
      g.lineTo(x - 4 * z, y - 5 * z)
      g.closePath()
      g.fill()
      g.globalAlpha = 1
    }
  }
  g.restore()
}

let last = 0
requestAnimationFrame(function frame(now) {
  if (now - last >= 38) {
    last = now
    paint(now)
  }
  requestAnimationFrame(frame)
})
