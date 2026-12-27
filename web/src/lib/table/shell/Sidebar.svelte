<!-- Боковая панель справа (как в Foundry): вкладки чата, боя, сцен, персонажей,
     предметов, журнала, таблиц, звука, компендиумов и настроек. Сворачивается
     в узкую колонку. Игрок не видит вкладок мастера. -->
<script lang="ts">
  import { both } from '../../i18n/screen'
  import type { Snippet } from 'svelte'
  import Icon, { type IconName } from '../../ui/Icon.svelte'
  import LangSwitch from '../../i18n/LangSwitch.svelte'
  import Medallion from '../../hero/Medallion.svelte'
  import Chronicle from '../Chronicle.svelte'
  import DiceTray from '../DiceTray.svelte'
  import { dice3d } from '../dice3d/dice.svelte'
  import AtmospherePanel from '../AtmospherePanel.svelte'
  import { SOUND_FOLDER, label } from '../media/media'
  import type { AudienceChoice } from '../audience'
  import type { Token } from '../../protocol/Token'
  import type { AudioTrack } from '../../protocol/AudioTrack'
  import type { AudioAction } from '../../protocol/AudioAction'
  import type { ArticleMeta } from '../../protocol/ArticleMeta'
  import { WORLD_SECTIONS } from '../../wiki/sections'
  import type { TableLink, TableState } from '../state.svelte'
  import type { MasterCtl } from '../TableScreen.svelte'
  import type { SideTab, TableUi } from '../ui.svelte'
  import CombatTab from './CombatTab.svelte'
  import type { Handout } from '../../protocol/Handout'
  import QuestsPanel from '../../campaign/QuestsPanel.svelte'
  import NotesPanel from '../../campaign/NotesPanel.svelte'
  import HandoutsPanel from '../../campaign/HandoutsPanel.svelte'
  import Catalog from './Catalog.svelte'
  import Compendium from './Compendium.svelte'
  import RollTables from './RollTables.svelte'
  import ScenesTab from './ScenesTab.svelte'
  import { dragActor, dragItem, MONSTER_MIME, type CatalogEntry } from './catalog'
  import { wikiArtUrl } from '../../wiki/art'
  import { npcPortrait } from '../../hero/npc'
  import type { Portrait } from '../../protocol/Portrait'
  import { TEMPLATE_MIME } from '../Board.svelte'

  let {
    table,
    link,
    ui,
    master,
    target,
    sound,
    onSheet,
    onArticle,
    onHeroes,
    onParty,
    onNpc,
    onRandomNpc,
    onBoundaries,
    onEncounter,
    onQuest,
    onHandout,
    onRecap,
    onWiki,
    onScene,
    onTemplate,
    onSelectToken,
    onSettings,
    onMedia,
    onRecipes,
    onOwn,
    onHelp,
    onTour,
    settings,
    footer,
    selectedSource = $bindable(''),
  }: {
    table: TableState
    link: TableLink
    ui: TableUi
    master?: MasterCtl
    /** Цель для «Применить» в чате. */
    target: Token | null
    sound: {
      ready: boolean
      muted: boolean
      previewId?: string
      volume: number
      setVolume: (v: number) => void
      toggle: () => void
      audio: (a: AudioAction) => void
      place: (t: AudioTrack, radius: number) => void
      preview: (t?: AudioTrack) => void
    }
    onSheet: (hero: string) => void
    onArticle: (id: string, kind?: 'article' | 'item') => void
    /** Список героев, конструктор. */
    onHeroes: () => void
    /** Сводка партии (мастер). */
    onParty?: () => void
    /** Новый НПЦ мастера: открыть редактор. */
    onNpc?: () => void
    onRandomNpc?: () => void
    onBoundaries?: () => void
    /** Сохранённые встречи (мастер). */
    onEncounter?: () => void
    /** Окно задания (мастер). */
    onQuest: (id: string) => void
    /** Открыть показанное мастером. */
    onHandout: (h: Handout) => void
    /** Итоги сессии (мастер). */
    onRecap?: () => void
    /** Полная вики (поиск, правка). */
    onWiki: () => void
    /** Настройки сцены (окно). */
    onScene: () => void
    onTemplate: (id: string) => void
    onSelectToken: (id: string) => void
    /** Окно «Параметры». */
    onSettings: () => void
    /** Открыть медиатеку мира (мастер). */
    onMedia?: () => void
    /** Книга рецептов (системы с ремеслом). */
    onRecipes?: () => void
    /** Своё содержимое (мастер). */
    onOwn?: () => void
    onHelp: () => void
    /** Обучение «Знакомство со столом». */
    onTour?: () => void
    /** Кнопки приложения во вкладке настроек (врата, выход). */
    settings?: Snippet
    /** Выход из мира — в самом низу настроек. */
    footer?: Snippet
    selectedSource?: string
  } = $props()

  const isMaster = $derived(!!master && (table.me?.isMaster ?? false))
  let audience = $state<AudienceChoice>({ mode: 'public', to: '' })

  const TABS: { id: SideTab; icon: IconName; title: string; master?: boolean; short?: string }[] = [
    { id: 'chat', icon: 'chat', title: 'Чат' },
    { id: 'combat', icon: 'swords', title: 'Бой' },
    { id: 'scenes', icon: 'map', title: 'Сцены', master: true },
    { id: 'actors', icon: 'users', title: 'Персонажи', short: 'Персонажи' },
    { id: 'items', icon: 'bag', title: 'Предметы' },
    { id: 'journal', icon: 'book', title: 'Журнал' },
    { id: 'tables', icon: 'dice', title: 'Таблицы', master: true },
    { id: 'sound', icon: 'music', title: 'Звук' },
    { id: 'compendium', icon: 'box', title: 'Компендиумы', short: 'Компенд.' },
    { id: 'settings', icon: 'gear', title: 'Настройки' },
  ]
  const tabs = $derived(TABS.filter((t) => isMaster || !t.master))
  const current = $derived(tabs.find((t) => t.id === ui.tab) ?? tabs[0])
  $effect(() => {
    if (current.id !== ui.tab) ui.tab = current.id
  })

  // Оглавление вики нужно журналу, предметам и компендию.
  $effect(() => {
    if ((['items', 'journal', 'compendium'].includes(current.id) || (current.id === 'actors' && isMaster)) && !table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  const JOURNAL = [['articles', 'Статьи'], ['quests', 'Задания'], ['notes', 'Заметки группы'], ['shown', 'Показанное']] as const
  /** Что открыто в журнале. */
  let view = $state<(typeof JOURNAL)[number][0]>('articles')
  let query = $state('')
  /** Статья журнала, которую мастер собирается удалить (второй щелчок подтверждает). */
  let dropArticle = $state('')
  $effect(() => {
    void current.id
    query = ''
  })
  const norm = (s: string) => s.toLowerCase().replaceAll('ё', 'е')
  const match = (a: ArticleMeta) => !query || norm(`${both(a.title)} ${both(a.subtitle)}`).includes(norm(query))
  const catalog = $derived(table.wikiCatalog ?? [])
  /** Предметы мира — в папках мастера, справочник системы — в своих папках. */
  const items = $derived<CatalogEntry[]>(catalog.filter((a) => a.inventoryItem).map((a) => ({
    id: a.id, name: a.title, sub: a.subtitle, folder: a.folder ?? null,
    group: a.id.startsWith('world/') ? undefined : a.id.startsWith('magic/') ? 'Магические предметы SRD' : 'Снаряжение SRD',
  })))

  type ActorEntry = CatalogEntry & { kind: 'hero' | 'template' | 'monster'; ref: string; color: string; portrait?: Portrait | null }
  /** Герои (видят все) и заготовки токенов мастера; id с приставкой — они из разных каталогов. */
  const actors = $derived<ActorEntry[]>([
    ...table.heroes.map((h) => ({
      id: `hero:${h.id}`, ref: h.id, kind: 'hero' as const, name: h.name, color: h.color, folder: h.folder ?? null,
      sub: `${h.line || '—'} · ${h.owner ? table.playerName(h.owner) : 'у мастера'}${h.draft ? ' · черновик' : !h.approved ? ' · ждёт подтверждения' : ''}`,
    })),
    ...(isMaster ? table.templates.map((t) => ({
      id: `tpl:${t.id}`, ref: t.id, kind: 'template' as const, name: t.name, color: t.color, folder: t.folder ?? null,
      sub: t.note || (t.npc?.resources?.hp ? `НПЦ · хиты ${t.npc.resources.hp.max}` : `заготовка ${t.size}×${t.size}`), portrait: npcPortrait(t),
    })) : []),
    // Бестиарий SRD — неподвижной папкой, только у мастера.
    ...(isMaster ? catalog.filter((a) => a.id.startsWith('monster/')).map((a) => ({
      id: a.id, ref: a.id.slice('monster/'.length), kind: 'monster' as const, name: a.title, color: '#5a1f18',
      sub: a.subtitle, group: 'Бестиарий SRD',
    })) : []),
  ])

  function file(id: string, folder: string | null) {
    const e = actors.find((x) => x.id === id)
    if (e) link.send({ type: 'setFolder', catalog: e.kind === 'hero' ? 'actors' : 'templates', id: e.ref, folder })
  }

  function openActor(e: ActorEntry) {
    if (e.kind === 'template') return onTemplate(e.ref)
    if (e.kind === 'monster') return onArticle(e.id)
    const full = table.character(e.ref)
    if (!full) return table.flash('Лист видит владелец и мастер.')
    onSheet(e.ref)
  }

  function dragActorEntry(ev: DragEvent, e: ActorEntry) {
    if (e.kind === 'template') ev.dataTransfer?.setData(TEMPLATE_MIME, e.ref)
    else if (e.kind === 'monster') ev.dataTransfer?.setData(MONSTER_MIME, e.ref)
    else dragActor(ev, e.ref)
  }
  const worldIds = new Set(WORLD_SECTIONS.map((s) => s.id))
  const journal = $derived(catalog.filter((a) => !a.pack && worldIds.has(a.section) && match(a)))

  const lib = $derived(table.library)
  const unread = $state({ n: 0, seen: 0 })
  $effect(() => {
    const n = table.chat.length
    if (current.id === 'chat' && !ui.collapsed) unread.seen = n
    unread.n = n
  })
</script>

{#snippet volumeControls()}
  <button class="b sm" data-sound-control class:primary={sound.ready && !sound.muted} onclick={sound.toggle}>
    <Icon name="sound" size={14} />{sound.ready && !sound.muted ? 'Выключить звук' : 'Включить звук'}
  </button>
  <label class="vol">Громкость · {Math.round(sound.volume * 100)}%
    <input type="range" min="0" max="100" step="5" value={Math.round(sound.volume * 100)}
      oninput={(e) => sound.setVolume(e.currentTarget.valueAsNumber / 100)} aria-label="Громкость" />
  </label>
{/snippet}

<aside class="sidebar" class:collapsed={ui.collapsed} aria-label="Боковая панель">
  <div class="tabs" class:labeled={ui.tabLabels && !ui.collapsed} role="tablist">
    {#each tabs as t (t.id)}
      <button role="tab" data-tour={ui.collapsed || current.id !== t.id ? `tab-${t.id}` : undefined} class:on={current.id === t.id && !ui.collapsed} aria-selected={current.id === t.id} title={t.title} aria-label={t.title}
        onclick={() => { if (ui.collapsed) ui.collapsed = false; ui.tab = t.id }}>
        <Icon name={t.icon} size={16} />
        {#if ui.tabLabels && !ui.collapsed}<span class="tl">{t.short ?? t.title}</span>{/if}
        {#if t.id === 'chat' && unread.n > unread.seen && current.id !== 'chat'}<i class="dot"></i>{/if}
        {#if t.id === 'combat' && table.combat}<i class="dot"></i>{/if}
      </button>
    {/each}
    <button class="fold" onclick={() => (ui.collapsed = !ui.collapsed)} title={ui.collapsed ? 'Развернуть панель' : 'Свернуть панель'} aria-label={ui.collapsed ? 'Развернуть панель' : 'Свернуть панель'}>
      <Icon name={ui.collapsed ? 'chev' : 'chevr'} size={14} />
    </button>
  </div>

  {#if !ui.collapsed}
    <div class="content">
      <header><h3>{current.title}</h3>{#if current.id === 'chat' && onRecap}<button class="b sm" onclick={onRecap} title="Черновик итогов сессии по записям летописи">Итоги</button>{/if}</header>

      {#if current.id === 'chat'}
        <div class="chat">
          <Chronicle {table} {link} bind:audience {target} onArticle={(id) => onArticle(id)} />
          <DiceTray {link} {audience} />
        </div>

      {:else if current.id === 'combat'}
        <CombatTab {table} {link} {isMaster} onSelect={onSelectToken} onView={master ? (id) => master.view(id) : undefined} />

      {:else if current.id === 'scenes' && isMaster && lib && master}
        <ScenesTab {table} {link} {master} {lib} {onScene} />

      {:else if current.id === 'actors'}
        <Catalog entries={actors} label="Поиск персонажа" filing={isMaster} empty="Персонажей пока нет."
          onFile={(id, folder) => file(id, folder)} onOpen={openActor} onDrag={dragActorEntry}>
          {#snippet tools()}
            <button class="b sm" onclick={onHeroes} >{isMaster ? 'Герои' : 'Выбрать героя'}</button>
            {#if isMaster && onNpc}<button class="b sm" onclick={onNpc} title="Новый НПЦ: из бестиария, торговец, сюжетный персонаж">НПЦ</button>{/if}
            {#if isMaster && onRandomNpc}<button class="b sm" onclick={onRandomNpc} title="Имя, внешность и черта одним нажатием">Случайный НПЦ</button>{/if}
            {#if onParty}<button class="b sm" onclick={onParty} title={isMaster ? 'Все герои и общая сумка' : 'Общая сумка группы'}>Группа</button>{/if}
            {#if isMaster && onEncounter}<button class="b sm" onclick={onEncounter} title="Собрать, сохранить и поставить встречу">Встречи</button>{/if}
          {/snippet}
          {#snippet row(e)}
            {#if e.kind === 'hero'}
              {@const h = table.heroes.find((x) => x.id === e.ref)}
              {#if h}<Medallion portrait={h.portrait} color={h.color} name={h.name} {link} size={32} />{/if}
            {:else if e.kind === 'template' && e.portrait}
              <Medallion portrait={e.portrait} color={e.color} name={e.name} {link} size={32} />
            {:else if e.kind === 'monster' && (table.monsterArt[e.ref] || wikiArtUrl(e.id))}
              {@const own = table.monsterArt[e.ref]}
              {#if own}{#await link.mediaUrl(own) then src}<img class="av img" {src} alt="" />{/await}
              {:else}<img class="av img" src={wikiArtUrl(e.id)} alt="" />{/if}
            {:else}
              <span class="av tpl" style="background:{e.color}">{(e.name.trim()[0] ?? '?').toUpperCase()}</span>
            {/if}
            <span class="nm">{e.name}<small>{e.sub}</small></span>
          {/snippet}
        </Catalog>
        <p class="hint pad">{isMaster ? 'Щелчок — открыть карточку. На карту ставится только перетаскиванием: героя, НПЦ или существо из бестиария; героя — в хотбар; на папку — разложить.' : 'Перетащите героя в хотбар, чтобы открывать лист одной клавишей.'}</p>

      {:else if current.id === 'items'}
        <Catalog entries={items} label="Поиск предмета" filing={isMaster} empty={table.wikiCatalog ? 'Предметов пока нет.' : 'Загружаем…'}
          onFile={(id, folder) => link.send({ type: 'setFolder', catalog: 'items', id, folder })}
          onOpen={(e) => onArticle(e.id, 'item')} onDrag={isMaster ? (ev, e) => dragItem(ev, e.id) : undefined}>
          {#snippet tools()}
            {#if isMaster}<button class="b sm" onclick={onWiki} title="Новый предмет — статьёй в вики">+ Создать</button>{/if}
            {#if onRecipes}<button class="b sm" onclick={onRecipes} title="Книга рецептов">Рецепты</button>{/if}
          {/snippet}
          {#snippet row(e)}
            <span class="av"><Icon name="bag" size={16} /></span>
            <span class="nm">{e.name}<small>{e.sub}</small></span>
          {/snippet}
        </Catalog>
        <p class="hint pad">Перетащите предмет на лист персонажа или в хотбар.</p>

      {:else if current.id === 'journal'}
        <div class="views" role="tablist">
          {#each JOURNAL as [id, name] (id)}
            <button class="b sm" class:on={view === id} role="tab" aria-selected={view === id} onclick={() => (view = id)}>{name}</button>
          {/each}
        </div>
        {#if view === 'quests'}
          <div class="scroll"><QuestsPanel {table} {link} {isMaster} onOpen={onQuest} /></div>
        {:else if view === 'notes'}
          <div class="scroll"><NotesPanel {table} {link} /></div>
        {:else if view === 'shown'}
          <div class="scroll"><HandoutsPanel {table} {link} {isMaster} onOpen={onHandout} /></div>
        {:else}
        <div class="search">
          <input class="f" placeholder="Поиск в журнале" bind:value={query} aria-label="Поиск в журнале" />
          {#if isMaster}<button class="b sm" onclick={onWiki} title="Новая статья — в вики">Новая</button>{/if}
        </div>
        <div class="scroll">
          {#each WORLD_SECTIONS as s (s.id)}
            {@const list = journal.filter((a) => a.section === s.id)}
            {#if list.length}
              <div class="folder"><Icon name={s.icon} size={14} />{s.name}</div>
              {#each list as a (a.id)}
                <div class="jrow">
                  <button class="item lnk" onclick={() => onArticle(a.id)}>
                    <span class="nm"><span translate="no">{a.title}</span><small>{a.subtitle || a.summary}</small></span>
                    {#if isMaster && !a.visible}<span class="badge">скрыта</span>{/if}
                  </button>
                  {#if isMaster}
                    {#if dropArticle === a.id}
                      <button class="b sm ember" onclick={() => { link.send({ type: 'wikiDelete', id: a.id }); dropArticle = '' }} title="Удалить статью навсегда">Удалить?</button>
                    {:else}
                      <button class="b sq ghost" onclick={() => (dropArticle = a.id)} title="Удалить статью" aria-label="Удалить «{a.title}»"><Icon name="trash" size={13} /></button>
                    {/if}
                  {/if}
                </div>
              {/each}
            {/if}
          {/each}
          {#if !journal.length}<p class="empty">{query ? 'Ничего не нашлось.' : 'Журнал пуст. Статьи мира пишутся в вики.'}</p>{/if}
        </div>
        {/if}

      {:else if current.id === 'tables' && isMaster}
        <RollTables {table} {link} />

      {:else if current.id === 'sound'}
        <div class="scroll">
          {@render volumeControls()}
          {#if isMaster && master && table.scene}
            <AtmospherePanel only="sound" scene={table.scene} lights={table.lights} walls={table.walls} {link} tab="sound" bind:selectedSource
              roster={table.roster} reports={table.playbackReports}
              onChange={(patch, darkness) => master.actions.setAtmosphere(patch, darkness)}
              onLight={(light, patch) => master.actions.updateLight(light, patch)} onWall={(wall, patch) => master.actions.updateWall(wall, patch)}
              onAudio={sound.audio} onPlace={sound.place} onPreview={sound.preview} previewId={sound.previewId}
              media={table.media} onMedia={onMedia} onUploaded={(asset, name) => label(table, link, asset, name, SOUND_FOLDER)} />
          {:else}
            {#each table.soundMix as t (t.id)}
              <div class="item"><span class="av"><Icon name="music" size={16} /></span><span class="nm">{t.asset.split('/').at(-1)}<small>{t.looping ? 'по кругу' : 'один раз'}</small></span></div>
            {:else}
              <p class="empty">Сейчас тихо.</p>
            {/each}
          {/if}
        </div>

      {:else if current.id === 'compendium'}
        <Compendium {table} {link} {isMaster} {onArticle} {onWiki} {onOwn} />

      {:else if current.id === 'settings'}
        <div class="scroll">
          <div class="folder"><Icon name="user" size={14} />{table.me?.name ?? ''}{isMaster ? ' · мастер' : ''}</div>
          {#if settings}
            <div class="sect">Игра</div>
            <div class="col">{@render settings()}</div>
          {/if}
          <div class="sect">Звук и экран</div>
          <div class="col">
            {@render volumeControls()}
            <label class="check"><input type="checkbox" checked={ui.tabLabels} onchange={(e) => { ui.tabLabels = e.currentTarget.checked; localStorage.setItem('rf.tabLabels', ui.tabLabels ? '1' : '0') }} />Подписи под значками вкладок</label>
            <label class="check"><input type="checkbox" checked={dice3d.on} onchange={(e) => dice3d.set(e.currentTarget.checked)} />Показывать 3D-кубики</label>
            <button class="b sm" onclick={() => { ui.windows.forget(); table.flash('Положения окон сброшены.') }}><Icon name="window" size={14} />Сбросить положения окон</button>
            <button class="b sm" onclick={onHelp}>Горячие клавиши (?)</button>
            {#if onTour}<button class="b sm" onclick={onTour}>Знакомство со столом</button>{/if}
            {#if !isMaster}<div class="lang">Язык <LangSwitch /></div>{/if}
          </div>
          {#if isMaster}
            <div class="sect">Мир</div>
            <div class="col">
              <button class="b sm" onclick={onSettings}><Icon name="gear" size={14} />Настроить параметры</button>
            </div>
          {/if}
          {#if !isMaster && onBoundaries}
            <div class="sect">Безопасность</div>
            <div class="col"><button class="b sm" onclick={onBoundaries} title="Темы, которых не будет в игре или которые останутся за кадром">Границы и вуали</button></div>
          {/if}
          {#if footer}<div class="col exit">{@render footer()}</div>{/if}
        </div>
      {/if}
    </div>
  {/if}
</aside>

<style>
  .sidebar { position: absolute; right: 0; top: 0; bottom: 0; width: 310px; z-index: 30; display: flex; flex-direction: column; pointer-events: auto;
    background: var(--panel); border-left: 1px solid var(--line); box-shadow: -4px 0 12px #0008; }
  .sidebar.collapsed { width: 38px; bottom: auto; border-bottom: 1px solid var(--line); border-radius: 0 0 0 5px; }
  .tabs { display: flex; flex-wrap: wrap; gap: 2px; padding: 4px; border-bottom: 1px solid var(--line); background: #0006; }
  .collapsed .tabs { flex-direction: column; border-bottom: 0; }
  .tabs.labeled button:not(.fold) { flex: 1 0 58px; }
  .tabs button .tl { font: 9.5px/1 var(--sans); white-space: nowrap; max-width: 100%; overflow: hidden; text-overflow: ellipsis; }
  .tabs button:has(.tl) { height: 40px; grid-template-rows: auto auto; gap: 2px; align-content: center; }
  .tabs button { flex: 1 0 22px; height: 28px; display: grid; place-items: center; background: none; border: 1px solid transparent; border-radius: 4px; color: var(--dim); cursor: pointer; position: relative; padding: 0; }
  .tabs button:hover { color: var(--text); }
  .tabs button.on { color: #fff; border-color: var(--accent); background: #ff640018; }
  .tabs .fold { flex: 0 0 22px; }
  .dot { position: absolute; right: 2px; top: 2px; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); }
  .content { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  header { display: flex; align-items: center; padding: 8px 10px 6px; border-bottom: 1px solid var(--line); }
  .views { display: flex; padding: 6px 8px 2px; }
  .views .b { flex: 1 1 auto; padding: 0 5px; border-radius: 0; margin-left: -1px; }
  .views .b:first-child { border-radius: 4px 0 0 4px; }
  .views .b:last-child { border-radius: 0 4px 4px 0; }
  h3 { flex: 1; margin: 0; font: 600 15px var(--serif); letter-spacing: .5px; text-transform: uppercase; color: var(--brass); }
  .chat { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .chat :global(.chronicle) { flex: 1; min-height: 0; }
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .search { display: flex; gap: 4px; padding: 6px 8px; }
  .search .f { flex: 1; min-width: 0; }
  .folder { margin: 8px 0 2px; padding: 3px 6px; background: #ffffff0d; border-left: 3px solid var(--brass); font-weight: 600; display: flex; gap: 6px; align-items: center; }
  .item { display: flex; align-items: center; gap: 8px; padding: 4px 6px; border-radius: 4px; width: 100%; }
  .lnk { background: none; border: 0; color: var(--text); text-align: left; cursor: pointer; display: flex; align-items: center; gap: 8px; flex: 1; min-width: 0; padding: 4px 6px; font: inherit; }
  .item.lnk:hover { background: #ffffff10; }
  .lnk:disabled { cursor: default; opacity: .7; }
  .av.img { object-fit: cover; padding: 0; }
  .av { width: 32px; height: 32px; border-radius: 4px; border: 1px solid var(--line); background: #333; display: grid; place-items: center; flex: none; color: var(--brass); }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .nm small { display: block; color: var(--dim); font-size: 11.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .badge { font-size: 11px; padding: 0 6px; border-radius: 9px; background: #ffffff14; color: var(--dim); white-space: nowrap; }
  .empty { color: var(--dim); text-align: center; margin: 20px 0; }
  .hint { color: var(--dim); font-size: 12px; margin: 4px 2px; }
  .hint.pad { padding: 0 10px 6px; margin: 0; }
  .tpl { color: #f3e5c8; font: 700 15px var(--serif); border-radius: 50%; }
  .lang { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  .check { display: flex; align-items: center; gap: 8px; font-size: 13px; cursor: pointer; }
  .vol { display: grid; gap: 3px; font-size: 12.5px; color: var(--dim); }
  .vol input { width: 100%; accent-color: var(--brass); }
  .jrow { display: flex; align-items: center; gap: 4px; }
  .jrow .item { flex: 1; min-width: 0; }
  .col { display: flex; flex-direction: column; gap: 6px; padding: 6px 2px; }
  .sect { margin: 10px 2px 0; font: 600 11px var(--sans); letter-spacing: .8px; text-transform: uppercase; color: var(--brass); border-bottom: 1px solid var(--line); padding-bottom: 3px; }
  .col.exit { margin-top: 18px; border-top: 1px solid var(--line); padding-top: 10px; }
  @media (max-width: 900px) { .sidebar:not(.collapsed) { width: min(310px, 80vw); } }
</style>
