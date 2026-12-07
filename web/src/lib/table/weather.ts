import type { Graphics } from 'pixi.js'
import type { Atmosphere } from '../protocol/Atmosphere'

const LEAF_COLORS = [0xe2a24d, 0xbb5d30, 0xd5b46a, 0x954128]
const rand = (n: number) => Math.abs(Math.sin(n * 973.093) * 43117.381) % 1
const wrap = (n: number, mod: number) => ((n % mod) + mod) % mod

/** Движение в мировых координатах: масштабирование карты не сбрасывает частицы. */
export function paintWeather(g: Graphics, atmosphere: Atmosphere, w: number, h: number, now: number) {
  g.clear()
  const { weather, intensity } = atmosphere
  if (weather === 'clear' || intensity <= 0 || w <= 0 || h <= 0) return
  const strength = intensity / 100
  const t = now / 1000
  if (weather === 'fog') {
    for (let i = 1; i <= 15; i++) {
      const x = wrap(rand(i + 41) * w + t * (6 + rand(i + 60) * 10), w)
      const y = rand(i + 13) * h
      const rx = w * (0.11 + rand(i + 73) * 0.16)
      const ry = h * (0.025 + rand(i + 99) * 0.08)
      for (const size of [1, 0.83, 0.66, 0.49, 0.32]) {
        g.ellipse(x, y, rx * size, ry * size).fill({ color: 0xccd7e2, alpha: strength * 0.04 })
      }
    }
    return
  }
  const count = Math.round(22 + strength * (weather === 'rain' ? 420 : 170))
  for (let i = 1; i <= count; i++) {
    const z = 0.5 + rand(i + 463)
    const x = wrap(rand(i) * w + t * (weather === 'rain' ? -145 : 32) * z + Math.sin(t * z + i) * 18, w)
    const y = wrap(rand(i + 28) * h + t * (weather === 'rain' ? 530 : 66) * z, h)
    if (weather === 'rain') {
      g.moveTo(x, y).lineTo(x - 9 * z, y + 33 * z).stroke({ color: 0xb8dcf1, alpha: 0.24 + z * 0.17, width: 1.6 * z })
    } else if (weather === 'snow') {
      g.circle(x, y, 2.1 * z).fill({ color: 0xf4f8ff, alpha: 0.38 + z * 0.23 })
    } else {
      const tilt = Math.sin(t * z * 2 + i) * 8 * z
      g.poly([x, y, x + 5 * z + tilt, y - 7 * z, x + tilt, y - 13 * z, x - 4 * z, y - 5 * z], true)
        .fill({ color: LEAF_COLORS[i % LEAF_COLORS.length], alpha: 0.7 })
    }
  }
}
