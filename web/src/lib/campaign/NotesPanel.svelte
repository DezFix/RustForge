<!-- Заметки группы: пишет один, остальные видят кто. Прежние версии хранятся. -->
<script lang="ts">
  import { locale } from '../i18n/lang'
  import { onDestroy, untrack } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import type { TableLink, TableState } from '../table/state.svelte'

  let { table, link }: { table: TableState; link: TableLink } = $props()

  const notes = $derived(table.partyNotes)
  const mine = $derived(!!notes.writer && notes.writer.id === table.me?.id)
  let text = $state('')
  let history = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined

  /** Пишем и сами перо не отдавали. */
  let writing = false
  let leaving = false
  let regain = false
  /** Что уже досылали после обрыва: второй раз то же самое не шлём. */
  let resent: string | null = null

  // Пока пишем сами, свой текст главнее ответа сервера. Если связь моргнула,
  // досылаем набранное, а освободившееся перо сначала берём снова.
  $effect(() => {
    const { writer, text: saved } = notes
    if (mine) {
      if (leaving) return
      const typedNow = untrack(() => text)
      if (!writing) text = saved
      else if (regain || (!timer && saved !== typedNow && resent !== typedNow)) {
        resent = typedNow
        flush()
      }
      writing = true
      regain = false
    } else if (writing && !leaving && !writer) {
      regain = true
      link.send({ type: 'notesTake' })
    } else {
      writing = leaving = regain = false
      text = saved
    }
  })

  function flush() {
    const now = untrack(() => text)
    clearTimeout(timer)
    timer = undefined
    link.send({ type: 'notesSave', text: now })
  }
  function typed() {
    clearTimeout(timer)
    timer = setTimeout(flush, 800)
  }
  function release() {
    leaving = true
    if (timer) flush()
    link.send({ type: 'notesRelease' })
  }
  onDestroy(() => {
    if (mine) release()
  })

  const when = (at: number) => {
    const d = new Date(at)
    const time = d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
    return d.toDateString() === new Date().toDateString() ? time : `${d.toLocaleDateString(locale, { day: 'numeric', month: 'long' })}, ${time}`
  }
  function openHistory() {
    history = !history
    if (history) link.send({ type: 'notesHistory' })
  }
</script>

<div class="notes">
  <div class="bar">
    {#if notes.writer}<span class="tag ok">{mine ? 'пишете вы' : `пишет ${notes.writer.name}`}</span>{/if}
    <span class="sp"></span>
    {#if mine}<button class="b sm primary" onclick={release}>Готово</button>
    {:else}<button class="b sm" onclick={() => link.send({ type: 'notesTake' })}><Icon name="quill" size={13} />Писать</button>{/if}
  </div>
  <textarea class="f" bind:value={text} oninput={typed} readonly={!mine} maxlength="20000" aria-label="Заметки группы"
    placeholder={mine ? 'Имена, догадки, долги…' : 'Пока пусто. Нажмите «Писать»: заметки видят все.'}></textarea>
  <p class="last">
    {#if notes.at}Последняя правка: {notes.by}, {when(notes.at)} · <button class="a" onclick={openHistory}>{history ? 'скрыть версии' : 'прежние версии'}</button>{/if}
  </p>
  {#if history}
    <div class="old">
      {#each table.notesVersions.filter((v) => v.text !== notes.text) as v (v.id)}
        <details>
          <summary>{v.by}, {when(v.at)}</summary>
          <pre>{v.text || 'Пусто'}</pre>
          <button class="b sm" onclick={() => { link.send({ type: 'notesRestore', id: v.id }); history = false }}>Вернуть эту версию</button>
        </details>
      {:else}<p class="last">Других версий нет.</p>{/each}
    </div>
  {/if}
</div>

<style>
  .notes { display: flex; flex-direction: column; gap: 6px; height: 100%; min-height: 260px; }
  .bar { display: flex; align-items: center; gap: 8px; min-height: 26px; }
  .sp { flex: 1; }
  textarea { flex: 1; min-height: 180px; height: auto; padding: 8px; resize: none; line-height: 1.45; }
  .last { margin: 0; color: var(--dim); font-size: 12px; }
  .a { background: none; border: 0; padding: 0; color: var(--brass); font: inherit; cursor: pointer; text-decoration: underline; }
  .old { max-height: 45%; overflow: auto; border-top: 1px solid var(--line); }
  details { padding: 5px 2px; border-bottom: 1px solid var(--line); font-size: 13px; }
  summary { cursor: pointer; }
  pre { margin: 6px 0; white-space: pre-wrap; font: 12.5px/1.4 var(--sans); color: var(--muted); }
</style>
