// Медиатека мира у мастера: загрузка файлов в мир с подписью и перетаскивание на доску.
import type { MediaFile } from '../../protocol/MediaFile'
import type { TableLink, TableState } from '../state.svelte'
import type { MasterCtl } from '../TableScreen.svelte'

/** Медиатека в режиме выбора (вместо проводника). */
export interface MediaPick {
  accept: 'image' | 'sound'
  /** Годится и видео (карта сцены). */
  video?: boolean
  /** Надпись на кнопке выбора. */
  button: string
  /** Сцена, в которую сразу импортируется файл Universal VTT (выбор карты). */
  uvttScene?: string
  onPick: (f: MediaFile) => void
}

/** Картинка из медиатеки, перетаскиваемая на доску. */
export const MEDIA_MIME = 'application/x-rustforge-media'

export const IMAGE_EXT = ['png', 'jpg', 'jpeg', 'webp', 'gif']
export const VIDEO_EXT = ['webm', 'mp4']
export const SOUND_EXT = ['mp3', 'ogg', 'oga', 'wav']
export const UVTT_EXT = ['dd2vtt', 'uvtt', 'df2vtt']
/** Папка, куда ложатся загруженные звуки. */
export const SOUND_FOLDER = 'Звуки'

export const extOf = (name: string) => name.split('.').pop()?.toLowerCase() ?? ''
export const baseName = (name: string) => name.replace(/\.[^.]+$/, '').trim().slice(0, 80) || 'Файл'

/** Подписать файл мира в медиатеке (папка создаётся, если её нет). */
export function label(table: TableState, link: TableLink, asset: string, name: string, folder: string, tags = '') {
  if (folder && !table.media?.folders.includes(folder)) link.send({ type: 'media', action: { kind: 'newFolder', path: folder } })
  link.send({ type: 'media', action: { kind: 'edit', asset, name, folder, tags } })
}

/** Загрузить файл с диска в мир и в медиатеку; вернуть имя ассета. */
export async function uploadFile(table: TableState, link: TableLink, master: MasterCtl, file: File, folder: string): Promise<string | null> {
  const ext = extOf(file.name)
  let asset: string | null = null
  if (IMAGE_EXT.includes(ext) || VIDEO_EXT.includes(ext)) {
    asset = (await master.upload(file))?.asset ?? null
  } else if (SOUND_EXT.includes(ext) && link.uploadSound) {
    asset = await link.uploadSound(file)
    folder ||= SOUND_FOLDER
  } else {
    throw new Error(`«${file.name}»: нужна картинка (PNG, JPG, WebP, GIF), видео (WebM, MP4) или звук (MP3, Ogg, WAV).`)
  }
  if (asset) label(table, link, asset, baseName(file.name), folder)
  return asset
}

export const sizeText = (f: MediaFile) =>
  [f.size ? `${f.size[0]}×${f.size[1]}` : f.kind === 'sound' ? 'звук' : '', f.bytes >= 1048576 ? `${(f.bytes / 1048576).toFixed(1).replace('.', ',')} МБ` : f.bytes > 0 ? `${Math.max(1, Math.round(f.bytes / 1024))} КБ` : '']
    .filter(Boolean).join(' · ')

export const isVideo = (asset: string) => VIDEO_EXT.includes(extOf(asset))

/** Неподвижный кадр видео в полном размере: миниатюра и карта под туманом. */
export async function videoStill(src: string): Promise<Blob> {
  const video = document.createElement('video')
  video.muted = true
  video.playsInline = true
  video.preload = 'auto'
  await new Promise<void>((ok, no) => {
    video.onloadeddata = () => ok()
    video.onerror = () => no(new Error('Не удалось прочитать видео: подойдёт WebM (VP8, VP9) или MP4 (H.264).'))
    video.src = src
  })
  // Первый кадр бывает чёрным: берём чуть дальше.
  const at = Math.min(0.5, (video.duration || 0) / 2)
  if (at > 0 && Number.isFinite(at)) {
    await new Promise<void>((ok) => {
      video.onseeked = () => ok()
      setTimeout(ok, 3000)
      video.currentTime = at
    })
  }
  const canvas = document.createElement('canvas')
  canvas.width = video.videoWidth
  canvas.height = video.videoHeight
  canvas.getContext('2d')?.drawImage(video, 0, 0)
  const still = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, 'image/jpeg', 0.88))
  video.removeAttribute('src')
  video.load()
  if (!still || !canvas.width) throw new Error('Не удалось снять кадр видео.')
  return still
}
