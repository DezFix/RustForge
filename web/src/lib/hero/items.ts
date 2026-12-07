import type { ItemTemplate } from '../protocol/dnd5e/ItemTemplate'
import type { TableLink, TableState } from '../table/state.svelte'

export function newItemTemplate(): ItemTemplate {
  return {
    kind: 'Чудесный предмет', rarity: 'необычный', attunement: false, maxCharges: 0,
    initialCharges: null, consumable: false, formula: null, effect: null, image: null,
    weightTenths: 0, cost: '', damage: null, armor: null,
  }
}

export async function uploadItemImage(file: File, link: TableLink, table: TableState) {
  const extensions: Record<string, string> = { 'image/png': 'png', 'image/jpeg': 'jpg', 'image/webp': 'webp' }
  const ext = extensions[file.type]
  if (!ext || file.size > 2 * 1024 * 1024) {
    table.flash('Выберите PNG, JPEG или WebP до 2 МБ.')
    return null
  }
  try {
    return await link.uploadImage(file, ext)
  } catch {
    table.flash('Не удалось загрузить картинку.')
    return null
  }
}

/** Миниатюра подбирает форму по виду, а цвет и отделку по id шаблона. */
export function drawItem(canvas: HTMLCanvasElement, seed: string, kind: string, name: string) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const key = `${seed}:${name}`
  let hash = 2166136261
  for (const c of key) hash = Math.imul(hash ^ (c.codePointAt(0) ?? 0), 16777619)
  const full = `${seed} ${kind} ${name}`.toLowerCase()
  const hue = Math.abs(hash) % 360
  const silver = `hsl(${hue} 44% 77%)`
  const jewel = `hsl(${hue} 55% 53%)`
  const background = ctx.createRadialGradient(38, 37, 4, 48, 48, 57)
  background.addColorStop(0, `hsl(${hue} 32% 29%)`)
  background.addColorStop(1, '#17110d')
  ctx.clearRect(0, 0, 96, 96)
  ctx.fillStyle = background
  ctx.fillRect(0, 0, 96, 96)

  for (let i = 0; i < 38; i++) {
    hash = Math.imul(hash ^ (hash >>> 16), 2246822519) + i + 19
    const x = (hash >>> 0) % 92 + 2
    const y = (hash >>> 12) % 92 + 2
    ctx.fillStyle = i % 4 ? '#fff1d023' : '#fff1d063'
    ctx.fillRect(x, y, i % 4 ? 1 : 2, 1)
  }
  ctx.strokeStyle = '#d2ac7154'
  ctx.lineWidth = 1
  ctx.strokeRect(5.5, 5.5, 85, 85)
  ctx.strokeRect(9.5, 9.5, 77, 77)
  ctx.shadowColor = '#000a'
  ctx.shadowBlur = 7
  ctx.shadowOffsetY = 4
  ctx.lineJoin = 'round'
  const shape = (points: [number, number][], fill: string) => {
    ctx.beginPath()
    for (const [i, [x, y]] of points.entries()) {
      if (i === 0) ctx.moveTo(x, y)
      else ctx.lineTo(x, y)
    }
    ctx.closePath()
    ctx.fillStyle = fill
    ctx.fill()
    ctx.strokeStyle = '#e9cf9d'
    ctx.lineWidth = 1.4
    ctx.stroke()
  }

  if (/зель|potion|масло|эликсир|бомб|bomb|флакон/.test(full)) {
    shape([[39,22],[57,22],[57,43],[69,58],[67,74],[59,79],[37,79],[29,74],[27,58],[39,43]], jewel)
    ctx.fillStyle = '#f0d998a6'
    ctx.fillRect(36, 20, 24, 7)
    ctx.fillStyle = '#fff5ccba'
    ctx.fillRect(34, 57, 4, 11)
  } else if (/свит|scroll|книг|book|tome|manual/.test(full)) {
    shape([[22,33],[37,26],[71,34],[74,64],[61,73],[27,65]], '#dbbc82')
    ctx.shadowBlur = 0
    ctx.strokeStyle = jewel
    ctx.lineWidth = 2
    for (let y = 41; y <= 60; y += 6) {
      ctx.beginPath(); ctx.moveTo(35, y); ctx.lineTo(61, y + 4); ctx.stroke()
    }
  } else if (/кольц|(?:^|[/-])ring-/.test(full)) {
    ctx.beginPath()
    ctx.ellipse(48, 54, 17, 23, 0.45, 0, Math.PI * 2)
    ctx.strokeStyle = '#dca660'
    ctx.lineWidth = 7
    ctx.stroke()
    shape([[47,20],[59,16],[69,25],[58,38],[46,32]], jewel)
  } else if (/арбалет|\bлук\b|crossbow|shortbow|longbow/.test(full)) {
    ctx.beginPath()
    ctx.moveTo(23, 26)
    ctx.quadraticCurveTo(68, 14, 73, 60)
    ctx.strokeStyle = silver
    ctx.lineWidth = 7
    ctx.stroke()
    ctx.beginPath()
    ctx.moveTo(23, 26)
    ctx.lineTo(73, 60)
    ctx.strokeStyle = '#f0dbb0'
    ctx.lineWidth = 1.4
    ctx.stroke()
    shape([[30,70],[59,34],[70,25],[63,39],[35,74]], jewel)
  } else if (/оруж|weapon|sword|dagger|меч|клинок|жезл|посох|wand|staff|rod/.test(full)) {
    const tip = 16 + hue % 10
    shape([[29,64],[64,tip],[78,18],[72,32],[36,70]], silver)
    shape([[23,59],[43,74],[38,79],[18,64]], jewel)
    shape([[28,68],[34,73],[25,84],[19,80]], '#92704d')
  } else if (/armor|доспех|shield|щит/.test(full)) {
    shape([[48,20],[70,29],[68,54],[60,68],[48,77],[36,68],[28,54],[26,29]], silver)
    shape([[48,32],[58,44],[48,63],[38,44]], jewel)
  } else if (/pack|рюкзак|сумк|кошел|bag|pouch/.test(full)) {
    shape([[29,33],[40,25],[56,25],[67,33],[71,72],[64,77],[32,77],[25,72]], jewel)
    shape([[30,35],[66,35],[64,52],[48,60],[32,52]], '#996742')
    shape([[44,48],[53,48],[53,56],[44,56]], silver)
  } else {
    const top = 23 + hue % 8
    shape([[48,top],[66,36],[73,58],[61,73],[35,73],[23,58],[30,36]], jewel)
    shape([[48,top],[57,37],[48,62],[37,41]], silver)
  }
}
