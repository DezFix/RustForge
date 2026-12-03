import type { Audience } from '../protocol/Audience'

/** Выбор адресата в интерфейсе (летопись и лоток кубов делят один выбор). */
export interface AudienceChoice {
  mode: 'public' | 'master' | 'whisper'
  to: string
}

export function toAudience(c: AudienceChoice): Audience {
  if (c.mode === 'master') return { kind: 'master' }
  if (c.mode === 'whisper' && c.to) return { kind: 'whisper', to: [c.to] }
  return { kind: 'public' }
}

/** Разбор «/r 2d20kh1+5 # Атака» → формула и подпись; иначе null. */
export function parseRollCommand(text: string): { formula: string; label: string | null } | null {
  const m = /^\/(?:r|roll|к|бросок)\s+(.+)$/i.exec(text.trim())
  if (!m) return null
  const [formula, ...rest] = m[1].split('#')
  const label = rest.join('#').trim()
  return { formula: formula.trim(), label: label || null }
}
