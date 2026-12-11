// «Галерея»: мастер выбирает картинку, всем показывается полноэкранный просмотр.
// Клиентская часть живёт в изолированном iframe и не имеет доступа к странице стола.
const box = document.createElement('div')
box.style.cssText = 'position:fixed;inset:0;display:none;place-items:center;background:rgba(0,0,0,.82);padding:3vh 3vw;box-sizing:border-box'
const img = document.createElement('img')
img.style.cssText = 'max-width:100%;max-height:88vh;object-fit:contain;border:1px solid #8a6a38;box-shadow:0 12px 50px #000c;background:#111'
const title = document.createElement('div')
title.style.cssText = 'position:absolute;left:0;right:0;top:12px;text-align:center;color:#eadcc4;font:600 16px serif;text-shadow:0 2px 4px #000'
box.append(title, img)
document.body.append(box)

function downscale(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = reject
    reader.onload = () => {
      const source = new Image()
      source.onerror = reject
      source.onload = () => {
        const scale = Math.min(1, 1600 / Math.max(source.naturalWidth, source.naturalHeight))
        const canvas = document.createElement('canvas')
        canvas.width = Math.max(1, Math.round(source.naturalWidth * scale))
        canvas.height = Math.max(1, Math.round(source.naturalHeight * scale))
        const ctx = canvas.getContext('2d')
        ctx.fillStyle = '#111'
        ctx.fillRect(0, 0, canvas.width, canvas.height)
        ctx.drawImage(source, 0, 0, canvas.width, canvas.height)
        resolve(canvas.toDataURL('image/webp', 0.9))
      }
      source.src = String(reader.result)
    }
    reader.readAsDataURL(file)
  })
}

async function pick() {
  if (!rf.isMaster || !rf.pickImage) return
  const file = await rf.pickImage()
  if (!file) return
  try {
    const image = await downscale(file)
    rf.send('show', { image, title: file.name || 'Картинка' })
  } catch {
    rf.send('hide')
  }
}

rf.on('event', (event) => {
  if (!event) return
  if (event.kind === 'pick') {
    void pick()
    return
  }
  if (event.kind === 'hide') {
    box.style.display = 'none'
    img.removeAttribute('src')
    return
  }
  if (event.kind === 'show' && typeof event.image === 'string') {
    img.src = event.image
    title.textContent = event.title || ''
    box.style.display = 'grid'
  }
})
