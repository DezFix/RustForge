<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Atmosphere } from '../protocol/Atmosphere'
  import type { AudioAction } from '../protocol/AudioAction'
  import type { AudioTrack } from '../protocol/AudioTrack'
  import type { Light } from '../protocol/Light'
  import type { Scene } from '../protocol/Scene'
  import type { PlayerPublic } from '../protocol/PlayerPublic'
  import type { ServerMsg } from '../protocol/ServerMsg'
  import type { PlaybackStatus } from '../protocol/PlaybackStatus'
  import type { SoundSource } from '../protocol/SoundSource'
  import type { TableLink } from './state.svelte'
  import type { Wall } from '../protocol/Wall'
  import type { MediaLibrary } from '../protocol/MediaLibrary'
  import { newId } from './state.svelte'
  import { daylight } from './daylight'
  import { calendarLabel } from './travel'
  import type { Calendar } from '../protocol/Calendar'
  import { AMBIENT_PREFIX, ambientTracks } from './ambient'

  let { scene, lights, walls, link, tab = $bindable('weather'), selectedSource = $bindable(''), only,
    onLight, onWall, onChange, onAudio, onPlace, onPreview, previewId,
    roster, reports, media, onMedia, onUploaded, calendar = null, onHoverLight }: {
    scene: Scene; lights: Light[]; walls: Wall[]; link: TableLink
    tab?: 'weather' | 'sound' | 'light'; selectedSource?: string
    /** `sound` — только звук (вкладка «Звук»), `scene` — погода, свет и двери (окно «Атмосфера»). */
    only?: 'sound' | 'scene'
    onLight: (light: Light, patch: Partial<Light>) => void
    onWall: (wall: Wall, patch: Partial<Wall>) => void
    onChange: (change: Partial<Atmosphere>, darkness?: number) => void
    onAudio: (action: AudioAction) => void
    onPlace: (track: AudioTrack, radius: number) => void; onPreview: (track?: AudioTrack) => void
    previewId?: string
    roster: PlayerPublic[]
    reports: Record<string, Extract<ServerMsg, { type: 'playbackReport' }>>
    /** Медиатека мира: звуки из неё можно добавить на сцену. */
    media?: MediaLibrary | null
    /** Открыть окно медиатеки. */
    onMedia?: () => void
    /** Загруженный звук — в медиатеку. */
    onUploaded?: (asset: string, name: string) => void
    /** Календарь кампании: время суток сцены можно подогнать под него. */
    calendar?: Calendar | null
    /** Наведение на строку света: подсветить его на карте (`null` — убрать). */
    onHoverLight?: (id: string | null) => void
  } = $props()
  /** Пресет света по часу календаря кампании. */
  const byClock = $derived.by(() => {
    if (!calendar) return null
    const time = new Date(Date.parse(`${calendar.date}T00:00:00Z`) + calendar.minute * 60_000)
    if (Number.isNaN(time.valueOf())) return null
    const hour = time.getUTCHours()
    const name = hour < 5 || hour >= 21 ? 'Ночь' : hour < 8 ? 'Рассвет' : hour < 18 ? 'День' : 'Сумерки'
    return { label: calendarLabel(calendar), preset: daylight.find((d) => d.name === name)! }
  })
  /** Откуда добавлять звук: встроенные заготовки или медиатека мира. */
  let from = $state<'ambient' | 'media'>('ambient')
  const sounds = $derived((media?.files ?? []).filter((f) => f.kind === 'sound'))
  let mediaAsset = $state('')
  function addMedia() {
    const f = sounds.find((x) => x.asset === mediaAsset) ?? sounds[0]
    if (!f) return
    if (previewId) onPreview()
    pending = { id: newId(), name: f.name, asset: f.asset, volume: 65, looping: true }
    error = ''
  }

  const weatherOptions = [
    { id: 'clear', name: 'Ясно' }, { id: 'rain', name: 'Дождь' }, { id: 'snow', name: 'Снег' },
    { id: 'fog', name: 'Туман' }, { id: 'leaves', name: 'Осенние листья' },
  ] as const
  const ambience = $derived(scene.atmosphere)
  const audio = $derived(scene.audio)
  const source = $derived(audio?.sources.find((s) => s.track.id === selectedSource))
  let pending = $state<AudioTrack>()
  let busy = $state(false)
  let error = $state('')
  let address = $state('')
  /** Где играть новый звук: на всю сцену (плейлист) или точкой на карте. */
  let where = $state<'scene' | 'map'>('scene')
  let radius = $state(30)
  $effect(() => { if (only === 'scene' && tab === 'sound') tab = 'weather'; if (only === 'sound') tab = 'sound' })
  const labels: Record<PlaybackStatus, string> = {
    muted: 'Звук выключен', loading: 'Загрузка', playing: 'Воспроизводится',
    failed: 'Ошибка воспроизведения', ended: 'Завершено',
  }

  let ambientId = $state<string>(ambientTracks[0].id)
  function addAmbient() {
    const a = ambientTracks.find((t) => t.id === ambientId)
    if (!a) return
    if (previewId) onPreview()
    pending = { id: newId(), name: a.name, asset: AMBIENT_PREFIX + a.id, volume: 60, looping: true }
    error = ''
  }

  function addLink() {
    try {
      const url = new URL(address.trim())
      if (url.protocol !== 'https:' || url.username || url.password || url.href.length > 4096) throw new Error()
      if (previewId) onPreview()
      pending = { id: newId(), name: (url.pathname.split('/').pop() || url.hostname).slice(0, 80), asset: url.href, volume: 65, looping: false }
      error = ''
      address = ''
    } catch {
      error = 'Введите прямую HTTPS-ссылку на аудиофайл (YouTube и стриминги не подходят).'
    }
  }

  async function upload(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file || !link.uploadSound) return
    error = ''
    busy = true
    try {
      const asset = await link.uploadSound(file)
      const name = file.name.replace(/\.[^.]+$/, '').trim().slice(0, 80) || 'Дорожка'
      pending = { id: newId(), name, asset, volume: 65, looping: false }
      onUploaded?.(asset, name)
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
    }
  }

  function editSource(old: SoundSource, patch: Partial<SoundSource>) {
    onAudio({ kind: 'saveSource', source: { ...old, ...patch } })
  }
  /** Прокрутить к редактору звука, выбранного на карте. */
  function reveal(el: HTMLElement, _id: string) {
    const go = () => el.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
    go()
    return { update: go }
  }
  const num = (e: Event) => (e.currentTarget as HTMLInputElement).valueAsNumber
  const text = (e: Event) => (e.currentTarget as HTMLInputElement).value
</script>

<section class="atmo" aria-label={only === 'sound' ? 'Звук' : 'Атмосфера'}>
  {#if only !== 'sound'}
  <div class="switch">
    <button class="b" class:on={tab === 'weather'} onclick={() => (tab = 'weather')}>Время и погода</button>
    <button class="b" class:on={tab === 'light'} onclick={() => (tab = 'light')}>Свет и двери</button>
    {#if !only}<button class="b" class:on={tab === 'sound'} onclick={() => (tab = 'sound')}>Звук</button>{/if}
  </div>
  {/if}
  {#if tab === 'weather'}
    <h4>Время суток на этой сцене</h4>
    <div class="row presets">
      {#each daylight as preset (preset.name)}
        <button class="b" class:on={Math.abs(scene.lighting.darkness - preset.darkness) < 0.01}
          onclick={() => onChange({ tint: preset.tint }, preset.darkness)}>{preset.name}</button>
      {/each}
    </div>
    {#if byClock}
      <p class="dim clock">По календарю кампании сейчас {byClock.label}. Свет сцены сам за временем не следует: так мастер может держать подземелье тёмным и днём.
        <button class="b sm" onclick={() => onChange({ tint: byClock.preset.tint }, byClock.preset.darkness)}>Как в календаре: {byClock.preset.name.toLowerCase()}</button></p>
    {/if}
    <label class="field">Оттенок света <input type="color" aria-label="Оттенок света" value={ambience.tint} onchange={(e) => onChange({ tint: text(e) })} /></label>
    <label class="field">Тьма <input type="range" min="0" max="100" value={Math.round(scene.lighting.darkness * 100)} onchange={(e) => onChange({}, num(e) / 100)} /></label>
    <label class="field">Погода
      <select class="f" value={ambience.weather} onchange={(e) => {
        const option = weatherOptions.find((item) => item.id === e.currentTarget.value)
        if (option) onChange({ weather: option.id })
      }}>
        {#each weatherOptions as result (result.id)}<option value={result.id}>{result.name}</option>{/each}
      </select>
    </label>
    <label class="field">Интенсивность <input type="range" min="0" max="100" value={ambience.intensity} onchange={(e) => onChange({ intensity: num(e) })} /></label>
  {:else if tab === 'light'}
    <h4>Источники света</h4>
    {#each lights as light, i (light.id)}
      <div class="line" role="group" aria-label={light.name || `Свет ${i + 1}`} onmouseenter={() => onHoverLight?.(light.id)} onmouseleave={() => onHoverLight?.(null)}>
        <span class="lname"><i style:background={light.color}></i>
          <input class="f" value={light.name ?? ''} placeholder="Свет {i + 1}" aria-label="Имя источника света" maxlength="60"
            onchange={(e) => onLight(light, { name: text(e).trim() || undefined })} />
          <small>{Math.max(light.dim, light.bright)} фт</small></span>
        <button class="b" onclick={() => onLight(light, { disabled: !light.disabled })}>{light.disabled ? 'Включить' : 'Выключить'}</button>
        <button class="b sq ghost" title={light.hidden ? 'Показать свет игрокам' : 'Скрыть свет от игроков'}
          onclick={() => onLight(light, { hidden: !light.hidden })}><Icon name={light.hidden ? 'eyeoff' : 'eye'} size={16} /></button>
      </div>
    {:else}<p class="dim">Добавьте свет на карту в редакторе.</p>{/each}
    <h4>Двери</h4>
    {#each walls.filter((wall) => !!wall.door) as wall, i (wall.id)}
      {@const door = wall.door!}
      <div class="line">
        <span>{door.secret ? 'Тайная дверь' : 'Дверь'} {i + 1}</span>
        <button class="b" onclick={() => onWall(wall, { door: { ...door, open: !door.open } })}>{door.open ? 'Закрыть' : 'Открыть'}</button>
        <button class="b" onclick={() => onWall(wall, { door: { ...door, open: door.locked && door.open, locked: !door.locked } })}>{door.locked ? 'Отпереть' : 'Запереть'}</button>
      </div>
    {:else}<p class="dim">На сцене нет дверей.</p>{/each}
  {:else}
    <h4>Добавить звук</h4>
    <div class="switch">
      <button class="b" class:on={from === 'ambient'} onclick={() => (from = 'ambient')}>Заготовки</button>
      <button class="b" class:on={from === 'media'} onclick={() => (from = 'media')}>Медиатека</button>
    </div>
    {#if from === 'ambient'}
      <form class="draft" onsubmit={(e) => { e.preventDefault(); addAmbient() }}>
        <div class="row">
          <select class="f grow" aria-label="Встроенный фон" bind:value={ambientId}>
            {#each ambientTracks as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
          </select>
          <button class="b">Выбрать</button>
        </div>
      </form>
    {:else}
      <form class="draft" onsubmit={(e) => { e.preventDefault(); addMedia() }}>
        {#if sounds.length}
          <div class="row">
            <select class="f grow" aria-label="Звук из медиатеки" bind:value={mediaAsset}>
              {#each sounds as f (f.asset)}<option value={f.asset}>{f.folder ? `${f.folder} / ` : ''}{f.name}</option>{/each}
            </select>
            <button class="b">Выбрать</button>
          </div>
        {:else}<p class="dim">В медиатеке пока нет звуков: загрузите файл ниже или в окне медиатеки.</p>{/if}
        {#if onMedia}<button type="button" class="b ghost" onclick={onMedia}>Открыть медиатеку…</button>{/if}
      </form>
    {/if}
    <details class="more">
      <summary>Свой файл или ссылка</summary>
      <label class="upload">{busy ? 'Загрузка…' : 'Загрузить WAV, MP3 или Ogg (ляжет в медиатеку)'}
        <input type="file" aria-label="Загрузить звук" accept=".mp3,.ogg,.wav,audio/mpeg,audio/ogg,audio/wav" disabled={busy} onchange={upload} />
      </label>
      <form class="draft" onsubmit={(e) => { e.preventDefault(); addLink() }}>
        <input class="f" type="text" inputmode="url" aria-label="Ссылка на аудиофайл" placeholder="https://…/файл.mp3 (не YouTube)" bind:value={address} />
        <button class="b" disabled={busy || !address.trim()}>Добавить по ссылке</button>
      </form>
    </details>
    {#if error}<p role="status">{error}</p>{/if}
    {#if pending}
      {@const track = pending}
      {@const isUrl = track.asset.startsWith('https://')}
      <div class="draft card">
        <input class="f" aria-label="Название звука" maxlength="80" bind:value={pending.name} />
        <div class="where">
          <label><input type="radio" bind:group={where} value="scene" /> На всю сцену — слышат все</label>
          <label class:off={isUrl}><input type="radio" bind:group={where} value="map" disabled={isUrl} /> Точкой на карте — слышно рядом</label>
          {#if where === 'map' && !isUrl}
            <label class="field">Радиус, фт <input class="f num" type="number" min="5" max="1000" step="5" bind:value={radius} /></label>
          {/if}
        </div>
        <label><input type="checkbox" bind:checked={pending.looping} /> По кругу</label>
        <div class="row">
          <button class="b" onclick={() => onPreview(previewId === track.id ? undefined : track)}>{previewId === track.id ? 'Стоп' : 'Прослушать'}</button>
          {#if where === 'map' && !isUrl}
            <button class="b primary" disabled={!track.name.trim()} onclick={() => { onPreview(); onPlace({ ...track }, Math.max(5, radius || 30)); pending = undefined }}>Поставить на карту</button>
          {:else}
            <button class="b primary" disabled={!track.name.trim()} onclick={() => { onPreview(); onAudio({ kind: 'saveTrack', track: { ...track } }); onAudio({ kind: 'play', id: track.id }); pending = undefined }}>Включить на сцене</button>
          {/if}
        </div>
      </div>
    {/if}
    <h4>На всю сцену <button class="b ghost" disabled={!audio?.playback} onclick={() => onAudio({ kind: 'stop' })}>Стоп</button></h4>
    {#each audio?.playlist ?? [] as track (track.id)}
      <div class="track">
        <div class="line">
          <span>{track.name}</span>
          <button class="b sq" class:on={audio?.playback?.track === track.id} title={`Воспроизвести ${track.name}`} aria-label={`Воспроизвести ${track.name}`}
            onclick={() => onAudio({ kind: 'play', id: track.id })}><Icon name="play" size={14} /></button>
          <button class="b sq ghost" title="Убрать из плейлиста" aria-label={`Убрать ${track.name}`}
            onclick={() => onAudio({ kind: 'remove', id: track.id })}><Icon name="trash" size={14} /></button>
        </div>
        <div class="row">
          <label>Громкость <input type="range" min="0" max="100" value={track.volume}
            onchange={(e) => onAudio({ kind: 'saveTrack', track: { ...track, volume: num(e) } })} /></label>
          <label><input type="checkbox" checked={track.looping} onchange={(e) => onAudio({ kind: 'saveTrack', track: { ...track, looping: e.currentTarget.checked } })} /> Повтор</label>
          {#if !track.asset.startsWith('https://')}<button class="b ghost" onclick={() => onPlace({ ...track, id: newId(), looping: true }, 30)}>На карту</button>{/if}
        </div>
        {#if track.asset.startsWith('https://') && audio?.playback?.track === track.id && track.volume > 0}
          <h4>Воспроизведение у игроков</h4>
          {#each roster.filter(p => p.online) as player (player.id)}
            {@const report = reports[player.id]}
            <div>{player.name} · {report?.playback.track === track.id && report.playback.startedAt === audio.playback.startedAt ? labels[report.status] : 'Ожидание ответа'}</div>
          {:else}<p class="dim">Нет подключённых игроков.</p>{/each}
        {/if}
      </div>
    {:else}<p class="dim">Плейлист пуст.</p>{/each}
    <h4>Звуки на карте</h4>
    {#if audio?.sources.length}
      <select class="f" aria-label="Источник звука" bind:value={selectedSource}>
        <option value="">Выбрать источник</option>
        {#each audio.sources as s (s.track.id)}<option value={s.track.id}>{s.track.name}</option>{/each}
      </select>
    {/if}
    {#if source}
      <div class="srcedit" use:reveal={source.track.id}>
      <b>Редактор: {source.track.name}</b>
      <label class="field">Радиус, фт <input class="f num" type="number" min="1" max="1000" value={source.radius} onchange={(e) => editSource(source, { radius: num(e) })} /></label>
      <label class="field">Громкость <input type="range" min="0" max="100" value={source.track.volume} onchange={(e) => editSource(source, { track: { ...source.track, volume: num(e) } })} /></label>
      <div class="row">
        <label><input type="checkbox" checked={source.enabled} onchange={(e) => editSource(source, { enabled: e.currentTarget.checked })} /> Включён</label>
        <label><input type="checkbox" checked={source.hidden} onchange={(e) => editSource(source, { hidden: e.currentTarget.checked })} /> Скрыт</label>
        <label><input type="checkbox" checked={source.track.looping} onchange={(e) => editSource(source, { track: { ...source.track, looping: e.currentTarget.checked } })} /> Повтор</label>
      </div>
      <div class="row">
        <button class="b" onclick={() => onPreview(previewId === source.track.id ? undefined : source.track)}>{previewId === source.track.id ? 'Остановить прослушивание' : 'Прослушать'}</button>
        <button class="b ghost" onclick={() => onAudio({ kind: 'remove', id: source.track.id })}>Удалить источник</button>
      </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .atmo { display: grid; gap: 9px; padding: 10px 12px; }
  h4, .switch, .row, .line, .field { display: flex; align-items: center; gap: 7px; }
  h4, .field { justify-content: space-between; }
  h4 { font: 15px var(--sans); color: var(--brass-hi); margin-top: 6px; }
  .switch, .row { flex-wrap: wrap; }
  .switch .b { flex: 1; }
  .line span { flex: 1; min-width: 0; overflow-wrap: anywhere; font: 14px var(--sans); }
  .line .lname { display: flex; align-items: center; gap: 6px; }
  .line .lname input { flex: 1; min-width: 0; height: 26px; font-size: 13px; }
  .line .lname small { color: var(--muted); white-space: nowrap; }
  .line:hover { background: #ffffff08; border-radius: 4px; }
  .clock { font-size: 12.5px; line-height: 1.45; }
  .clock .b { margin-top: 4px; }
  .line i { flex: none; display: inline-block; width: 9px; height: 9px; border-radius: 50%; }
  .field, .row label { font-size: 13px; color: var(--muted); }
  .field select { width: min(190px, 55%); }
  input[type=range] { width: min(150px, 52%); accent-color: var(--brass); }
  .row input[type=range] { width: 78px; vertical-align: middle; }
  input[type=color] { background: none; border: 1px solid var(--seam2); cursor: pointer; }
  .num { width: 104px; }
  .upload { display: grid; gap: 7px; font: 13px var(--sans); color: var(--brass-hi); }
  .more summary { cursor: pointer; color: var(--dim); font-size: 13px; }
  .more[open] { display: grid; gap: 6px; }
  .srcedit { display: grid; gap: 7px; border: 1px solid var(--brass); border-radius: 5px; padding: 8px; }
  .card { border: 1px solid var(--line); border-radius: 5px; padding: 8px; background: #0003; }
  .where { display: grid; gap: 4px; }
  .where .off { opacity: .5; }
  .grow { flex: 1; min-width: 0; }
  .draft, .track { display: grid; gap: 5px; border-bottom: 1px solid var(--seam); padding-bottom: 7px; }
</style>
