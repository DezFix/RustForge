// Текстуры доски: картинки мира, портреты галереи, иллюстрации вики.
import { Texture, VideoSource } from 'pixi.js'
import type { Portrait } from '../../protocol/Portrait'
import { isVideo } from '../media/media'
import { wikiArtUrl } from '../../wiki/art'

export class Textures {
  #playing: { asset: string; video: HTMLVideoElement } | null = null
  #cache = new Map<string, Promise<Texture>>()
  constructor(private readonly mediaUrl: (asset: string) => Promise<string>) {}

  /** Картинка мира по имени ассета. */
  asset(asset: string): Promise<Texture> {
    return this.image(`asset:${asset}`, () => this.mediaUrl(asset))
  }

  /** Портрет героя из галереи или загруженная картинка. */
  portrait(p: Portrait): Promise<Texture> {
    if (p.kind === 'upload') return this.asset(p.asset)
    if (p.kind === 'art') {
      const url = wikiArtUrl(p.article)
      return url ? this.image(`wiki:${url}`, () => url) : Promise.reject(new Error('нет иллюстрации'))
    }
    return this.image(`gallery:${p.id}`, () => `/portraits/${p.id}.webp`)
  }

  /** Карта сцены: картинка или видео по кругу. Прежнее видео останавливается. */
  async map(asset: string): Promise<Texture> {
    if (asset !== this.#playing?.asset) {
      this.#playing?.video.pause()
      this.#playing = null
    }
    if (!isVideo(asset)) return this.asset(asset)
    const tex = await this.#remember(`video:${asset}`, async () => {
      const el = document.createElement('video')
      el.muted = true
      el.loop = true
      el.playsInline = true
      el.src = await this.mediaUrl(asset)
      const source = new VideoSource({ resource: el, autoPlay: false, updateFPS: 30 })
      await source.load()
      return new Texture({ source })
    })
    const video = tex.source.resource as HTMLVideoElement
    this.#playing = { asset, video }
    void video.play().catch(() => {})
    return tex
  }

  /** Доски больше нет: видео не должно крутиться впустую. */
  stop() {
    this.#playing?.video.pause()
    this.#playing = null
  }

  image(key: string, resolveUrl: () => string | Promise<string>): Promise<Texture> {
    return this.#remember(key, async () => {
      const img = new Image()
      img.src = await resolveUrl()
      await img.decode()
      return Texture.from(img)
    })
  }

  #remember(key: string, make: () => Promise<Texture>): Promise<Texture> {
    let t = this.#cache.get(key)
    if (!t) {
      t = make()
      this.#cache.set(key, t)
      t.catch(() => this.#cache.delete(key))
    }
    return t
  }
}
