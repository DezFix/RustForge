<!-- Звук стола без интерфейса: музыка и звуки сцены, предпрослушивание у мастера,
     отчёт игрока о воспроизведении, звуки атак. -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { SceneSound } from '../sound'
  import type { PlaybackStatus } from '../../protocol/PlaybackStatus'
  import type { AudioTrack } from '../../protocol/AudioTrack'
  import type { AudioAction } from '../../protocol/AudioAction'
  import type { AudibleTrack } from '../../protocol/AudibleTrack'
  import type { TableLink, TableState } from '../state.svelte'

  let {
    table,
    link,
    isMaster,
    ready = $bindable(false),
    muted = $bindable(false),
    preview = $bindable(),
    volume = $bindable(1),
  }: {
    table: TableState
    link: TableLink
    isMaster: boolean
    ready?: boolean
    muted?: boolean
    /** Трек, который мастер слушает у себя. */
    preview?: AudioTrack
    /** Общая громкость на этом устройстве, 0…1 (запоминается). */
    volume?: number
  } = $props()

  const engine = new SceneSound((asset) => link.readSound(asset))
  onDestroy(() => engine.dispose())
  {
    const saved = Number(localStorage.getItem('rustforge.volume'))
    if (localStorage.getItem('rustforge.volume') !== null && Number.isFinite(saved)) volume = saved
  }
  $effect(() => {
    engine.setVolume(volume)
    localStorage.setItem('rustforge.volume', String(volume))
  })
  let mediaReport = $state<{ id: string; startedAt: number | null; status: PlaybackStatus }>()

  export async function enable() {
    try {
      await engine.enable()
      ready = true
      muted = false
    } catch {
      table.flash('Браузер не смог включить звук.')
    }
  }

  // Браузер не даёт играть звук без жеста человека: у игрока звук включается
  // при первом щелчке или нажатии клавиши в окне стола.
  $effect(() => {
    if (ready) return
    const first = (event: Event) => {
      if (!(event.target instanceof Element && event.target.closest('[data-sound-control]'))) void enable()
    }
    const opts = { capture: true } as const
    window.addEventListener('pointerdown', first, opts)
    window.addEventListener('keydown', first, opts)
    return () => {
      window.removeEventListener('pointerdown', first, opts)
      window.removeEventListener('keydown', first, opts)
    }
  })

  export function toggle() {
    if (!ready) return void enable()
    muted = !muted
  }

  export function audioAction(action: AudioAction) {
    if (!table.scene) return
    if (action.kind === 'play') {
      preview = undefined
      void enable()
    }
    link.send({ type: 'audio', sceneId: table.scene.id, action })
  }

  // Игрок сообщает мастеру, слышит ли он общую музыку по ссылке.
  const sharedMusic = $derived(table.soundMix.find((t) => t.startedAt != null && t.asset.startsWith('https://')))
  $effect(() => {
    const t = sharedMusic
    if (isMaster || !table.scene || !t || t.startedAt == null) return
    const status = !ready || muted ? 'muted' : mediaReport?.id === t.id && mediaReport.startedAt === t.startedAt ? mediaReport.status : 'loading'
    const sceneId = table.scene.id
    const playback = { track: t.id, startedAt: t.startedAt }
    const send = () => link.send({ type: 'playbackReport', sceneId, playback, status })
    send()
    // Мастер может открыть пульт уже после начала воспроизведения.
    const timer = setInterval(send, 10000)
    return () => clearInterval(timer)
  })

  let heardWhispers = untrack(() => table.whisperCount)
  $effect(() => {
    if (heardWhispers === table.whisperCount) return
    heardWhispers = table.whisperCount
    if (ready && !muted && table.whisperSound) engine.whisper()
  })

  let cued = untrack(() => table.cue?.n ?? 0)
  $effect(() => {
    const cue = table.cue
    if (!cue || cue.n === cued) return
    cued = cue.n
    if (ready && !muted) void engine.cue(cue.asset, cue.volume).catch(() => {})
  })

  let heard = 0
  $effect(() => {
    const effect = table.battleVisuals.at(-1)
    if (!effect || effect.id <= heard) return
    heard = effect.id
    if (ready && !muted) engine.effect(!!effect.visual.area, effect.visual.marks.some((m) => m.hit), effect.visual.blocked)
  })

  $effect(() => {
    const scene = table.scene
    if (!scene || !ready) return
    let tracks: AudibleTrack[] = table.soundMix
    if (isMaster) {
      tracks = []
      const playback = scene.audio?.playback
      const current = scene.audio?.playlist.find((t) => t.id === playback?.track)
      if (current && playback) tracks.push({ id: current.id, asset: current.asset, gain: current.volume, pan: 0, looping: current.looping, startedAt: playback.startedAt })
      if (preview) tracks.push({ id: `preview:${preview.id}`, asset: preview.asset, gain: preview.volume, pan: 0, looping: preview.looping, startedAt: null })
    }
    engine.mix(scene.id, tracks, muted, (track) => {
      if (!isMaster) return
      if (track.id.startsWith('preview:')) preview = undefined
      else if (track.startedAt != null) link.send({ type: 'audio', sceneId: scene.id, action: { kind: 'advance', startedAt: track.startedAt } })
    }, (track) => {
      if (track.id.startsWith('preview:')) preview = undefined
      table.flash(track.asset.startsWith('https://')
        ? 'Не удалось открыть аудио. Проверьте доступ к ссылке и формат. Нужен прямой аудиофайл или совместимый поток.'
        : 'Не удалось воспроизвести звук.')
    }, (t, status) => {
      if (!isMaster) mediaReport = { id: t.id, startedAt: t.startedAt, status }
    })
  })
</script>
