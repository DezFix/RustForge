<!-- Папка миров при запуске: миры прежних версий предлагается перенести из данных
     приложения в «Документы», недоступная папка — предупреждение. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import { storageInfo, storageKeep, storageMoveDefault, type StorageInfo } from './worlds'

  let { onSettings, onMoved }: { onSettings: () => void; onMoved: () => void } = $props()

  let info = $state<StorageInfo | null>(null)
  let done = $state('')
  let error = $state('')
  let busy = $state(false)
  let hidden = $state(false)

  // В отладке команды нет — нет и полосы.
  onMount(() => { storageInfo().then((s) => (info = s), () => {}) })

  async function move() {
    busy = true
    error = ''
    try {
      done = await storageMoveDefault()
      onMoved()
    } catch (e) {
      error = String(e)
    }
    busy = false
  }
  async function keep() {
    try {
      await storageKeep()
      hidden = true
    } catch (e) {
      error = String(e)
    }
  }
</script>

{#if info && !hidden && (info.offer || info.warning)}
  <div class="bar" class:warn={!!info.warning || !!error} role="status">
    <Icon name="folder" size={16} />
    {#if done}
      <span class="t">{done}</span>
      <button class="b sm" onclick={() => (hidden = true)}>Скрыть</button>
    {:else}
      <span class="t">
        {#if error}{error}
        {:else if busy}Копируем и проверяем миры…
        {:else if info.warning}{info.warning}
        {:else}Миры лежат в данных приложения. Перенести их в <b>{info.offer}</b>?{/if}
      </span>
      {#if info.offer}<button class="b sm primary" disabled={busy} onclick={move}>Перенести</button>{/if}
      <button class="b sm" disabled={busy} onclick={onSettings}>Другая папка…</button>
      {#if info.offer}<button class="b sm" disabled={busy} onclick={keep}>Оставить здесь</button>
      {:else}<button class="b sm" disabled={busy} onclick={() => (hidden = true)}>Скрыть</button>{/if}
    {/if}
  </div>
{/if}

<style>
  .bar { display: flex; align-items: center; gap: 10px; padding: 6px 14px; background: #ff640022; border-bottom: 1px solid var(--accent); color: var(--text); font-size: 13px; flex: none; }
  .bar.warn { border-color: var(--bad); }
  .t { flex: 1; min-width: 0; overflow-wrap: anywhere; }
</style>
