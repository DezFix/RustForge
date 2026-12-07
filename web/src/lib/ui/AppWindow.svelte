<!-- Плавающее окно стола: заголовок тянется (мышь и касание), угол меняет размер,
     «—» сворачивает, щелчок по окну выводит его вперёд. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import type { Win, Windows } from './windows.svelte'

  let { win, wm, children, extra }: { win: Win; wm: Windows; children: Snippet; extra?: Snippet } = $props()

  let drag: { pointer: number; dx: number; dy: number } | null = null
  let size: { pointer: number; x: number; y: number; w: number; h: number } | null = null

  function downHeader(e: PointerEvent) {
    if ((e.target as HTMLElement).closest('button, input, select')) return
    wm.focus(win.id)
    drag = { pointer: e.pointerId, dx: e.clientX - win.x, dy: e.clientY - win.y }
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    e.preventDefault()
  }
  function moveHeader(e: PointerEvent) {
    if (drag && e.pointerId === drag.pointer) wm.move(win.id, e.clientX - drag.dx, e.clientY - drag.dy)
  }
  function upHeader(e: PointerEvent) {
    if (drag && e.pointerId === drag.pointer) {
      drag = null
      wm.remember(win.id)
    }
  }

  function downCorner(e: PointerEvent) {
    wm.focus(win.id)
    size = { pointer: e.pointerId, x: e.clientX, y: e.clientY, w: win.w, h: win.h }
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    e.preventDefault()
    e.stopPropagation()
  }
  function moveCorner(e: PointerEvent) {
    if (size && e.pointerId === size.pointer) wm.resize(win.id, size.w + e.clientX - size.x, size.h + e.clientY - size.y)
  }
  function upCorner(e: PointerEvent) {
    if (size && e.pointerId === size.pointer) {
      size = null
      wm.remember(win.id)
    }
  }
</script>

<div class="app" class:min={win.min} class:focus={wm.top === win.id} role="dialog" aria-label={win.title} tabindex="-1"
  style:left="{win.x}px" style:top="{win.y}px" style:width="{win.w}px" style:height={win.min ? 'auto' : `${win.h}px`} style:z-index={win.z}
  onpointerdown={() => wm.focus(win.id)}>
  <div class="hdr" onpointerdown={downHeader} onpointermove={moveHeader} onpointerup={upHeader} onpointercancel={upHeader}
    ondblclick={() => wm.toggleMin(win.id)} role="toolbar" tabindex="-1">
    <h2 title={win.title}>{win.title}</h2>
    {@render extra?.()}
    <button onclick={() => wm.toggleMin(win.id)} title={win.min ? 'Развернуть' : 'Свернуть'} aria-label={win.min ? 'Развернуть' : 'Свернуть'}>—</button>
    <button onclick={() => wm.close(win.id)} title="Закрыть" aria-label="Закрыть"><Icon name="close" size={14} />Закрыть</button>
  </div>
  {#if !win.min}
    <div class="body">{@render children()}</div>
    <div class="corner" onpointerdown={downCorner} onpointermove={moveCorner} onpointerup={upCorner} onpointercancel={upCorner}
      role="separator" aria-label="Изменить размер" tabindex="-1"></div>
  {/if}
</div>

<style>
  .app {
    position: fixed; min-width: 260px; display: flex; flex-direction: column; background: var(--panel-solid, #232120);
    border: 1px solid var(--line-hi, #7a6f68); border-radius: 6px; box-shadow: 0 6px 30px #000c; overflow: hidden; color: var(--text);
  }
  .app.focus { border-color: var(--brass, #c9aa71); }
  .hdr {
    display: flex; align-items: center; gap: 6px; padding: 4px 6px 4px 10px; background: #000a; border-bottom: 1px solid var(--line, #4a4542);
    cursor: move; user-select: none; touch-action: none; flex: none; min-height: 32px;
  }
  .hdr h2 { flex: 1; margin: 0; font: 600 14px var(--sans); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hdr :global(button) { background: none; border: 0; color: var(--muted); padding: 2px 4px; font-size: 12px; display: inline-flex; gap: 3px; align-items: center; cursor: pointer; }
  .hdr :global(button:hover) { color: #fff; }
  .body { flex: 1; overflow: auto; min-height: 0; }
  .corner { position: absolute; right: 0; bottom: 0; width: 18px; height: 18px; cursor: nwse-resize; touch-action: none;
    background: linear-gradient(135deg, transparent 50%, var(--line-hi, #7a6f68) 50%, transparent 58%, transparent 66%, var(--line-hi, #7a6f68) 66%, transparent 74%); }
</style>
