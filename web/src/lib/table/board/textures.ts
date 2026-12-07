// Текстуры доски: картинки мира, портреты галереи, иллюстрации вики.
import { Texture } from 'pixi.js'
import type { Portrait } from '../../protocol/Portrait'

export class Textures {
  #cache = new Map<string, Promise<Texture>>()
  constructor(private readonly mediaUrl: (asset: string) => Promise<string>) {}

  /** Картинка мира по имени ассета. */
  asset(asset: string): Promise<Texture> {
    return this.image(`asset:${asset}`, () => this.mediaUrl(asset))
  }

  /** Портрет героя: галерея (SVG → холст) или загруженная картинка. */
  portrait(p: Portrait): Promise<Texture> {
    if (p.kind === 'upload') return this.asset(p.asset)
    return this.#remember(`gallery:${p.id}`, async () => {
      const img = new Image()
      img.src = `/portraits/${p.id}.svg`
      await img.decode()
      const canvas = document.createElement('canvas')
      canvas.width = canvas.height = 256
      canvas.getContext('2d')!.drawImage(img, 0, 0, 256, 256)
      return Texture.from(canvas)
    })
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
