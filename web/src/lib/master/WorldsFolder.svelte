<!-- Папка миров: где лежит, сколько занимает, открыть в проводнике и сменить —
     вместе с мирами или без них. Макет: first-run.html, «Настройки». -->
<script lang="ts">
  import { locale } from '../i18n/lang'
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import {
    storageInfo, storageMove, storageOpen, storagePick, storageUsage, type StorageInfo, type StorageUsage,
  } from './worlds'

  let { onChanged }: { onChanged?: () => void } = $props()

  let info = $state<StorageInfo | null>(null)
  let usage = $state<StorageUsage | null>(null)
  let picked = $state<{ path: string; target: string } | null>(null)
  let busy = $state(false)
  let message = $state('')
  let error = $state('')

  async function load() {
    try {
      info = await storageInfo()
      usage = await storageUsage()
    } catch (e) {
      error = String(e)
    }
  }
  onMount(load)

  async function choose() {
    message = error = ''
    try {
      picked = await storagePick()
    } catch (e) {
      error = String(e)
    }
  }
  async function change(carry: boolean) {
    if (!picked) return
    busy = true
    error = ''
    try {
      message = await storageMove(picked.path, carry)
      picked = null
      onChanged?.()
    } catch (e) {
      error = String(e)
    }
    busy = false
    await load()
  }

  function bytes(n: number) {
    const units = ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ']
    let i = 0
    while (n >= 1024 && i < units.length - 1) {
      n /= 1024
      i++
    }
    return `${n.toLocaleString(locale, { maximumFractionDigits: n < 10 && i > 1 ? 1 : 0 })} ${units[i]}`
  }
</script>

<div class="it">
  <Icon name="folder" size={18} />
  <div class="m">
    {info?.worlds ?? '…'}
    <small>
      {#if usage}миров: {usage.worlds} · {bytes(usage.bytes)}{usage.free === null ? '' : ` · свободно ${bytes(usage.free)}`}
      {:else}считаем размер…{/if}
    </small>
  </div>
  <button class="b sm" onclick={() => storageOpen('worlds').catch((e) => (error = String(e)))} disabled={!info}>Открыть</button>
  <button class="b sm" onclick={choose} disabled={!info || busy}>Сменить…</button>
</div>
{#if picked}
  <div class="say">
    Новая папка: <b>{picked.target}</b>
    <div class="row">
      <button class="b sm primary" onclick={() => change(true)} disabled={busy}>Перенести миры</button>
      <button class="b sm" onclick={() => change(false)} disabled={busy}>Только сменить папку</button>
      <button class="b sm ghost" onclick={() => (picked = null)} disabled={busy}>Отмена</button>
    </div>
    <small class="note">{busy ? 'Копируем и проверяем миры… Не закрывайте приложение.' : 'При переносе старая папка удаляется после проверки каждой копии. Без переноса миры остаются на прежнем месте.'}</small>
  </div>
{/if}
{#if message}<p class="note" role="status">{message}</p>{/if}
{#if error}<p class="err" role="alert">{error}</p>{/if}

<style>
  .it { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border: 1px solid var(--line); border-radius: 6px; background: #0003; }
  .m { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  small { display: block; color: var(--dim); font-size: 12px; }
  .say { margin-top: 8px; padding: 8px 10px; border-left: 3px solid var(--accent); background: #ff640014; border-radius: 0 4px 4px 0; overflow-wrap: anywhere; }
  .row { display: flex; gap: 6px; margin: 8px 0 6px; flex-wrap: wrap; }
  .note { color: var(--muted); font-size: 12.5px; margin: 8px 0 0; }
  .err { color: var(--bad); margin: 8px 0 0; }
</style>
