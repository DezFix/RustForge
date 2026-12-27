<!-- Окна «Врата» и «Пригласить» (макет: tpl-gate, tpl-invite). -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import { gate } from './gate.svelte'

  let copied = $state(false)
  $effect(() => {
    void gate.url
    void gate.running
    gate.refreshQr()
  })

  async function copy() {
    await navigator.clipboard.writeText(gate.url)
    copied = true
    setTimeout(() => (copied = false), 1500)
  }
  const close = () => (gate.window = null)
  const net = $derived(gate.status?.interfaces.find((i) => i.ip === gate.iface))
  const netNote = $derived(
    !net || net.label.startsWith('Локальная сеть') || net.label.startsWith('Основная сеть')
      ? 'Игроки в той же сети (Wi‑Fi, роутер) открывают ссылку или наводят камеру телефона на код.'
      : net.label.startsWith('Служебный') || net.label.startsWith('Раздача')
        ? 'К этой сети игроки обычно не подключены: выберите основную сеть или Radmin VPN / ZeroTier / Hamachi.'
        : `Ссылка для сети ${net.label}: игроки должны быть подключены к той же сети ${net.label}.`,
  )
</script>

{#snippet qrBox()}
  <div class="qr" class:off={!gate.qr}>{#if gate.qr}{@html gate.qr}{:else}<Icon name="door" size={40} />{/if}</div>
{/snippet}

{#snippet linkBox()}
  <div class="lbl">Ссылка для игроков</div>
  <div class="linkbox">
    <input class="f mono" value={gate.running ? gate.url || 'нет сети' : 'врата закрыты'} readonly />
    <button class="b sm" onclick={copy} disabled={!gate.running || !gate.url}><Icon name={copied ? 'check' : 'copy'} size={13} />Копировать</button>
  </div>
{/snippet}

{#if gate.window === 'gate'}
  <Modal title="Врата" width={520} onClose={close}>
    <div class="state">
      <span class="dot" class:ok={gate.running}></span>
      <b>{gate.running ? 'Врата открыты — игроки могут войти' : 'Врата закрыты — игроки не могут войти'}</b>
      <button class="b sm {gate.running ? '' : 'primary'}" data-tour="gate-toggle" onclick={() => gate.toggle()} disabled={gate.busy}>
        {gate.running ? 'Закрыть вход' : 'Впустить игроков'}
      </button>
    </div>
    <p class="note">«Врата» — вход для игроков: пока они открыты, игроки заходят по ссылке ниже из браузера. Закрыть вход можно в любой момент, игра на этом ПК продолжится.</p>
    <div class="grid2">
      <label class="lbl">Сеть
        <select class="f" bind:value={gate.iface} disabled={!gate.status?.interfaces.length}>
          {#each gate.status?.interfaces ?? [] as i (i.ip)}
            <option value={i.ip}>{i.label} · {i.ip}{i.name && !i.label.includes(i.name) ? ` · адаптер «${i.name}»` : ''}</option>
          {:else}
            <option value="">нет подключения к сети</option>
          {/each}
        </select>
      </label>
      <label class="lbl">Порт<input class="f" type="number" min="1024" max="65535" bind:value={gate.port} disabled={gate.running} /></label>
    </div>
    <label class="lbl">Слово-пропуск<input class="f" bind:value={gate.password} disabled={gate.running} placeholder="без пароля" /></label>
    {#if gate.error}<p class="err">{gate.error}</p>{/if}
    <div class="row">
      {@render qrBox()}
      <div class="col">
        {@render linkBox()}
        <p class="note">{netNote}</p>
        <div class="lbl">В сети · {gate.players.length}</div>
        <div class="chips">
          {#each gate.players as p (p.id)}
            <span class="chip" title="{p.client}{p.pingMs != null ? ` · ${p.pingMs} мс` : ''}"><span class="online-dot"></span>{p.name}</span>
          {:else}
            <span class="note">{gate.running ? 'Пока никого.' : 'Нажмите «Впустить игроков», чтобы игроки могли войти.'}</span>
          {/each}
        </div>
      </div>
    </div>
  </Modal>
{:else if gate.window === 'invite'}
  <Modal title="Пригласить игроков" width={480} onClose={close}>
    <div class="row">
      {@render qrBox()}
      <div class="col">
        {@render linkBox()}
        {#if net}<div class="lbl">Сеть: <b class="pw">{net.label}</b></div>{/if}
        <div class="lbl">Слово-пропуск: <b class="pw">{gate.password || 'без пароля'}</b></div>
        <p class="note">Игрок открывает ссылку, называет имя и слово-пропуск, затем выбирает героя.</p>
        {#if !gate.running}
          <button class="b sm primary start" onclick={() => gate.toggle()} disabled={gate.busy}>Впустить игроков (открыть врата)</button>
        {/if}
        <button class="b sm start" onclick={() => (gate.window = 'gate')}>Настройки врат…</button>
      </div>
    </div>
  </Modal>
{/if}

<style>
  .state { display: flex; gap: 8px; align-items: center; }
  .state b { flex: 1; }
  .dot { width: 9px; height: 9px; border-radius: 50%; background: var(--dim); flex: none; }
  .dot.ok { background: var(--ok); box-shadow: 0 0 6px var(--ok); }
  .row { display: flex; gap: 10px; align-items: flex-start; }
  .col { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .qr { width: 132px; height: 132px; background: #fff; padding: 6px; border-radius: 4px; flex: none; }
  .qr.off { background: #0006; border: 1px dashed var(--line); display: grid; place-items: center; color: var(--dim); }
  .qr :global(svg) { width: 100%; height: 100%; display: block; }
  .linkbox { display: flex; gap: 4px; }
  .mono { font-family: var(--mono); font-size: 12.5px; }
  .pw { color: var(--text); }
  .start { align-self: flex-start; }
  .err { color: #f0a8a0; font-size: 12.5px; margin: 0; }
  .chip { cursor: default; }
</style>
