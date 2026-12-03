<!-- Кадрирование своей картинки в круг медальона: тянуть — сдвиг, колесо или ползунок — масштаб.
     Результат — круглая PNG 256×256. -->
<script lang="ts">
  let { file, onDone, onCancel }: { file: File; onDone: (b: Blob) => void; onCancel: () => void } = $props()

  const VIEW = 260
  const OUT = 256
  let img = $state<HTMLImageElement | null>(null)
  let url = $state('')
  let zoom = $state(1)
  let x = $state(0)
  let y = $state(0)
  let minZoom = $state(1)
  let drag: { px: number; py: number; x: number; y: number } | null = null

  $effect(() => {
    const u = URL.createObjectURL(file)
    url = u
    const im = new Image()
    im.onload = () => {
      img = im
      // Картинка целиком закрывает круг.
      minZoom = VIEW / Math.min(im.width, im.height)
      zoom = minZoom
      x = (VIEW - im.width * zoom) / 2
      y = (VIEW - im.height * zoom) / 2
    }
    im.src = u
    return () => URL.revokeObjectURL(u)
  })

  function clamp() {
    if (!img) return
    const w = img.width * zoom
    const h = img.height * zoom
    x = Math.min(0, Math.max(VIEW - w, x))
    y = Math.min(0, Math.max(VIEW - h, y))
  }

  function setZoom(z: number, cx = VIEW / 2, cy = VIEW / 2) {
    const nz = Math.max(minZoom, Math.min(minZoom * 6, z))
    x = cx - ((cx - x) * nz) / zoom
    y = cy - ((cy - y) * nz) / zoom
    zoom = nz
    clamp()
  }

  function down(e: PointerEvent) {
    drag = { px: e.clientX, py: e.clientY, x, y }
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
  }
  function move(e: PointerEvent) {
    if (!drag) return
    x = drag.x + e.clientX - drag.px
    y = drag.y + e.clientY - drag.py
    clamp()
  }
  function wheel(e: WheelEvent) {
    e.preventDefault()
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    setZoom(zoom * (e.deltaY < 0 ? 1.1 : 0.9), e.clientX - r.left, e.clientY - r.top)
  }

  function done() {
    if (!img) return
    const canvas = document.createElement('canvas')
    canvas.width = OUT
    canvas.height = OUT
    const ctx = canvas.getContext('2d')!
    ctx.beginPath()
    ctx.arc(OUT / 2, OUT / 2, OUT / 2, 0, Math.PI * 2)
    ctx.clip()
    const k = OUT / VIEW
    ctx.drawImage(img, x * k, y * k, img.width * zoom * k, img.height * zoom * k)
    canvas.toBlob((b) => b && onDone(b), 'image/png')
  }
</script>

<div class="veil" role="dialog" aria-modal="true" aria-label="Кадрирование портрета">
  <div class="box">
    <div class="ph">Портрет в медальоне</div>
    <div class="view" style="width:{VIEW}px;height:{VIEW}px" onpointerdown={down} onpointermove={move} onpointerup={() => (drag = null)} onwheel={wheel} role="presentation">
      {#if img}<img src={url} alt="" draggable="false" style="left:{x}px;top:{y}px;width:{img.width * zoom}px;height:{img.height * zoom}px" />{/if}
      <div class="mask"></div>
    </div>
    <input type="range" min={minZoom} max={minZoom * 6} step="0.01" value={zoom} oninput={(e) => setZoom(Number((e.currentTarget as HTMLInputElement).value))} aria-label="Масштаб" />
    <p class="dim small">Тяните картинку, колесо — масштаб.</p>
    <div class="btns">
      <button class="b" onclick={onCancel}>Отмена</button>
      <button class="b gold" onclick={done} disabled={!img}>Готово</button>
    </div>
  </div>
</div>

<style>
  .veil { position: fixed; inset: 0; z-index: 50; background: rgba(0, 0, 0, .7); display: grid; place-items: center; }
  .box { background: var(--noise), linear-gradient(#251b14, #15100c); border: 1px solid var(--seam2); border-radius: 6px; padding: 10px 26px 20px; display: flex; flex-direction: column; align-items: center; gap: 10px; box-shadow: 0 20px 50px #000; }
  .view { position: relative; overflow: hidden; cursor: grab; touch-action: none; background: #000; border-radius: 4px; }
  .view img { position: absolute; max-width: none; user-select: none; }
  .mask { position: absolute; inset: 0; pointer-events: none; border-radius: 50%; box-shadow: 0 0 0 200px rgba(10, 7, 5, .72), inset 0 0 0 3px var(--brass); }
  input[type='range'] { width: 260px; accent-color: var(--brass); }
  .btns { display: flex; gap: 10px; }
</style>
