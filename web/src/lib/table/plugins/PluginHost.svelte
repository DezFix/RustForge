<!-- Клиентские части плагинов: каждая — в своём iframe без доступа к странице
     (sandbox="allow-scripts", без same-origin, CSP без сети). Плагин получает
     только то, на что у него есть права, и только открытое: скрытые токены,
     шёпот и тайные броски в iframe не попадают. Ошибка плагина не трогает
     стол: мастеру — сообщение, после трёх ошибок клиентская часть выключается. -->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import type { PluginInfo } from '../../protocol/PluginInfo'
  import type { ChatEntry } from '../../protocol/ChatEntry'
  import { cellCenter } from '../grid'
  import { sceneSize } from '../board/atmosphere'
  import type { TableLink, TableState } from '../state.svelte'
  import { PRELUDE, srcdoc } from './bridge'

  let { table, link, view }: {
    table: TableState
    link: TableLink
    /** Камера доски; `null` — доски нет (карта мира). */
    view: () => { x: number; y: number; scale: number } | null
  } = $props()

  const MAX_ERRORS = 3

  interface Frame { plugin: PluginInfo; doc: string; el?: HTMLIFrameElement; errors: number; loaded: boolean }
  let frames = $state<Record<string, Frame>>({})
  /** Клиентские части, выключенные после ошибок (до перезагрузки страницы). */
  const stopped = new Set<string>()

  const running = $derived(table.plugins.filter((p) => p.client && p.enabled && !p.problem && !stopped.has(p.id)))

  // Загрузить скрипты включённых плагинов, убрать выключенные.
  $effect(() => {
    const want = new Set(running.map((p) => `${p.id}@${p.version}`))
    for (const key of Object.keys(frames)) if (!want.has(key)) delete frames[key]
    for (const p of running) {
      const key = `${p.id}@${p.version}`
      if (frames[key]) continue
      link.pluginFile(p.id, p.client!).then(
        (code) => { if (!frames[key]) frames[key] = { plugin: p, doc: srcdoc(PRELUDE, code), errors: 0, loaded: false } },
        (e) => table.flash(`Модуль «${p.title}» не загрузился: ${e}`),
      )
    }
  })

  const can = (p: PluginInfo, perm: PluginInfo['permissions'][number]) => p.permissions.includes(perm)

  function post(f: Frame, type: string, data: unknown) {
    // Реактивные прокси Svelte не клонируются postMessage — отправляем снимок.
    f.el?.contentWindow?.postMessage({ rf: type, data: $state.snapshot(data) }, '*')
  }

  function settingsOf(p: PluginInfo) {
    return Object.fromEntries(p.settings.map((s) => [s.key, table.setting(p.id, s.key, s.default)]))
  }

  // Что плагину можно знать о сцене и токенах (только открытое).
  const scene = $derived.by(() => {
    const s = table.scene
    if (!s) return null
    const { w, h } = sceneSize(s)
    const fog = !table.me?.isMaster && s.lighting.fog
    return {
      id: s.id, width: w, height: h, grid: s.grid, atmosphere: s.atmosphere ?? null,
      fog, revealed: fog ? table.vision.revealed : null,
    }
  })
  const tokens = $derived.by(() => {
    const s = table.scene
    if (!s) return []
    return table.tokens.filter((t) => !t.hidden).map((t) => {
      const c = cellCenter(s.grid, t.col, t.row, t.size)
      return { id: t.id, name: t.name, x: c.x, y: c.y, r: (t.size * s.grid.size) / 2 }
    })
  })

  function init(f: Frame) {
    f.loaded = true
    const p = f.plugin
    post(f, 'init', { id: p.id, settings: settingsOf(p), isMaster: !!table.me?.isMaster, permissions: p.permissions })
    if (can(p, 'board')) {
      post(f, 'scene', $state.snapshot(scene))
      post(f, 'tokens', $state.snapshot(tokens))
      lastView = ''
    }
  }

  $effect(() => {
    const s = $state.snapshot(scene)
    for (const f of Object.values(frames)) if (f.loaded && can(f.plugin, 'board')) post(f, 'scene', s)
  })
  $effect(() => {
    const t = $state.snapshot(tokens)
    for (const f of Object.values(frames)) if (f.loaded && can(f.plugin, 'board')) post(f, 'tokens', t)
  })
  $effect(() => {
    for (const f of Object.values(frames)) if (f.loaded) post(f, 'settings', settingsOf(f.plugin))
  })

  // Новые открытые записи летописи — плагинам с правом «чат».
  let seenChat = Infinity
  onMount(() => (seenChat = table.chat.at(-1)?.id ?? -1))
  $effect(() => {
    const fresh = table.chat.filter((e) => e.id > seenChat)
    if (!fresh.length) return
    seenChat = fresh.at(-1)!.id
    const open = fresh.filter((e: ChatEntry) => e.audience.kind === 'public' && e.body.kind !== 'secretRoll')
    for (const f of Object.values(frames)) {
      if (!f.loaded || !can(f.plugin, 'chat')) continue
      for (const e of open) post(f, 'chat', $state.snapshot(e))
    }
  })

  // События серверной части плагина.
  const onEvent = (plugin: string, event: unknown) => {
    for (const f of Object.values(frames)) if (f.loaded && f.plugin.id === plugin) post(f, 'event', event)
  }
  onMount(() => {
    table.pluginListeners.add(onEvent)
    return () => table.pluginListeners.delete(onEvent)
  })

  // Камера — каждый кадр, если сдвинулась.
  let lastView = ''
  let raf = requestAnimationFrame(function tick() {
    const v = view()
    const key = v ? `${v.x.toFixed(1)},${v.y.toFixed(1)},${v.scale.toFixed(4)}` : ''
    if (key !== lastView) {
      lastView = key
      for (const f of Object.values(frames)) if (f.loaded && can(f.plugin, 'board')) post(f, 'view', v)
    }
    raf = requestAnimationFrame(tick)
  })

  let audio: AudioContext | null = null
  function tone(o: { freq?: number; dur?: number; type?: string; gain?: number; noise?: boolean }) {
    audio ??= new AudioContext()
    if (audio.state === 'suspended') void audio.resume()
    const now = audio.currentTime
    const dur = Math.min(2, Math.max(0.02, Number(o.dur) || 0.15))
    const gain = audio.createGain()
    gain.gain.setValueAtTime(Math.min(0.5, Math.max(0, Number(o.gain) || 0.15)), now)
    gain.gain.exponentialRampToValueAtTime(0.0001, now + dur)
    gain.connect(audio.destination)
    if (o.noise) {
      const buf = audio.createBuffer(1, Math.ceil(audio.sampleRate * dur), audio.sampleRate)
      const data = buf.getChannelData(0)
      for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1
      const src = audio.createBufferSource()
      src.buffer = buf
      src.connect(gain)
      src.start(now)
      return
    }
    const osc = audio.createOscillator()
    osc.type = (['sine', 'square', 'sawtooth', 'triangle'].includes(String(o.type)) ? o.type : 'sine') as OscillatorType
    osc.frequency.setValueAtTime(Math.min(4000, Math.max(30, Number(o.freq) || 440)), now)
    osc.frequency.exponentialRampToValueAtTime(Math.max(30, (Number(o.freq) || 440) * 0.5), now + dur)
    osc.connect(gain)
    osc.start(now)
    osc.stop(now + dur)
  }

  function pickImage(f: Frame, id: number) {
    const input = document.createElement('input')
    input.type = 'file'
    input.accept = 'image/png,image/jpeg,image/webp,image/gif'
    input.onchange = () => {
      const file = input.files?.[0] ?? null
      f.el?.contentWindow?.postMessage({ rf: 'picked', id, file }, '*')
    }
    input.click()
  }

  function onMessage(e: MessageEvent) {
    const f = Object.values(frames).find((x) => x.el && e.source === x.el.contentWindow)
    const m = e.data as { rf?: string; [k: string]: unknown }
    if (!f || !m || typeof m.rf !== 'string') return
    const p = f.plugin
    switch (m.rf) {
      case 'tone':
        if (can(p, 'sound')) tone(m as never)
        break
      case 'command':
        if (table.me?.isMaster && typeof m.command === 'string') {
          link.send({ type: 'plugin', action: { kind: 'command', plugin: p.id, command: m.command, args: m.args ?? null } })
        }
        break
      case 'pickImage':
        if (table.me?.isMaster) void pickImage(f, Number(m.id))
        break
      case 'error':
        f.errors += 1
        if (table.me?.isMaster) table.flash(`Ошибка модуля «${p.title}»: ${String(m.message).slice(0, 200)}`)
        if (f.errors >= MAX_ERRORS) {
          stopped.add(p.id)
          for (const key of Object.keys(frames)) if (frames[key].plugin.id === p.id) delete frames[key]
          if (table.me?.isMaster) table.flash(`Модуль «${p.title}» выключен у вас до перезагрузки: слишком много ошибок.`)
        }
        break
    }
  }

  onDestroy(() => {
    cancelAnimationFrame(raf)
    void audio?.close()
  })
</script>

<svelte:window onmessage={onMessage} />

<div class="plugins" aria-hidden="true">
  {#each Object.entries(frames) as [key, f] (key)}
    <iframe
      title="Модуль {f.plugin.title}"
      sandbox="allow-scripts"
      srcdoc={f.doc}
      bind:this={f.el}
      onload={() => init(f)}
    ></iframe>
  {/each}
</div>

<style>
  .plugins { position: absolute; inset: 0; pointer-events: none; z-index: 5; }
  iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; background: transparent; pointer-events: none; color-scheme: normal; }
</style>
