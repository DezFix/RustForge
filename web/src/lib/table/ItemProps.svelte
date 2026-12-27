<!-- Свойства объекта или заметки мастера. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Wall } from '../protocol/Wall'
  import type { Note } from '../protocol/Note'
  import type { SceneObject } from '../protocol/SceneObject'
  import type { MasterActions } from './actions'
  import type { Snippet } from 'svelte'

  let {
    walls = [],
    objects = [],
    object,
    note,
    actions,
    onClose,
    trap,
  }: {
    walls?: Wall[]; objects?: SceneObject[]; object?: SceneObject; note?: Note; actions: MasterActions; onClose?: () => void
    /** Правила ловушки от игровой системы (под переключателем «Взвести»). */
    trap?: Snippet<[Note]>
  } = $props()

  let title = $state('')
  let text = $state('')
  $effect(() => {
    title = note?.title ?? ''
    text = note?.text ?? ''
  })

  const doors = $derived(walls.filter((wall) => wall.door))
  const targetDoor = $derived(doors.find((wall) => note?.mechanism?.kind === 'lever' && wall.id === note.mechanism.door))

  function num(e: Event) {
    return Math.round(Number((e.currentTarget as HTMLInputElement).value))
  }

  /** На передний (1) или задний (−1) план среди объектов сцены. */
  function reorder(side: 1 | -1) {
    if (!object) return
    const rest = objects.filter((o) => o.id !== object.id).map((o) => (o.order ?? 0) * side)
    actions.updateObject(object, { order: side * (Math.max(0, ...rest) + 1) })
  }

  function scale(k: number) {
    if (object) actions.updateObject(object, { w: Math.max(4, Math.round(object.w * k)), h: Math.max(4, Math.round(object.h * k)) })
  }
</script>

{#if object}
  <div class="head"><Icon name="map" size={16} /><span class="serif">Объект</span><span class="sp"></span>
    {#if onClose}<button class="b ghost sq" title="Закрыть" aria-label="Закрыть" onclick={onClose}><Icon name="close" size={16} /></button>{/if}</div>
  <div class="two">
    <label><span class="lab">X</span><input class="f" type="number" value={object.x} onchange={(e) => actions.updateObject(object, { x: num(e) })} /></label>
    <label><span class="lab">Y</span><input class="f" type="number" value={object.y} onchange={(e) => actions.updateObject(object, { y: num(e) })} /></label>
    <label><span class="lab">Ширина</span><input class="f" type="number" min="4" value={object.w} onchange={(e) => actions.updateObject(object, { w: Math.max(4, num(e)) })} /></label>
    <label><span class="lab">Высота</span><input class="f" type="number" min="4" value={object.h} onchange={(e) => actions.updateObject(object, { h: Math.max(4, num(e)) })} /></label>
  </div>
  <div class="two">
    <label><span class="lab">Поворот, °</span><input class="f" type="number" min="0" max="359" step="15" value={object.rotation ?? 0} onchange={(e) => actions.updateObject(object, { rotation: ((num(e) % 360) + 360) % 360 })} /></label>
    <p class="muted small tip">На карте: квадраты меняют размер, кружок поворачивает. С Shift — без пропорций и шага.</p>
  </div>
  <button class="b wide gap" class:on={object.hidden} onclick={() => actions.updateObject(object, { hidden: !object.hidden })}>
    <Icon name={object.hidden ? 'eyeoff' : 'eye'} size={16} />{object.hidden ? 'Скрыт от игроков' : 'Виден игрокам'}
  </button>
  <button class="b wide gap" class:on={object.roof} onclick={() => actions.updateObject(object, { roof: !object.roof })}
    title="Рисуется над токенами и исчезает для игрока, когда его герой внутри">
    <Icon name="up" size={16} />{object.roof ? 'Крыша: над токенами' : 'Сделать крышей или кроной'}
  </button>
  <div class="row gap">
    <button class="b grow" onclick={() => reorder(1)} title="Нарисовать поверх остальных объектов">Вперёд</button>
    <button class="b grow" onclick={() => reorder(-1)} title="Нарисовать под остальными объектами">Назад</button>
  </div>
  <div class="row">
    <button class="b grow" onclick={() => scale(0.8)} title="Уменьшить"><Icon name="minus" size={15} /></button>
    <button class="b grow" onclick={() => scale(1.25)} title="Увеличить"><Icon name="plus" size={15} /></button>
    <button class="b ember" onclick={() => { actions.deleteObject(object); onClose?.() }} title="Удалить (Ctrl+Z — вернуть)"><Icon name="trash" size={15} /></button>
  </div>
{:else if note}
  <div class="head"><span class="pin"></span><span class="serif">Заметка мастера</span><span class="sp"></span>
    {#if onClose}<button class="b ghost sq" title="Закрыть" aria-label="Закрыть" onclick={onClose}><Icon name="close" size={16} /></button>{/if}</div>
  <p class="muted small">Игроки её не видят.</p>
  <label class="fld"><span class="lab">Механизм</span>
    <select class="f" value={note.mechanism?.kind ?? ''} onchange={(e) => {
      if (note) actions.updateNote(note, { mechanism: e.currentTarget.value === 'lever'
        ? { kind: 'lever', door: doors[0]?.id ?? '' }
        : e.currentTarget.value === 'trap' ? { kind: 'trap', armed: true } : undefined })
    }}>
      <option value="">Обычная заметка</option><option value="lever">Рычаг двери</option><option value="trap">Скрытая ловушка</option>
    </select>
  </label>
  {#if note.mechanism?.kind === 'lever'}
    <label class="fld"><span class="lab">Связанная дверь</span>
      <select class="f" value={targetDoor?.id ?? ''} onchange={(e) => note && actions.updateNote(note, { mechanism: { kind: 'lever', door: e.currentTarget.value } })}>
        <option value="">Выберите дверь</option>
        {#each doors as wall, i (wall.id)}<option value={wall.id}>Дверь {i + 1} · {Math.round(wall.x1)}, {Math.round(wall.y1)}</option>{/each}
      </select>
    </label>
    <button class="b wide" disabled={!targetDoor?.door} onclick={() => {
      if (targetDoor?.door) actions.updateWall(targetDoor, { door: { ...targetDoor.door, open: !targetDoor.door.open } }, 'Потянуть рычаг')
    }}>{targetDoor?.door?.open ? 'Закрыть дверь рычагом' : 'Открыть дверь рычагом'}</button>
  {:else if note.mechanism?.kind === 'trap'}
    <p>{note.mechanism.armed ? 'Ловушка взведена' : 'Ловушка разоружена'}{note.mechanism.found ? ' · найдена, игроки видят метку' : ' · игроки её не видят'}</p>
    {#if note.mechanism.found}
      <button class="b ghost wide" onclick={() => {
        if (note?.mechanism?.kind === 'trap') actions.updateNote(note, { mechanism: { kind: 'trap', armed: note.mechanism.armed } })
      }}>Снова спрятать от игроков</button>
    {/if}
    <button class="b wide" onclick={() => {
      if (note?.mechanism?.kind === 'trap') actions.updateNote(note, { mechanism: { kind: 'trap', armed: !note.mechanism.armed, found: note.mechanism.found } })
    }}>{note.mechanism.armed ? 'Разоружить' : 'Взвести'}</button>
    {@render trap?.(note)}
  {/if}
  <label class="fld"><span class="lab">Заголовок</span>
    <input class="f" bind:value={title} maxlength="60" onblur={() => title !== note.title && actions.updateNote(note, { title })} /></label>
  <label class="fld"><span class="lab">Текст</span>
    <textarea class="f area" bind:value={text} maxlength="4000" onblur={() => text !== note.text && actions.updateNote(note, { text })}></textarea></label>
  <button class="b ember wide" onclick={() => { actions.deleteNote(note); onClose?.() }}><Icon name="trash" size={15} />Удалить заметку</button>
{/if}

<style>
  .head { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; color: var(--accent); }
  .head .serif { font-size: 17px; letter-spacing: .06em; }
  .sp { flex: 1; }
  .pin { width: 14px; height: 14px; border-radius: 50%; background: #1f1a2c; box-shadow: 0 0 0 2px #9b7fe0; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-bottom: 10px; }
  .row { display: flex; gap: 8px; }
  .grow { flex: 1; }
  .fld { display: block; margin-bottom: 10px; }
  .area { height: 120px; padding: 8px 10px; resize: vertical; line-height: 1.4; }
  .wide { width: 100%; }
  .gap { margin-bottom: 8px; }
  .tip { align-self: end; margin: 0; }
  p { margin: 0 0 8px; }
</style>
