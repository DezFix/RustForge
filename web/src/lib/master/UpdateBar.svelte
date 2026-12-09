<!-- Новая версия приложения: при запуске полка миров спрашивает GitHub Releases.
     Перед установкой все миры сохраняются копией, потом приложение перезапускается. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import { backend } from './backend'

  interface UpdateInfo { version: string; current: string; notes: string | null }

  let update = $state<UpdateInfo | null>(null)
  let asking = $state(false)
  let installing = $state(false)
  let error = $state('')
  let hidden = $state(false)

  onMount(() => {
    backend.invoke<UpdateInfo | null>('update_check').then((u) => (update = u), () => {})
  })

  async function install() {
    installing = true
    error = ''
    try {
      await backend.invoke('update_install')
    } catch (e) {
      error = String(e)
      installing = false
    }
  }
</script>

{#if update && !hidden}
  <div class="upd" role="status">
    <Icon name="download" size={16} />
    <span>Вышла новая версия <b>{update.version}</b> (у вас {update.current}).</span>
    <span class="sp"></span>
    <button class="b sm primary" onclick={() => (asking = true)}>Обновить</button>
    <button class="b sm" onclick={() => (hidden = true)}>Позже</button>
  </div>
{/if}

{#if asking && update}
  <Modal title={`Обновление до ${update.version}`} onClose={() => !installing && (asking = false)}>
    {#if update.notes}<div class="notes">{update.notes}</div>{/if}
    <p>Перед установкой все миры сохранятся копией в папке данных приложения (<code>backups</code>). Игроки за столом отключатся, приложение перезапустится само.</p>
    {#if error}<p class="err">{error}</p>{/if}
    <div class="row">
      <span class="sp"></span>
      <button class="b" onclick={() => (asking = false)} disabled={installing}>Отмена</button>
      <button class="b primary" onclick={install} disabled={installing}>
        {installing ? 'Сохраняем миры и скачиваем…' : 'Сохранить миры и обновить'}
      </button>
    </div>
  </Modal>
{/if}

<style>
  .upd { display: flex; align-items: center; gap: 10px; padding: 6px 14px; background: #ff640022; border-bottom: 1px solid var(--accent); color: var(--text); font-size: 13px; flex: none; }
  .sp { flex: 1; }
  .notes { white-space: pre-wrap; max-height: 220px; overflow: auto; padding: 8px 10px; margin-bottom: 10px; border: 1px solid var(--line); border-radius: 4px; background: #0006; font-size: 13px; }
  .row { display: flex; gap: 8px; margin-top: 12px; }
  .err { color: var(--danger, #e06060); }
  code { font-size: 12px; }
</style>
