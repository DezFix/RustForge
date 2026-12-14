<!-- Эффекты поверх карты: осадки и туман сцены, полёт удара от атакующего
     к цели со вспышкой и звуком. Рисует только открытое: у игрока при тумане
     войны осадки — в открытых клетках, скрытые токены не участвуют.
     Параметры — в окне «Параметры» (раздел «Правила стола»). -->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import type { ChatEntry } from '../../protocol/ChatEntry'
  import { cellCenter } from '../grid'
  import { sceneSize } from './atmosphere'
  import type { TableState } from '../state.svelte'

  let { table, view }: {
    table: TableState
    /** Камера доски; `null` — доски нет. */
    view: () => { x: number; y: number; scale: number } | null
  } = $props()

  let canvas: HTMLCanvasElement | undefined = $state()

  const LEAVES = ['#e2a24d', '#bb5d30', '#d5b46a', '#954128']
  const rand = (n: number) => Math.abs(Math.sin(n * 973.093) * 43117.381) % 1
  const wrap = (n: number, mod: number) => ((n % mod) + mod) % mod

  interface Spot { x: number; y: number; r: number }
  interface Shot { from: Spot; to: Spot; hit: boolean; critical: boolean; start: number; fly: number; burst: number; sounded: boolean }
  const shots: Shot[] = []

  const density = $derived(Number(table.setting('core', 'weatherDensity', 1)) || 1)
  const fxOn = $derived(table.setting<boolean>('core', 'attackFx', true))
  const soundOn = $derived(table.setting<boolean>('core', 'attackSound', true))
  const speed = $derived(Number(table.setting('core', 'attackSpeed', 1)) || 1)

  /** Открытые токены сцены: центр и радиус в координатах карты. */
  function spot(id: string): Spot | null {
    const s = table.scene
    const t = table.tokens.find((x) => x.id === id && !x.hidden)
    if (!s || !t) return null
    const c = cellCenter(s.grid, t.col, t.row, t.size)
    return { x: c.x, y: c.y, r: (t.size * s.grid.size) / 2 }
  }

  // Новые открытые записи «удар» — полёт снаряда.
  let seenChat = Infinity
  onMount(() => (seenChat = table.chat.at(-1)?.id ?? -1))
  $effect(() => {
    const fresh = table.chat.filter((e) => e.id > seenChat)
    if (!fresh.length) return
    seenChat = fresh.at(-1)!.id
    if (!fxOn) return
    for (const e of fresh as ChatEntry[]) {
      if (e.audience.kind !== 'public' || e.body.kind !== 'strike') continue
      const o = e.body.outcome
      if (o.sceneId !== table.scene?.id) continue
      const from = spot(o.source)
      const to = spot(o.target)
      if (!from || !to) continue
      shots.push({ from, to, hit: o.hit, critical: o.critical, start: performance.now(), fly: 420 / speed, burst: 520 / speed, sounded: false })
    }
  })

  let audio: AudioContext | null = null
  function tone(o: { freq?: number; dur: number; type?: OscillatorType; gain: number; noise?: boolean }) {
    audio ??= new AudioContext()
    if (audio.state === 'suspended') void audio.resume()
    const now = audio.currentTime
    const gain = audio.createGain()
    gain.gain.setValueAtTime(o.gain, now)
    gain.gain.exponentialRampToValueAtTime(0.0001, now + o.dur)
    gain.connect(audio.destination)
    if (o.noise) {
      const buf = audio.createBuffer(1, Math.ceil(audio.sampleRate * o.dur), audio.sampleRate)
      const data = buf.getChannelData(0)
      for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1
      const src = audio.createBufferSource()
      src.buffer = buf
      src.connect(gain)
      src.start(now)
      return
    }
    const freq = o.freq ?? 440
    const osc = audio.createOscillator()
    osc.type = o.type ?? 'sine'
    osc.frequency.setValueAtTime(freq, now)
    osc.frequency.exponentialRampToValueAtTime(Math.max(30, freq * 0.5), now + o.dur)
    osc.connect(gain)
    osc.start(now)
    osc.stop(now + o.dur)
  }

  function sound(s: Shot) {
    if (!soundOn) return
    if (!s.hit) {
      tone({ freq: 900, dur: 0.12, gain: 0.06 })
      return
    }
    tone({ noise: true, dur: 0.16, gain: 0.12 })
    tone({ freq: s.critical ? 320 : 180, dur: 0.22, type: 'square', gain: 0.08 })
    if (s.critical) setTimeout(() => tone({ freq: 520, dur: 0.25, type: 'triangle', gain: 0.08 }), 90)
  }

  function weather(g: CanvasRenderingContext2D, now: number) {
    const s = table.scene
    const a = s?.atmosphere
    if (!s || !a || a.weather === 'clear' || a.intensity <= 0) return
    const fog = !table.me?.isMaster && s.lighting.fog
    const revealed = fog ? table.vision.revealed : null
    if (fog && !revealed?.length) return
    const { w, h } = sceneSize(s)
    g.save()
    g.beginPath()
    if (revealed) {
      const size = s.grid.size
      for (const [col, row] of revealed) g.rect(col * size, row * size, size, size)
    } else {
      g.rect(0, 0, w, h)
    }
    g.clip()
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

  function strikes(g: CanvasRenderingContext2D, now: number) {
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
        const tx = s.from.x + (s.to.x - s.from.x) * Math.max(0, ease - 0.18)
        const ty = s.from.y + (s.to.y - s.from.y) * Math.max(0, ease - 0.18)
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

  let last = 0
  let raf = requestAnimationFrame(function frame(now) {
    raf = requestAnimationFrame(frame)
    // Осадкам хватает ~25 кадров в секунду; удар рисуется каждый кадр.
    if (!shots.length && now - last < 38) return
    last = now
    const g = canvas?.getContext('2d')
    if (!canvas || !g) return
    const k = window.devicePixelRatio || 1
    const w = Math.round(canvas.clientWidth * k)
    const h = Math.round(canvas.clientHeight * k)
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
    }
    g.setTransform(1, 0, 0, 1, 0, 0)
    g.clearRect(0, 0, w, h)
    const v = view()
    if (!v) return
    g.setTransform(v.scale * k, 0, 0, v.scale * k, v.x * k, v.y * k)
    weather(g, now)
    strikes(g, now)
  })

  onDestroy(() => {
    cancelAnimationFrame(raf)
    void audio?.close()
  })
</script>

<canvas class="fx" bind:this={canvas} aria-hidden="true"></canvas>

<style>
  .fx { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: 5; }
</style>
