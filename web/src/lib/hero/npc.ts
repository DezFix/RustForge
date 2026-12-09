// НПЦ мастера — заготовка токена с неполным листом.
import type { Portrait } from '../protocol/Portrait'
import type { TemplateNpc } from '../protocol/TemplateNpc'

/** Портрет НПЦ: своя картинка, иначе иллюстрация существа из бестиария. */
export function npcPortrait(t: { img?: string | null; npc?: TemplateNpc }): Portrait | null {
  if (t.img) return { kind: 'upload', asset: t.img }
  if (t.npc?.stat) return { kind: 'art', article: `monster/${t.npc.stat}` }
  return null
}
