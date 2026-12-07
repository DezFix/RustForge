<!-- Боковая панель справа (как в Foundry): вкладки чата, боя, сцен, персонажей,
     предметов, журнала, таблиц, звука, компендиумов и настроек. Сворачивается
     в узкую колонку. Игрок не видит вкладок мастера. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon, { type IconName } from '../../ui/Icon.svelte'
  import Medallion from '../../hero/Medallion.svelte'
  import Chronicle from '../Chronicle.svelte'
  import DiceTray from '../DiceTray.svelte'
  import LibraryPanel from '../LibraryPanel.svelte'
  import AtmospherePanel from '../AtmospherePanel.svelte'
  import type { AudienceChoice } from '../audience'
  import type { Token } from '../../protocol/Token'
  import type { AudioTrack } from '../../protocol/AudioTrack'
  import type { AudioAction } from '../../protocol/AudioAction'
  import type { ArticleMeta } from '../../protocol/ArticleMeta'
  import type { WikiSection } from '../../protocol/WikiSection'
  import { SECTIONS, WORLD_SECTIONS } from '../../wiki/sections'
  import type { TableLink, TableState } from '../state.svelte'
  import type { MasterCtl } from '../TableScreen.svelte'
  import type { SideTab, TableUi } from '../ui.svelte'
  import CombatTab from './CombatTab.svelte'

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
    onWiki,
    onScene,
    onTemplate,
    onSelectToken,
    onModules,
    onHelp,
    settings,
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
      toggle: () => void
      audio: (a: AudioAction) => void
      place: (t: AudioTrack) => void
      preview: (t?: AudioTrack) => void
    }
    onSheet: (hero: string) => void
    onArticle: (id: string, kind?: 'article' | 'item') => void
    /** Список героев, конструктор. */
    onHeroes: () => void
    /** Полная вики (поиск, правка). */
    onWiki: () => void
    /** Настройки сцены (окно). */
    onScene: () => void
    onTemplate: (id: string) => void
    onSelectToken: (id: string) => void
    onModules: () => void
    onHelp: () => void
    /** Кнопки приложения во вкладке настроек (врата, выход). */
    settings?: Snippet
    selectedSource?: string
  } = $props()

  const isMaster = $derived(!!master && (table.me?.isMaster ?? false))
  let audience = $state<AudienceChoice>({ mode: 'public', to: '' })

  const TABS: { id: SideTab; icon: IconName; title: string; master?: boolean }[] = [
    { id: 'chat', icon: 'chat', title: 'Чат' },
    { id: 'combat', icon: 'swords', title: 'Бой' },
    { id: 'scenes', icon: 'map', title: 'Сцены', master: true },
    { id: 'actors', icon: 'users', title: 'Персонажи' },
    { id: 'items', icon: 'bag', title: 'Предметы' },
    { id: 'journal', icon: 'book', title: 'Журнал' },
    { id: 'tables', icon: 'table', title: 'Таблицы', master: true },
    { id: 'sound', icon: 'music', title: 'Звук' },
    { id: 'compendium', icon: 'box', title: 'Компендиумы' },
    { id: 'settings', icon: 'gear', title: 'Настройки' },
  ]
  const tabs = $derived(TABS.filter((t) => isMaster || !t.master))
  const current = $derived(tabs.find((t) => t.id === ui.tab) ?? tabs[0])
  $effect(() => {
    if (current.id !== ui.tab) ui.tab = current.id
  })

  // Оглавление вики нужно журналу, предметам и компендию.
  $effect(() => {
    if (['items', 'journal', 'compendium'].includes(current.id) && !table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  let query = $state('')
  let section = $state<WikiSection | null>(null)
  $effect(() => {
    void current.id
    query = ''
    section = null
  })
  const norm = (s: string) => s.toLowerCase().replaceAll('ё', 'е')
  const match = (a: ArticleMeta) => !query || norm(`${a.title} ${a.subtitle}`).includes(norm(query))
  const catalog = $derived(table.wikiCatalog ?? [])
  const items = $derived(catalog.filter((a) => a.inventoryItem && match(a)).slice(0, 200))
  const worldIds = new Set(WORLD_SECTIONS.map((s) => s.id))
  const journal = $derived(catalog.filter((a) => worldIds.has(a.section) && match(a)))
  const compendium = $derived(section ? catalog.filter((a) => a.section === section && match(a)).slice(0, 300) : [])
  const count = (id: WikiSection) => catalog.filter((a) => a.section === id).length

  const lib = $derived(table.library)
  const unread = $state({ n: 0, seen: 0 })
  $effect(() => {
    const n = table.chat.length
    if (current.id === 'chat' && !ui.collapsed) unread.seen = n
    unread.n = n
  })
</script>

<aside class="sidebar" class:collapsed={ui.collapsed} aria-label="Боковая панель">
  <div class="tabs" role="tablist">
    {#each tabs as t (t.id)}
      <button role="tab" class:on={current.id === t.id && !ui.collapsed} aria-selected={current.id === t.id} title={t.title} aria-label={t.title}
        onclick={() => { if (ui.collapsed) ui.collapsed = false; ui.tab = t.id }}>
        <Icon name={t.icon} size={16} />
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
      <header><h3>{current.title}</h3></header>

      {#if current.id === 'chat'}
        <div class="chat">
          <Chronicle {table} {link} bind:audience {target} />
          <DiceTray {link} {audience} />
        </div>

      {:else if current.id === 'combat'}
        <CombatTab {table} {link} {isMaster} onSelect={onSelectToken} />

      {:else if current.id === 'scenes' && isMaster && lib && master}
        <div class="scroll">
          <button class="b sm wide" onclick={onScene}><Icon name="gear" size={14} />Настройки этой сцены</button>
          {#each lib.campaigns as c (c.id)}
            <div class="folder"><Icon name="map" size={14} />{c.name}</div>
            {#each lib.scenes.filter((s) => s.campaignId === c.id) as s (s.id)}
              <div class="item" class:cur={s.id === table.scene?.id}>
                <button class="lnk" onclick={() => master.view(s.id)}>
                  <span class="av"><Icon name={s.mapKind === 'world' ? 'map' : 'grid'} size={16} /></span>
                  <span class="nm">{s.name}<small>{s.mapKind === 'world' ? 'карта мира' : `${s.tokens} ток.`}{s.id === lib.activeSceneId ? ' · игроки здесь' : ''}</small></span>
                </button>
                {#if s.id !== lib.activeSceneId}
                  <button class="b sm ghost sq" onclick={() => link.send({ type: 'setActiveScene', sceneId: s.id })} title="Перевести игроков сюда" aria-label="Перевести игроков сюда"><Icon name="broadcast" size={14} /></button>
                {:else}<span class="badge sys">у игроков</span>{/if}
              </div>
            {/each}
          {/each}
        </div>

      {:else if current.id === 'actors'}
        <div class="scroll">
          <div class="folder"><Icon name="users" size={14} />Герои<span class="sp"></span><button class="b sm" onclick={onHeroes}>{isMaster ? 'Все герои' : 'Мои герои'}</button></div>
          {#each table.heroes as h (h.id)}
            {@const full = table.character(h.id)}
            <button class="item lnk" disabled={!full || full.draft} onclick={() => onSheet(h.id)} title={full ? 'Открыть лист' : 'Лист видит владелец и мастер'}>
              <Medallion portrait={h.portrait} color={h.color} name={h.name} {link} size={32} />
              <span class="nm">{h.name}<small>{h.line || '—'} · {h.owner ? table.playerName(h.owner) : 'у мастера'}{h.draft ? ' · черновик' : ''}</small></span>
            </button>
          {:else}
            <p class="empty">Героев пока нет.</p>
          {/each}
          {#if isMaster}
            <div class="folder"><Icon name="token" size={14} />Заготовки токенов</div>
            <p class="hint">Перетащите заготовку на карту.</p>
            <LibraryPanel {table} {link} onPlace={onTemplate} />
          {/if}
        </div>

      {:else if current.id === 'items'}
        <div class="search"><input class="f" placeholder="Поиск предмета" bind:value={query} aria-label="Поиск предмета" /></div>
        <div class="scroll">
          {#each items as a (a.id)}
            <button class="item lnk" onclick={() => onArticle(a.id, 'item')}>
              <span class="av"><Icon name="bag" size={16} /></span>
              <span class="nm">{a.title}<small>{a.subtitle}</small></span>
            </button>
          {:else}
            <p class="empty">{table.wikiCatalog ? 'Ничего не нашлось.' : 'Загружаем…'}</p>
          {/each}
        </div>

      {:else if current.id === 'journal'}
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
                <button class="item lnk" onclick={() => onArticle(a.id)}>
                  <span class="nm">{a.title}<small>{a.subtitle || a.summary}</small></span>
                  {#if isMaster && !a.visible}<span class="badge">скрыта</span>{/if}
                </button>
              {/each}
            {/if}
          {/each}
          {#if !journal.length}<p class="empty">{query ? 'Ничего не нашлось.' : 'Журнал пуст. Статьи мира пишутся в вики.'}</p>{/if}
        </div>

      {:else if current.id === 'tables' && isMaster}
        <div class="scroll">
          <p class="hint">Таблицы случайных событий (бросок по таблице в чат) придут на этапе 20 плана. Пока случайные встречи настраиваются на карте мира, а броски — в чате.</p>
          <div class="folder"><Icon name="dice" size={14} />Быстрые броски</div>
          {#each [['d20', '1d20'], ['d100', '1d100'], ['Погода, d8', '1d8'], ['Встреча, d12', '1d12']] as [label, f] (label)}
            <button class="item lnk" onclick={() => link.send({ type: 'roll', formula: f, label, audience: { kind: 'master' } })}>
              <span class="av"><Icon name="dice" size={16} /></span><span class="nm">{label}<small>тайно, только мастеру</small></span>
            </button>
          {/each}
        </div>

      {:else if current.id === 'sound'}
        <div class="scroll">
          <div class="row">
            <button class="b sm" class:primary={sound.ready && !sound.muted} onclick={sound.toggle}>
              <Icon name="sound" size={14} />{!sound.ready ? 'Включить звук' : sound.muted ? 'Звук выключен' : 'Звук включён'}
            </button>
          </div>
          {#if isMaster && master && table.scene}
            <AtmospherePanel scene={table.scene} lights={table.lights} walls={table.walls} {link} tab="sound" bind:selectedSource
              roster={table.roster} reports={table.playbackReports}
              onClose={() => (ui.tab = 'chat')} onChange={(patch, darkness) => master.actions.setAtmosphere(patch, darkness)}
              onLight={(light, patch) => master.actions.updateLight(light, patch)} onWall={(wall, patch) => master.actions.updateWall(wall, patch)}
              onAudio={sound.audio} onPlace={sound.place} onPreview={sound.preview} previewId={sound.previewId} />
          {:else}
            {#each table.soundMix as t (t.id)}
              <div class="item"><span class="av"><Icon name="music" size={16} /></span><span class="nm">{t.asset.split('/').at(-1)}<small>{t.looping ? 'по кругу' : 'один раз'}</small></span></div>
            {:else}
              <p class="empty">Сейчас тихо.</p>
            {/each}
          {/if}
        </div>

      {:else if current.id === 'compendium'}
        <div class="search">
          {#if section}<button class="b sm ghost" onclick={() => (section = null)}><Icon name="back" size={14} /></button>{/if}
          <input class="f" placeholder="Поиск" bind:value={query} aria-label="Поиск в компендиуме" />
          <button class="b sm" onclick={onWiki} title="Полная вики: поиск со словоформами, фильтры (K)">Вики</button>
        </div>
        <div class="scroll">
          {#if !section}
            <div class="folder"><Icon name="box" size={14} />SRD 5.2 (CC‑BY‑4.0)</div>
            {#each SECTIONS as s (s.id)}
              <button class="item lnk" onclick={() => (section = s.id)}>
                <span class="av"><Icon name={s.icon} size={16} /></span><span class="nm">{s.name}</span><span class="badge">{count(s.id)}</span>
              </button>
            {/each}
          {:else}
            {#each compendium as a (a.id)}
              <button class="item lnk" onclick={() => onArticle(a.id, a.inventoryItem ? 'item' : 'article')}>
                <span class="nm">{a.title}<small>{a.subtitle}</small></span>
              </button>
            {:else}
              <p class="empty">Ничего не нашлось.</p>
            {/each}
          {/if}
        </div>

      {:else if current.id === 'settings'}
        <div class="scroll">
          <div class="folder"><Icon name="user" size={14} />{table.me?.name ?? ''}{isMaster ? ' · мастер' : ''}</div>
          <div class="col">
            {@render settings?.()}
            <button class="b sm" onclick={sound.toggle}><Icon name="sound" size={14} />{sound.ready && !sound.muted ? 'Выключить звук' : 'Включить звук'}</button>
            <button class="b sm" onclick={() => { ui.windows.forget(); table.flash('Положения окон сброшены.') }}><Icon name="window" size={14} />Сбросить положения окон</button>
            <button class="b sm" onclick={onHelp}>Горячие клавиши (?)</button>
            <button class="b sm" onclick={onModules}><Icon name="box" size={14} />Модули и система</button>
          </div>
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
  .tabs button { flex: 1 0 22px; height: 28px; display: grid; place-items: center; background: none; border: 1px solid transparent; border-radius: 4px; color: var(--dim); cursor: pointer; position: relative; padding: 0; }
  .tabs button:hover { color: var(--text); }
  .tabs button.on { color: #fff; border-color: var(--accent); background: #ff640018; }
  .tabs .fold { flex: 0 0 22px; }
  .dot { position: absolute; right: 2px; top: 2px; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); }
  .content { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  header { padding: 8px 10px 6px; border-bottom: 1px solid var(--line); }
  h3 { margin: 0; font: 600 15px var(--serif); letter-spacing: .5px; text-transform: uppercase; color: var(--brass); }
  .chat { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .chat :global(.chronicle) { flex: 1; min-height: 0; }
  .scroll { flex: 1; overflow: auto; padding: 6px 8px; }
  .search { display: flex; gap: 4px; padding: 6px 8px; }
  .search .f { flex: 1; min-width: 0; }
  .folder { margin: 8px 0 2px; padding: 3px 6px; background: #ffffff0d; border-left: 3px solid var(--brass); font-weight: 600; display: flex; gap: 6px; align-items: center; }
  .folder .sp { flex: 1; }
  .item { display: flex; align-items: center; gap: 8px; padding: 4px 6px; border-radius: 4px; width: 100%; }
  .item.cur { background: #ff640012; }
  .lnk { background: none; border: 0; color: var(--text); text-align: left; cursor: pointer; display: flex; align-items: center; gap: 8px; flex: 1; min-width: 0; padding: 4px 6px; font: inherit; }
  .item.lnk:hover, .item .lnk:hover { background: #ffffff10; }
  .item .lnk { padding: 0; }
  .lnk:disabled { cursor: default; opacity: .7; }
  .av { width: 32px; height: 32px; border-radius: 4px; border: 1px solid var(--line); background: #333; display: grid; place-items: center; flex: none; color: var(--brass); }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .nm small { display: block; color: var(--dim); font-size: 11.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .badge { font-size: 11px; padding: 0 6px; border-radius: 9px; background: #ffffff14; color: var(--dim); white-space: nowrap; }
  .badge.sys { background: #ff640022; color: #ffb27a; }
  .empty { color: var(--dim); text-align: center; margin: 20px 0; }
  .hint { color: var(--dim); font-size: 12px; margin: 4px 2px; }
  .wide { width: 100%; }
  .row { display: flex; gap: 4px; margin-bottom: 6px; }
  .col { display: flex; flex-direction: column; gap: 6px; padding: 6px 2px; }
  @media (max-width: 900px) { .sidebar:not(.collapsed) { width: min(310px, 80vw); } }
</style>
