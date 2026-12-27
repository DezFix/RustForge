<!-- Итоги сессии: черновик собран из событий с её начала, мастер правит и
     публикует статьёй журнала. Скрытые броски и заметки сюда не попадают. -->
<script lang="ts">
  import { locale } from '../i18n/lang'
  import { untrack } from 'svelte'
  import type { TableLink, TableState } from '../table/state.svelte'

  let { table, link }: { table: TableState; link: TableLink } = $props()

  untrack(() => link.send({ type: 'recapOpen' }))
  const recap = $derived(table.recap)
  let text = $state('')
  $effect(() => {
    if (recap) text = recap.text
  })

  /** Время для поля «дата и время» — по часам этого компьютера. */
  function local(ms: number) {
    const d = new Date(ms)
    return new Date(ms - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16)
  }
  const day = (ms: number) => new Date(ms).toLocaleString(locale, { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })
  const setup = (number: number, since: number) => {
    if (Number.isFinite(number) && number >= 1 && Number.isFinite(since)) link.send({ type: 'recapSetup', number: Math.trunc(number), since })
  }
</script>

{#if recap}
  <div class="rc">
    <div class="row">
      <label>Сессия <input class="f n" type="number" min="1" max="9999" value={recap.number} onchange={(e) => setup(e.currentTarget.valueAsNumber, recap.since)} /></label>
      <label>началась <input class="f" type="datetime-local" value={local(recap.since)} onchange={(e) => setup(recap.number, new Date(e.currentTarget.value).getTime())} /></label>
      <span class="sp"></span>
      <span class="tag" class:ok={recap.article}>{recap.article ? 'опубликовано' : 'черновик'}</span>
    </div>
    {#if recap.unpublished}
      <div class="say">Прошлая сессия ({day(recap.unpublished)}) осталась без итогов.
        <button class="b sm" onclick={() => setup(recap.number, recap.unpublished!)}>Собрать с её начала</button></div>
    {/if}
    <textarea class="f" bind:value={text} maxlength="20000" aria-label="Итоги" placeholder="С начала сессии записей ещё нет: бои, опыт, добыча, уровни и задания появятся здесь сами."
      onchange={() => link.send({ type: 'recapText', text })}></textarea>
    <div class="row">
      <button class="b primary grow" disabled={!text.trim()} onclick={() => { link.send({ type: 'recapPublish', text }); table.flash(`Итоги сессии ${recap.number} — в журнале, раздел «Сюжет».`) }}>{recap.article ? 'Обновить в журнале' : 'Опубликовать в журнал'}</button>
      <button class="b" onclick={() => link.send({ type: 'recapFresh' })} title={recap.edited ? 'Ваши правки заменятся свежей сводкой' : ''}>Собрать заново</button>
    </div>
  </div>
{:else}<p class="wait">Собираем записи…</p>{/if}

<style>
  .rc { display: flex; flex-direction: column; gap: 8px; padding: 10px; height: 100%; box-sizing: border-box; }
  .row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  label { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; color: var(--muted); }
  .n { width: 62px; text-align: center; }
  .sp, .grow { flex: 1; }
  textarea { flex: 1; min-height: 140px; height: auto; padding: 8px; resize: none; line-height: 1.5; }
  .say { padding: 7px 10px; border-left: 2px solid var(--brass); background: #0005; font-size: 13px; }
  .wait { text-align: center; color: var(--dim); margin-top: 30px; }
</style>
