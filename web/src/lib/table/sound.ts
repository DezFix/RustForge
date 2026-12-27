import type { AudibleTrack } from '../protocol/AudibleTrack'
import type { PlaybackStatus } from '../protocol/PlaybackStatus'
import { ambientUrl, isAmbient } from './ambient'

type Voice = {
  track: AudibleTrack
  media?: HTMLAudioElement
  source?: AudioBufferSourceNode
  gain?: GainNode
  pan?: StereoPannerNode
}

/** Сколько секунд звучит фоновая дорожка, запущенная зоной. */
const CUE_SECONDS = 20

/** Локальный Web Audio-плеер. Сервер решает, какие записи доступны. */
export class SceneSound {
  #context: AudioContext | null = null
  #output: GainNode | null = null
  #scope = ''
  #voices = new Map<string, Voice>()
  #buffers = new Map<string, Promise<AudioBuffer>>()
  /** Общая громкость этого устройства, 0…1. */
  #volume = 1
  #muted = false

  setVolume(v: number) {
    this.#volume = Math.min(1, Math.max(0, v))
    if (this.#context && this.#output) this.#output.gain.setTargetAtTime(this.#muted ? 0 : this.#volume, this.#context.currentTime, 0.05)
    for (const voice of this.#voices.values()) if (voice.media) voice.media.volume = (voice.track.gain / 100) * this.#volume
  }

  constructor(private read: (asset: string) => Promise<ArrayBuffer>) {}

  async enable() {
    if (!this.#context) {
      this.#context = new AudioContext()
      this.#output = this.#context.createGain()
      this.#output.connect(this.#context.destination)
    }
    await this.#context.resume()
  }

  whisper() {
    const ctx = this.#context
    if (!ctx || !this.#output || ctx.state !== 'running') return
    const tone = ctx.createOscillator()
    const gain = ctx.createGain()
    const now = ctx.currentTime
    tone.frequency.setValueAtTime(660, now)
    tone.frequency.setValueAtTime(880, now + 0.12)
    gain.gain.setValueAtTime(0, now)
    gain.gain.linearRampToValueAtTime(0.09, now + 0.015)
    gain.gain.exponentialRampToValueAtTime(0.001, now + 0.42)
    tone.connect(gain).connect(this.#output)
    tone.start(now)
    tone.stop(now + 0.43)
  }

  effect(area: boolean, hit: boolean, blocked: boolean) {
    const ctx = this.#context
    if (!ctx || !this.#output || ctx.state !== 'running') return
    const start = ctx.currentTime
    const end = start + (area ? 0.48 : 0.27)
    const oscillator = ctx.createOscillator()
    const volume = ctx.createGain()
    oscillator.type = area || blocked ? 'triangle' : 'sine'
    oscillator.frequency.setValueAtTime(blocked ? 685 : area ? 185 : hit ? 330 : 510, start)
    oscillator.frequency.exponentialRampToValueAtTime(blocked ? 260 : area ? 43 : hit ? 65 : 230, end)
    volume.gain.setValueAtTime(0.001, start)
    volume.gain.exponentialRampToValueAtTime(area ? 0.14 : 0.10, start + 0.025)
    volume.gain.exponentialRampToValueAtTime(0.001, end)
    oscillator.connect(volume).connect(this.#output)
    oscillator.onended = () => {
      oscillator.disconnect()
      volume.disconnect()
    }
    oscillator.start(start)
    oscillator.stop(end)
  }

  mix(scope: string, tracks: AudibleTrack[], muted: boolean, ended: (track: AudibleTrack) => void, failed: (track: AudibleTrack) => void, report: (track: AudibleTrack, status: PlaybackStatus) => void) {
    if (!this.#context || !this.#output) return
    const now = this.#context.currentTime
    this.#muted = muted
    this.#output.gain.setTargetAtTime(muted ? 0 : this.#volume, now, 0.09)
    if (this.#scope !== scope) {
      for (const voice of this.#voices.values()) this.#fade(voice)
      this.#voices.clear()
      this.#scope = scope
    }
    const next = new Map(tracks.map((track) => [track.id, track]))
    for (const [id, voice] of this.#voices) {
      const track = next.get(id)
      if (!track || track.asset !== voice.track.asset || track.startedAt !== voice.track.startedAt) {
        this.#fade(voice)
        this.#voices.delete(id)
      }
    }
    for (const track of tracks) {
      const voice = this.#voices.get(track.id)
      if (voice) {
        voice.track = track
        if (voice.source) voice.source.loop = track.looping
        if (voice.media) {
          voice.media.loop = track.looping
          voice.media.muted = muted
          voice.media.volume = (track.gain / 100) * this.#volume
        }
        this.#levels(voice)
      } else if (!muted || track.startedAt != null) {
        const added = { track }
        this.#voices.set(track.id, added)
        if (track.asset.startsWith('https://')) {
          this.#stream(added, muted, ended, failed, report)
          continue
        }
        void this.#start(added, ended).catch(() => {
          if (this.#voices.get(track.id) === added) {
            this.#voices.delete(track.id)
            failed(track)
          }
        })
      }
    }
  }

  #stream(voice: Voice, muted: boolean, ended: (t: AudibleTrack) => void, failed: (t: AudibleTrack) => void, report: (t: AudibleTrack, s: PlaybackStatus) => void) {
    const track = voice.track
    const media = new Audio()
    voice.media = media
    media.muted = muted
    media.volume = (track.gain / 100) * this.#volume
    media.loop = track.looping
    const current = () => this.#voices.get(track.id) === voice
    let finished = false
    const fail = () => {
      if (!current() || finished) return
      finished = true
      report(track, 'failed')
      failed(track)
    }
    media.onloadedmetadata = () => {
      if (!current() || track.startedAt == null || !Number.isFinite(media.duration) || media.duration <= 0) return
      const offset = Math.max(0, (Date.now() - track.startedAt) / 1000)
      media.currentTime = media.loop ? offset % media.duration : Math.min(offset, media.duration)
    }
    media.onplaying = () => { if (current() && !finished) report(track, 'playing') }
    media.onwaiting = () => { if (current() && !finished) report(track, 'loading') }
    media.onended = () => {
      if (!current() || finished) return
      finished = true
      report(track, 'ended')
      ended(track)
    }
    media.onerror = fail
    media.src = track.asset
    void media.play().catch(fail)
  }

  /** Разовый звук зоны: проиграть один раз поверх остального. */
  async cue(asset: string, volume: number) {
    const ctx = this.#context
    if (!ctx || !this.#output || ctx.state !== 'running') return
    const buffer = await this.#decode(asset)
    if (!this.#output) return
    const src = ctx.createBufferSource()
    const gain = ctx.createGain()
    src.buffer = buffer
    gain.gain.value = volume / 100
    src.connect(gain).connect(this.#output)
    src.onended = () => {
      src.disconnect()
      gain.disconnect()
    }
    // Фоновые дорожки длинные: зона даёт только их начало и мягко гасит.
    const long = isAmbient(asset) && buffer.duration > CUE_SECONDS
    src.start()
    if (long) {
      gain.gain.setTargetAtTime(0, ctx.currentTime + CUE_SECONDS - 2, 0.5)
      src.stop(ctx.currentTime + CUE_SECONDS)
    }
  }

  #decode(asset: string): Promise<AudioBuffer> {
    const ctx = this.#context!
    let pending = this.#buffers.get(asset)
    if (!pending) {
      const bytes = isAmbient(asset)
        ? fetch(ambientUrl(asset)).then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(`нет файла ${asset}`))))
        : this.read(asset)
      pending = bytes.then((b) => ctx.decodeAudioData(b))
      this.#buffers.set(asset, pending)
      pending.catch(() => this.#buffers.delete(asset))
      if (this.#buffers.size > 5) this.#buffers.delete(this.#buffers.keys().next().value!)
    }
    return pending
  }

  async #start(voice: Voice, ended: (track: AudibleTrack) => void) {
    const ctx = this.#context!
    const output = this.#output!
    const asset = voice.track.asset
    const decoded = await this.#decode(asset)
    const track = voice.track
    if (this.#voices.get(track.id) !== voice) return
    const elapsed = track.startedAt == null ? 0 : Math.max(0, (Date.now() - track.startedAt) / 1000)
    if (!track.looping && elapsed >= decoded.duration) {
      ended(track)
      return
    }
    const src = ctx.createBufferSource()
    const gain = ctx.createGain()
    const pan = ctx.createStereoPanner()
    voice.source = src
    voice.gain = gain
    voice.pan = pan
    src.buffer = decoded
    src.loop = track.looping
    gain.gain.value = 0
    src.connect(gain).connect(pan).connect(output)
    src.onended = () => {
      src.disconnect()
      gain.disconnect()
      pan.disconnect()
      if (this.#voices.get(track.id) === voice) {
        voice.source = undefined
        voice.pan = undefined
        voice.gain = undefined
        ended(voice.track)
      }
    }
    src.start(0, elapsed % decoded.duration)
    this.#levels(voice)
  }

  #levels(voice: Voice) {
    const now = this.#context!.currentTime
    voice.gain?.gain.setTargetAtTime(voice.track.gain / 100, now, 0.16)
    voice.pan?.pan.setTargetAtTime(voice.track.pan / 100, now, 0.16)
  }

  #fade(voice: Voice) {
    if (voice.media) {
      voice.media.pause()
      voice.media.removeAttribute('src')
      voice.media.load()
    }
    const now = this.#context!.currentTime
    voice.gain?.gain.setTargetAtTime(0, now, 0.075)
    voice.source?.stop(now + 0.33)
  }

  dispose() {
    for (const voice of this.#voices.values()) this.#fade(voice)
    this.#voices.clear()
    this.#buffers.clear()
    if (this.#context) void this.#context.close()
    this.#context = null
    this.#output = null
  }
}
