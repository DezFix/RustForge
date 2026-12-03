<!-- Свойства объекта или заметки мастера. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Note } from '../protocol/Note'
  import type { SceneObject } from '../protocol/SceneObject'
  import type { MasterActions } from './actions'

  let {
    object,
    note,
    actions,
    onClose,
  }: { object?: SceneObject; note?: Note; actions: MasterActions; onClose?: () => void } = $props()

  let title = $state('')
  let text = $state('')
  $effect(() => {
    title = note?.title ?? ''
    text = note?.text ?? ''
  })

  function num(e: Event) {
    return Math.round(Number((e.currentTarget as HTMLInputElement).value))
  }

  function scale(k: number) {
    if (object) actions.updateObject(object, { w: Math.max(4, Math.round(object.w * k)), h: Math.max(4, Math.round(object.h * k)) })
  }
</script>

{#if object}
  <div class="head"><Icon name="map" size={16} /><span class="serif">Объект</span><span class="sp"></span>
    {#if onClose}<button class="b ghost sq" onclick={onClose}><Icon name="close" size={16} /></button>{/if}</div>
  <div class="two">
    <label><span class="lab">X</span><input class="f" type="number" value={object.x} onchange={(e) => actions.updateObject(object, { x: num(e) })} /></label>
    <label><span class="lab">Y</span><input class="f" type="number" value={object.y} onchange={(e) => actions.updateObject(object, { y: num(e) })} /></label>
    <label><span class="lab">Ширина</span><input class="f" type="number" min="4" value={object.w} onchange={(e) => actions.updateObject(object, { w: Math.max(4, num(e)) })} /></label>
    <label><span class="lab">Высота</span><input class="f" type="number" min="4" value={object.h} onchange={(e) => actions.updateObject(object, { h: Math.max(4, num(e)) })} /></label>
  </div>
  <div class="row">
    <button class="b grow" onclick={() => scale(0.8)} title="Уменьшить"><Icon name="minus" size={15} /></button>
    <button class="b grow" onclick={() => scale(1.25)} title="Увеличить"><Icon name="plus" size={15} /></button>
    <button class="b ember" onclick={() => { actions.deleteObject(object); onClose?.() }} title="Удалить (Ctrl+Z — вернуть)"><Icon name="trash" size={15} /></button>
  </div>
{:else if note}
  <div class="head"><span class="pin"></span><span class="serif">Заметка мастера</span><span class="sp"></span>
    {#if onClose}<button class="b ghost sq" onclick={onClose}><Icon name="close" size={16} /></button>{/if}</div>
  <p class="muted small">Игроки её не видят.</p>
  <label class="fld"><span class="lab">Заголовок</span>
    <input class="f" bind:value={title} maxlength="60" onblur={() => title !== note.title && actions.updateNote(note, { title })} /></label>
  <label class="fld"><span class="lab">Текст</span>
    <textarea class="f area" bind:value={text} maxlength="4000" onblur={() => text !== note.text && actions.updateNote(note, { text })}></textarea></label>
  <button class="b ember wide" onclick={() => { actions.deleteNote(note); onClose?.() }}><Icon name="trash" size={15} />Удалить заметку</button>
{/if}

<style>
  .head { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; color: var(--accent); }
  .head .serif { font-size: 17px; font-variant: small-caps; letter-spacing: .06em; }
  .sp { flex: 1; }
  .pin { width: 14px; height: 14px; border-radius: 50%; background: #1f1a2c; box-shadow: 0 0 0 2px #9b7fe0; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-bottom: 10px; }
  .row { display: flex; gap: 8px; }
  .grow { flex: 1; }
  .fld { display: block; margin-bottom: 10px; }
  .area { height: 120px; padding: 8px 10px; resize: vertical; line-height: 1.4; }
  .wide { width: 100%; }
  p { margin: 0 0 8px; }
</style>
