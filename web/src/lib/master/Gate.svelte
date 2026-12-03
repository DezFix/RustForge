<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import type { GateStatus } from '../protocol/GateStatus'
  import type { PlayerInfo } from '../protocol/PlayerInfo'
  import { gateClose, gateOpen, gateStatus, onPlayers, qrSvg } from './api'

  const RUNES = 'ᚠᚢᚦᚨᚱᚲᚷᚹᚺᚾᛁᛃᛇᛈᛉᛊᛏᛒᛖᛗᛚᛜᛞᛟᚠᚢᚦᚨᚱᚲᚷᚹᚺᚾᛁᛃᛇᛈᛉᛊᛏᛒᛖᛗᛚᛜ'
  const COLORS = ['#2f6a3e', '#2c4f8a', '#6a3a8a', '#8a6a1f', '#7a2a1f', '#1f4a55', '#5a4a1f']

  let {
    onPlay,
    running = $bindable(false),
    count = $bindable(0),
  }: { onPlay?: () => void; running?: boolean; count?: number } = $props()

  let status = $state<GateStatus | null>(null)
  let players = $state<PlayerInfo[]>([])
  let port = $state(7777)
  let password = $state('')
  let iface = $state('')
  let qr = $state('')
  let busy = $state(false)
  let error = $state('')
  let copied = $state(false)

  $effect(() => {
    running = status?.running ?? false
    count = players.length
  })
  const url = $derived(iface ? `http://${iface}:${status?.port ?? port}` : '')

  function apply(s: GateStatus) {
    status = s
    players = s.players
    port = s.port
    password = s.password
    if (!s.interfaces.some((i) => i.ip === iface)) iface = s.interfaces[0]?.ip ?? ''
  }

  onMount(() => {
    gateStatus().then(apply)
    const off = onPlayers((p) => (players = p))
    return () => void off.then((f) => f())
  })

  $effect(() => {
    if (running && url) qrSvg(url).then((svg) => (qr = svg))
    else qr = ''
  })

  async function toggle() {
    busy = true
    error = ''
    try {
      apply(running ? await gateClose() : await gateOpen(port, password.trim()))
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
    }
  }

  async function copy() {
    await navigator.clipboard.writeText(url)
    copied = true
    setTimeout(() => (copied = false), 1500)
  }

  const color = (id: string) => COLORS[[...id].reduce((a, c) => a + c.charCodeAt(0), 0) % COLORS.length]
</script>

<aside class="pnl r gate">
  <div class="ph">Врата</div>
  <div class="body">
    <div class="center">
      {#if running}
        <span class="tag ok">● открыты · порт {status?.port}</span>
      {:else}
        <span class="tag">закрыты</span>
      {/if}
    </div>

    <div class="portal" class:open={running}>
      <svg class="ring" viewBox="0 0 270 270" aria-hidden="true">
        <defs><path id="runepath" d="M135 135 m-118 0 a118 118 0 1 1 236 0 a118 118 0 1 1 -236 0" /></defs>
        <circle cx="135" cy="135" r="132" fill="none" stroke="var(--brass-lo)" stroke-width="1.5" />
        <circle cx="135" cy="135" r="104" fill="none" stroke="var(--brass-lo)" stroke-width="1.5" />
        <circle cx="135" cy="135" r="128" fill="none" stroke="var(--brass)" stroke-width=".8" stroke-dasharray="1 7" />
        <text font-size="15" fill="#c99a45" letter-spacing="5.4" font-family="Segoe UI Historic, Segoe UI Symbol, serif">
          <textPath href="#runepath">{RUNES}</textPath>
        </text>
        <g fill="var(--brass-hi)">
          <path d="M135 0l5 8-5 8-5-8z" /><path d="M135 254l5 8-5 8-5-8z" />
          <path d="M0 135l8-5 8 5-8 5z" /><path d="M254 135l8-5 8 5-8 5z" />
        </g>
      </svg>
      <div class="qr">
        {#if qr}{@html qr}{:else}<Icon name="door" size={46} />{/if}
      </div>
    </div>

    {#if running}
      <button class="plaque" onclick={copy} title="Скопировать ссылку">
        <span>{url || 'нет сети'}</span>
        <Icon name={copied ? 'check' : 'copy'} size={15} />
      </button>
    {/if}

    <div class="row">
      <label class="fld grow">
        <span class="lab">Сеть</span>
        <select class="f" bind:value={iface} disabled={!status?.interfaces.length}>
          {#each status?.interfaces ?? [] as i (i.ip)}
            <option value={i.ip}>{i.name} · {i.ip}</option>
          {:else}
            <option value="">нет подключения к сети</option>
          {/each}
        </select>
      </label>
      <label class="fld port">
        <span class="lab">Порт</span>
        <input class="f" type="number" min="1024" max="65535" bind:value={port} disabled={running} />
      </label>
    </div>
    <label class="fld">
      <span class="lab">Слово-пропуск</span>
      <input class="f" bind:value={password} disabled={running} placeholder="без пароля" />
    </label>

    {#if error}<p class="err">{error}</p>{/if}

    <div class="ph left seats-h">За столом · {players.length}</div>
    <div class="seats">
      {#each players as p (p.id)}
        <div class="seat">
          <span class="candle"></span>
          <span class="med sm" style="--c:{color(p.id)}">{p.name.charAt(0).toUpperCase()}</span>
          <div class="who">
            <b>{p.name}</b>
            <div class="muted small">{p.client}{p.pingMs != null ? ` · ${p.pingMs} мс` : ''}</div>
          </div>
        </div>
      {:else}
        <p class="empty">
          {running ? 'Пока никого. Дайте игрокам ссылку или QR-код.' : 'Откройте врата, чтобы игроки могли войти.'}
        </p>
      {/each}
    </div>

    <div class="btns">
      {#if onPlay}
        <button class="b big {running ? 'gold' : ''} grow" onclick={onPlay}><Icon name="play" size={16} />К столу</button>
      {/if}
      <button class="b big {running ? 'ember' : 'gold'} {onPlay ? '' : 'grow'}" onclick={toggle} disabled={busy}>
        <Icon name={running ? 'stop' : 'door'} size={16} />
        {running ? 'Закрыть' : 'Открыть врата'}
      </button>
    </div>
  </div>
</aside>

<style>
  .gate { width: 340px; flex: none; }
  .body { display: flex; flex-direction: column; flex: 1; min-height: 0; padding: 0 16px 16px; }
  .center { text-align: center; }
  .portal { position: relative; width: 250px; height: 250px; margin: 6px auto 4px; opacity: .55; transition: opacity .4s; }
  .portal.open { opacity: 1; }
  .ring { position: absolute; inset: 0; width: 100%; height: 100%; }
  .portal.open .ring { animation: spin 80s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .qr {
    position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%); width: 140px; height: 140px;
    display: grid; place-items: center; border-radius: 6px; color: var(--brass-lo);
    background: #120d09; box-shadow: 0 0 0 2px #000, 0 0 0 4px var(--brass-lo);
  }
  .portal.open .qr { background: #f3e7cd; padding: 8px; box-shadow: 0 0 0 2px #000, 0 0 0 4px var(--brass), 0 0 40px rgba(240, 180, 80, .35); }
  .qr :global(svg) { width: 100%; height: 100%; display: block; }

  .plaque {
    display: flex; align-items: center; justify-content: center; gap: 8px; width: 100%; padding: 9px 12px; margin: 6px 0 12px;
    border-radius: 3px; background: linear-gradient(#0f0b08, #0a0806); border: 1px solid var(--brass-lo); cursor: pointer;
    font-family: var(--mono); font-size: 15px; color: var(--brass-hi); box-shadow: inset 0 1px 6px #000;
  }
  .plaque:hover { border-color: var(--brass); }
  .plaque :global(.icon) { color: var(--muted); }

  .row { display: flex; gap: 10px; }
  .fld { display: block; margin-bottom: 11px; }
  .grow { flex: 1; min-width: 0; }
  .port { width: 92px; }
  .err { color: #f0a8a0; font-size: 12.5px; margin: 0 0 8px; }

  .seats-h { padding: 6px 0 4px; }
  .seats { flex: 1; min-height: 60px; overflow: auto; }
  .seat { display: flex; align-items: center; gap: 12px; padding: 8px 6px; border-bottom: 1px solid rgba(59, 45, 32, .6); }
  .who { flex: 1; min-width: 0; }
  .who b { font-family: var(--serif); font-weight: normal; font-size: 16px; }
  .empty { font-family: var(--serif); font-style: italic; color: var(--muted); text-align: center; margin: 18px 8px; }
  .btns { display: flex; gap: 8px; margin-top: 12px; }
  .big { height: 42px; font-size: 16px; }
</style>
