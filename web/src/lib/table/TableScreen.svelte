<!-- Экран стола (раскладка Foundry): доска на весь экран; сверху слева вкладки сцен,
     слева слои и инструменты, справа боковая панель, снизу игроки и хотбар,
     поверх — плавающие окна и HUD токена. Общий для мастера и игрока. -->
<script lang="ts" module>
  import { fill } from '../sheet/layout'
  import type { Intent } from '../intent'
  import type { PlacedArea } from '../protocol/PlacedArea'
  import { chestOf, lockOf, shopOf } from '../economy/data'
  import LockFields from '../economy/LockFields.svelte'
  import LockPanel from '../economy/LockPanel.svelte'
  import type { MapImage } from '../protocol/MapImage'
  import type { History } from './history.svelte'
  import type { MasterActions } from './actions'

  /** Возможности мастера, которых нет у игрока. */
  export interface MasterCtl {
    history: History
    actions: MasterActions
    /** Загрузить картинку; со `sceneId` — сразу картой этой сцены. */
    upload(file: File, sceneId?: string): Promise<MapImage | null>
    /** Показать у себя другую сцену. */
    view(sceneId: string): void
  }
</script>

<script lang="ts">
  import { tr } from '../i18n/screen'
  import { untrack, type Snippet } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import AppWindow from '../ui/AppWindow.svelte'
  import type { Encounter } from '../protocol/Encounter'
  import type { Handout } from '../protocol/Handout'
  import EncountersWindow from '../campaign/EncountersWindow.svelte'
  import QuestWindow from '../campaign/QuestWindow.svelte'
  import RecapWindow from '../campaign/RecapWindow.svelte'
  import ShowDialog from '../campaign/ShowDialog.svelte'
  import { gathered } from '../campaign/group'
  import { shownTo } from '../campaign/players'
  import { throughEyes } from './eyes'
  import LevelUp from '../hero/LevelUp.svelte'
  import Medallion from '../hero/Medallion.svelte'
  import Board, { type Cell, type ScreenRect, type Selection, type Tool } from './Board.svelte'
  import WallProps from './WallProps.svelte'
  import MechanismProps from './MechanismProps.svelte'
  import ZoneProps from './ZoneProps.svelte'
  import ZoneRuleEditor, { ZONE_RULES } from '../economy/ZoneRuleEditor.svelte'
  import type { Zone } from '../protocol/Zone'
  import { cardHolds, passVerb, stands, zoneDraft } from './zones'
  import TrapEditor from '../economy/TrapEditor.svelte'
  import type { Mechanism } from '../protocol/Mechanism'
  import type { Note } from '../protocol/Note'
  import type { MechanismKind } from '../protocol/MechanismKind'
  import { lifeStatus } from './battle'
  import type { Wall } from '../protocol/Wall'
  import type { Token } from '../protocol/Token'
  import type { Area } from '../protocol/Area'
  import ItemProps from './ItemProps.svelte'
  import LayersPanel from './LayersPanel.svelte'
  import MediaWindow from './media/MediaWindow.svelte'
  import { isVideo, type MediaPick } from './media/media'
  import type { MediaFile } from '../protocol/MediaFile'
  import ScenePanel from './ScenePanel.svelte'
  import AtmospherePanel from './AtmospherePanel.svelte'
  import type { AudioTrack } from '../protocol/AudioTrack'
  import TokenProps from './TokenProps.svelte'
  import TokenCombat from './TokenCombat.svelte'
  import EconomyPanel from '../economy/EconomyPanel.svelte'
  import RewardDialog from './RewardDialog.svelte'
  import OwnEditor from '../own/OwnEditor.svelte'
  import OwnList from '../own/OwnList.svelte'
  import type { OwnKind } from '../protocol/dnd5e/OwnKind'
  import RecipesWindow from '../economy/RecipesWindow.svelte'
  import WorldBoard from './WorldBoard.svelte'
  import RestDialog from '../hero/RestDialog.svelte'
  import HeroDesk from '../hero/HeroDesk.svelte'
  import type { HeroView } from '../hero/heroes'
  import HotkeyHelp from './HotkeyHelp.svelte'
  import Tour from '../tour/Tour.svelte'
  import Wiki from '../wiki/Wiki.svelte'
  import ArticlePage from '../wiki/ArticlePage.svelte'
  import type { MonsterToken } from '../protocol/MonsterToken'
  import { cellCenter, fitCells, type Pt } from './grid'
  import type { Grid } from '../protocol/Grid'
  import { newId, type TableLink, type TableState } from './state.svelte'
  import { reader } from '../sheet/reader'
  import { knownSpells, automatedAreas } from './battle'
  import { LAYERS, TableUi, type ToolDef } from './ui.svelte'
  import { Play } from './shell/play.svelte'
  import SceneControls from './shell/SceneControls.svelte'
  import SceneNav from './shell/SceneNav.svelte'
  import PlayersList from './shell/PlayersList.svelte'
  import Hotbar from './shell/Hotbar.svelte'
  import MacroWindow from './shell/MacroWindow.svelte'
  import type { MacroSlot } from './shell/macro'
  import DiceStage from './dice3d/DiceStage.svelte'
  import XCard from './shell/XCard.svelte'
  import BoundariesWindow from './shell/BoundariesWindow.svelte'
  import ReactionCard from './shell/ReactionCard.svelte'
  import Standby from './shell/Standby.svelte'
  import ReadyDialog from './ReadyDialog.svelte'
  import Sidebar from './shell/Sidebar.svelte'
  import PhoneShell, { type PhoneTab } from './shell/PhoneShell.svelte'
  import BoardFx from './board/BoardFx.svelte'
  import SettingsWindow from './shell/SettingsWindow.svelte'
  import TokenHud from './shell/TokenHud.svelte'
  import SoundEngine from './shell/SoundEngine.svelte'
  import RequestDialog from './shell/RequestDialog.svelte'
  import ActionsWindow from './shell/ActionsWindow.svelte'
  import FormsWindow from '../hero/FormsWindow.svelte'
  import RandomNpcWindow from '../hero/RandomNpcWindow.svelte'
  import PartyWindow from '../hero/PartyWindow.svelte'
  import EncounterWindow from '../hero/EncounterWindow.svelte'
  import SheetWindow from './shell/SheetWindow.svelte'
  import ArticleWindow from './shell/ArticleWindow.svelte'
  import { APP_NAME } from '../brand'

  let {
    table,
    link,
    master,
    banner,
    settings: settingsExtra,
    exit,
    desk = $bindable(null),
    heroId = null,
    tour = $bindable('off'),
    gateOpen = false,
    onChoose,
    onPickHero,
  }: {
    table: TableState
    link: TableLink
    master?: MasterCtl
    /** Полоса над доской (например, «связь потеряна»). */
    banner?: Snippet
    /** Кнопки приложения во вкладке «Настройки». */
    settings?: Snippet
    /** Выход из мира — внизу вкладки «Настройки». */
    exit?: Snippet
    /** Стол героев поверх экрана (список, конструктор). */
    desk?: HeroView | null
    /** Герой, которым играет игрок. */
    heroId?: string | null
    /** Обучение: не показывать, предложить, идёт. */
    tour?: 'off' | 'ask' | 'on'
    /** Врата открыты (окно мастера). */
    gateOpen?: boolean
    onPickHero?: () => void
    onChoose?: (id: string) => void
  } = $props()

  const ui = new TableUi()
  const play = $derived(new Play(table, link, ui))
  const isMaster = $derived(!!master && (table.me?.isMaster ?? false))
  /** Слой правки сцены: доска в режиме чертежа (только мастер). */
  const editing = $derived(isMaster && !!ui.layerDef.edit)
  /** Герой, в которого вселился мастер, и каким обзором он пользуется. */
  const possessed = $derived(isMaster ? table.characters.find((c) => c.masterControlled && c.owner) : undefined)
  let masterView = $state(false)
  /** «Как видит герой»: мастер проверяет подготовку сцены глазами игрока. */
  let peekHero = $state<string | null>(null)
  const peekable = $derived(isMaster && table.isActiveScene
    ? table.tokens.filter((t) => t.character && table.hero(t.character)?.owner).map((t) => table.hero(t.character)!).filter((h, i, all) => all.findIndex((x) => x.id === h.id) === i)
    : [])
  function peek(id: string | null) {
    peekHero = id
    link.send({ type: 'peekEyes', hero: id })
  }
  const eyesHero = $derived(!editing && table.eyes?.scene.id === table.scene?.id
    ? (possessed && !masterView ? possessed.id : !possessed && peekHero ? peekHero : null)
    : null)
  // svelte-ignore state_referenced_locally
  const boardTable = throughEyes(table, () => eyesHero)
  let possessedId: string | null | undefined
  $effect(() => {
    const id = possessed?.id ?? null
    if (!table.me || id === possessedId) return
    const first = possessedId === undefined
    possessedId = id
    if (!id || first) return
    untrack(() => {
      masterView = false
      if (editing) setEditing(false)
      const active = table.library?.activeSceneId
      if (active && active !== table.scene?.id) master?.view(active)
      lookAt = id
    })
  })
  /** Вселился — показать и выбрать токен героя, откуда бы ни нажали: с поля,
      из листа или из окна «Отряд». Сцена может прийти чуть позже. */
  let lookAt = $state<string | null>(null)
  $effect(() => {
    if (!lookAt || !board || table.scene?.id !== table.library?.activeSceneId) return
    const t = table.tokens.find((x) => x.character === lookAt)
    if (!t) return
    untrack(() => {
      lookAt = null
      ui.selected = { kind: 'token', id: t.id }
      board?.lookAt(t, ui.collapsed ? 46 : 320)
    })
  })
  /** Вселиться в героя игрока или вернуть его. */
  function possess(hero: string, on = true) {
    link.send({ type: 'setCharacterControl', id: hero, masterControlled: on })
  }
  const tool = $derived<Tool>(ui.tool)
  const isWorld = $derived(table.scene?.mapKind === 'world')
  let board = $state<Board>()
  let sound = $state<SoundEngine>()
  let soundReady = $state(false)
  let muted = $state(false)
  let preview = $state<AudioTrack>()
  let pendingSound = $state<AudioTrack>()
  /** Громкость звука на этом устройстве, 0…1. */
  let volume = $state(1)
  /** Радиус звука, который ставится на карту, футы. */
  let pendingRadius = 30
  let selectedSource = $state('')
  let wikiOpen = $state(false)
  /** Высота списка сцен: он переносится на строки, инструменты слева стоят под ним. */
  let navHeight = $state(0)
  let shownImageUrl = $state<string | null>(null)
  let shownImageClosed = $state(false)
  $effect(() => {
    const asset = table.shownImage?.asset
    shownImageClosed = false
    shownImageUrl = null
    if (!asset) return
    let live = true
    link.mediaUrl(asset).then((url) => {
      if (live) shownImageUrl = url
    }).catch(() => { if (live) shownImageUrl = null })
    return () => { live = false }
  })
  let helpOpen = $state(false)
  /** Сетка из окна сцены до «Применить»: видна на карте. */
  let gridPreview = $state<Grid | null>(null)
  /** Окно макроса хотбара. */
  let macro = $state<{ slot: MacroSlot; save: (s: MacroSlot) => void } | null>(null)
  /** Медиатека в режиме выбора (вместо проводника). */
  let mediaPick = $state<MediaPick | null>(null)
  let groupRest = $state(false)
  let restHero = $state<string | null>(null)
  let hudRect = $state<ScreenRect | null>(null)
  let textAt = $state<{ at: Pt; screen: Pt; text: string } | null>(null)

  $effect(() => ui.windows.setUser(table.me?.id))
  // У игрока слой правки не открывается.
  $effect(() => {
    if (!isMaster && !ui.layerDef.player) ui.setLayer('token')
  })

  /** Мастер открывает сцену сразу в режиме правки или игры. */
  export function setEditing(edit: boolean) {
    ui.setLayer(edit ? 'tiles' : 'token')
  }

  // ---------- выделение ----------
  const selected = $derived(ui.selected)
  const selToken = $derived(selected?.kind === 'token' ? table.tokens.find((t) => t.id === selected.id) : undefined)
  const selObject = $derived(selected?.kind === 'object' ? table.objects.find((o) => o.id === selected.id) : undefined)
  const selNote = $derived(selected?.kind === 'note' ? table.notes.find((n) => n.id === selected.id) : undefined)
  const selWall = $derived(selected?.kind === 'wall' ? table.walls.find((w) => w.id === selected.id) : undefined)
  const selLight = $derived(selected?.kind === 'light' ? table.lights.find((l) => l.id === selected.id) : undefined)
  const selMechanism = $derived(selected?.kind === 'mechanism' ? table.mechanisms.find((m) => m.id === selected.id) : undefined)
  const selZone = $derived(selected?.kind === 'zone' ? table.zones.find((z) => z.id === selected.id) : undefined)
  /** HUD — у выбранного токена в игре. */
  const hudToken = $derived(!editing && selToken && ui.tool === 'select' && !table.areaTemplate && !table.attackPick && !table.summonPick ? selToken : undefined)

  const found = $derived(!!(selToken || selObject || selNote || selWall || selLight || selMechanism || selZone))
  // Выделение пропало (удалили) — сбросить. Только что созданное ещё не пришло от сервера.
  let selSeen = false
  let selKey = ''
  $effect(() => {
    const key = selected ? `${selected.kind}:${selected.id}` : ''
    if (key !== selKey) {
      selKey = key
      selSeen = false
    }
    if (found) selSeen = true
    else if (selected && selSeen) ui.selected = null
  })

  // В слое правки выбранное открывает окно свойств; в игре лавка и сундук — окно торговли.
  // Окно открывается только при смене выделения: «Закрыть» не открывает его снова.
  $effect(() => {
    const s = selected
    const key = s ? `${s.kind}:${s.id}` : ''
    const ed = editing
    // Только что поставленный токен приходит от сервера чуть позже выделения.
    void found
    if (!key) return
    untrack(() => {
      if (ed) {
        const title = s!.kind === 'token' ? `Токен: ${selToken?.name ?? ''}` : s!.kind === 'object' ? (chestOf(selObject) ? 'Сундук' : 'Объект')
          : s!.kind === 'note' ? 'Заметка' : s!.kind === 'wall' ? (selWall?.door ? 'Дверь' : 'Стена') : s!.kind === 'mechanism' ? 'Механизм' : s!.kind === 'zone' ? 'Зона' : 'Свет'
        ui.windows.open('props', 'props', title, undefined, { w: 320, h: 420 })
      } else if (shopOf(selToken) || chestOf(selObject)) {
        ui.windows.open('economy', 'economy', shopOf(selToken) ? `Лавка: ${selToken?.name}` : 'Сундук', undefined, { w: 360, h: 480 })
      }
    })
  })

  // Сменилась сцена — история правок прежней сцены неприменима.
  let lastScene = ''
  $effect(() => {
    const id = table.scene?.id ?? ''
    if (id !== lastScene) {
      lastScene = id
      master?.history.clear()
      ui.selected = null
      ui.targets = []
      selectedSource = ''
      preview = undefined
      pendingSound = undefined
      ui.windows.closeKind('props')
      ui.windows.closeKind('economy')
      // Точку перехода показали на другой сцене — вернулись к самой зоне.
      if (backTo?.scene === id) {
        ui.selected = { kind: 'zone', id: backTo.zone }
        backTo = null
      }
    }
  })
  // Лавку или сундук убрали с карты (или выбрано другое) — окно торговли закрывается.
  $effect(() => {
    const open = ui.windows.has('economy')
    const has = !!(shopOf(selToken) || chestOf(selObject))
    if (open && !has) untrack(() => ui.windows.closeKind('economy'))
  })
  // Цели, ушедшие со сцены, — снять.
  $effect(() => {
    const ids = new Set(table.tokens.map((t) => t.id))
    if (ui.targets.some((id) => !ids.has(id))) ui.targets = ui.targets.filter((id) => ids.has(id))
  })
  $effect(() => {
    const pick = table.attackPick
    if (pick && !table.tokens.some((t) => t.id === pick.source && table.canMove(t))) table.attackPick = null
  })
  // Заклинание из «Действий» ждало статью с формой области.
  $effect(() => {
  })
  // Ссылка на статью (лист, инвентарь) — в окне, если полная вики закрыта.
  $effect(() => {
    const id = table.wikiTarget
    if (id && !wikiOpen) {
      table.wikiTarget = null
      openArticle(id)
    }
  })
  // Начался бой — вкладка боя.
  let fightId: string | null = null
  $effect(() => {
    const id = table.combat?.id ?? null
    if (id !== null && id !== fightId) ui.tab = 'combat'
    fightId = id
  })
  // Поворот планшета или смена размера окна — окна остаются на экране.
  // На планшете боковая панель открывается поверх карты, поэтому при переходе
  // на узкий экран она сворачивается и не прячет панель действий.
  const NARROW = 900
  let narrow = window.innerWidth <= NARROW
  if (narrow) ui.collapsed = true
  // Телефон игрока: своя раскладка (PhoneShell), боковая панель — вкладками «Чат» и «Ещё».
  const PHONE = 600
  let width = $state(window.innerWidth)
  const phone = $derived(!isMaster && width <= PHONE)
  let phoneTab = $state<PhoneTab>('map')
  // Сохраняем окна и выбранный круг, пока игрок указывает цели на карте.
  const pickingOnMap = $derived(!!(table.attackPick || table.summonPick || table.areaTemplate))
  $effect(() => {
    if (phone && pickingOnMap) phoneTab = 'map'
  })
  $effect(() => {
    if (!phone) return
    const tab = phoneTab
    if (tab === 'chat') ui.tab = 'chat'
    if (tab === 'more' && ui.tab === 'chat') ui.tab = 'combat'
    ui.collapsed = tab !== 'chat' && tab !== 'more'
  })
  function onResize() {
    width = window.innerWidth
    ui.windows.clampAll()
    const now = window.innerWidth <= NARROW
    if (now && !narrow) ui.collapsed = true
    narrow = now
  }

  // ---------- шаблоны областей и заклинания ----------
  let caster = $state('')
  let imageLabel = $state('')
  const areaSpell = $derived(table.areaTemplate?.spell)
  const imageSpell = $derived(['minor-illusion','silent-image','major-image'].includes(areaSpell ?? ''))
  const castable = $derived(areaSpell && automatedAreas.has(areaSpell))
  const casters = $derived(castable ? table.tokens.filter((t) => {
    const hero = table.character(t.character)
    return table.canMove(t) && hero?.derived.spellcasting && knownSpells(hero).has(areaSpell!)
  }) : [])
  // Шаблон из списка действий героя: заклинатель — его токен.
  const areaAction = $derived(table.areaTemplate?.run !== undefined && table.areaTemplate.hero ? { hero: table.areaTemplate.hero, run: table.areaTemplate.run } : null)
  const areaCaster = $derived(areaAction ? play.tokenOf(areaAction.hero) : casters.find((t) => t.id === caster) ?? casters[0])
  const impacted = $derived(table.areaPreview?.targets.flatMap((id) => table.tokens.find((token) => token.id === id)?.name ?? []) ?? [])

  /** Способность существа по области: обычная или легендарное действие. */
  function abilityAt({ source, name, legendary }: { source: string; name: string; legendary?: boolean }, at: { placement: PlacedArea; preview?: number }): Intent {
    return { type: 'battle', action: legendary ? { kind: 'legendary', token: source, name, ...at } : { kind: 'ability', source, name, ...at } }
  }

  let previewRequest = 0
  $effect(() => {
    const placement = table.placedArea
    table.areaPreview = null
    const ability = table.areaTemplate?.ability
    if (ability && placement) {
      const request = ++previewRequest
      table.areaPreviewRequest = request
      link.send(abilityAt(ability, { placement, preview: request }))
    } else if (areaSpell && placement && areaCaster) {
      const request = ++previewRequest
      table.areaPreviewRequest = request
      link.send({ type: 'battle', action: { kind: 'previewArea', source: areaCaster.id, spell: areaSpell, placement, request } })
    }
  })

  const handOptions = $derived.by(() => {
    const pick = table.summonPick
    const cell = pick?.hand?.cell
    const grid = table.scene?.grid
    const options: { id: string; name: string }[] = []
    if (!grid || !pick || !cell) return options
    const at = cellCenter(grid, cell[0], cell[1])
    function close(x: number, y: number) {
      const dx = Math.abs(x - at.x), dy = Math.abs(y - at.y)
      return (grid!.kind === 'square' ? Math.max(dx, dy) : Math.hypot(dx, dy)) * Math.max(1, grid!.feet) <= 5 * grid!.size + 0.01
    }
    const caster = play.tokenOf(pick.hero) as {mageHand?: {bag?: string}} | undefined
    if (pick.hand?.guide && caster?.mageHand?.bag)
      options.push({ id: JSON.stringify({drop: true}), name: 'Положить предмет' })
    for (const w of table.me?.isMaster ? table.walls : table.vision.doors) {
      if (w.door && !w.door.open && !w.door.secret && close((w.x1+w.x2)/2, (w.y1+w.y2)/2))
        options.push({ id: JSON.stringify({door: w.id}), name: w.door.locked ? 'Дверь заперта' : 'Открыть дверь' })
    }
    for (const o of table.objects) {
      const box = chestOf(o)
      if (!box || box.hidden || !close(o.x+o.w/2, o.y+o.h/2)) continue
      if (!box.opened) options.push({ id: JSON.stringify({chest: o.id}), name: box.locked ? 'Сундук заперт' : 'Открыть · ' + box.name })
      else for (const item of box.loot) {
        options.push({ id: JSON.stringify({chest: o.id, article: item.article}), name: 'Взять · ' + item.name })
      }
    }
    return options
  })
  function guideHand(caster: Token, to: Cell, moved: boolean) {
    table.guideHand(caster)
    const hand = table.summonPick?.hand
    if (!hand) return
    hand.cell = [to.col, to.row]
    // Когда рядом есть объект, движение и взаимодействие оплачиваются вместе.
    if (!handOptions.length) {
      if (moved) sendHand()
      else hand.cell = undefined
    }
  }

  function sendHand() {
    const pick = table.summonPick
    if (!pick?.hand?.cell) return
    const choice = JSON.stringify({ guide: pick.hand.guide, ...JSON.parse(pick.choice || '{}') })
    link.send({ type: 'useAction', hero: pick.hero, action: 'spell:mage-hand', cell: pick.hand.cell, choice })
    table.summonPick = null
  }

  function moveImage() {
    const move = table.areaTemplate?.moveImage
    const point = table.placedArea
    if (!move || !point) return
    link.send({ type: 'battle', action: { kind: 'moveImage', ...move, x: point.x, y: point.y } })
    clearArea()
  }

  function useAbility() {
    const ability = table.areaTemplate?.ability
    if (!ability || !table.placedArea) return
    link.send(abilityAt(ability, { placement: table.placedArea }))
    clearArea()
  }

  function castArea() {
    if (!areaSpell || !table.placedArea || !areaCaster || !table.areaPreview) return
    const placement = imageSpell ? { ...table.placedArea, label: imageLabel.trim() || 'Образ' } : table.placedArea
    if (areaAction) link.send(fill(areaAction.run, { record: null, lang: {}, vars: { placement } }) as Intent)
    else link.send({ type: 'battle', action: { kind: 'area', source: areaCaster.id, spell: areaSpell, placement } })
    clearArea()
  }

  function clearArea() {
    imageLabel = ''
    table.areaTemplate = null
    table.placedArea = null
    table.areaPreview = null
  }

  function setTemplate(area: Area, label: string, spell?: string) {
    table.attackPick = null
    table.placedArea = null
    table.areaTemplate = { area, label, spell }
  }

  function pickArea(t: ToolDef) {
    if (!t.area) return
    if (t.follow) {
      // Излучение ставится сразу вокруг выбранного токена.
      const sel = ui.selected?.kind === 'token' ? table.tokens.find((x) => x.id === ui.selected?.id) : undefined
      if (!sel || !table.scene) {
        table.flash('Излучение: сначала выберите токен на карте, потом эту кнопку.')
        ui.setTool('circle')
        return
      }
      const label = `Излучение ${ui.areaFeet} фт`
      setTemplate({ shape: 'sphere', feet: ui.areaFeet }, label)
      const area = { shape: 'sphere' as const, feet: ui.areaFeet, label, x: 0, y: 0, tx: 0, ty: 0, follow: sel.id }
      table.placedArea = area
      link.send({ type: 'areaTemplate', sceneId: table.scene.id, template: area })
      return
    }
    setTemplate({ shape: t.area, feet: ui.areaFeet }, `${t.title}, ${ui.areaFeet} фт`)
  }

  // ---------- окна ----------
  function openSheet(hero: string) {
    const c = table.character(hero)
    if (!c) return
    if (c.draft) {
      desk = { screen: 'builder', id: hero }
      return
    }
    ui.windows.open(`sheet:${hero}`, 'sheet', c.name || 'Герой', { hero }, { w: 880, h: 660 })
  }

  function openBoundaries() {
    ui.windows.open('boundaries', 'boundaries', 'Границы и вуали', undefined, { w: 440, h: 360 })
  }

  function openEncounter(edit?: Encounter) {
    ui.windows.open('encounter', 'encounter', edit ? `Встреча: ${edit.name}` : 'Конструктор встречи', { id: edit?.id }, { w: 760, h: 480 })
  }

  function openEncounters() {
    ui.windows.open('encounters', 'encounters', 'Встречи', undefined, { w: 520, h: 420 })
  }

  function openQuest(id: string) {
    ui.windows.open(`quest:${id}`, 'quest', table.quests.find((q) => q.id === id)?.name ?? 'Задание', { id }, { w: 480, h: 400 })
  }

  function openRecap() {
    ui.windows.open('recap', 'recap', 'Итоги сессии', undefined, { w: 560, h: 420 })
  }

  /** Показанное мастером, открытое из журнала: картинка или письмо поверх стола. */
  let reading = $state<Handout | null>(null)
  function openHandout(h: Handout) {
    if (h.asset) return (reading = h)
    if (h.article) table.wikiShown = h.article
  }
  let readingUrl = $state<string | null>(null)
  $effect(() => {
    const asset = reading?.asset
    readingUrl = null
    if (!asset) return
    let live = true
    link.mediaUrl(asset).then((url) => { if (live) readingUrl = url }).catch(() => {})
    return () => { live = false }
  })
  /** Картинка медиатеки, которую мастер собирается показать. */
  let showing = $state<{ asset: string; name: string } | null>(null)

  function openParty() {
    ui.windows.open('party', 'party', 'Группа', undefined, isMaster ? { w: 900, h: 420 } : { w: 420, h: 460 })
  }

  function openActions(token: Token) {
    const hero = table.character(token.character)
    const title = `Действия: ${hero?.name || token.name}`
    ui.windows.open(`actions:${hero ? hero.id : token.id}`, 'actions', title, hero ? { hero: hero.id } : { token: token.id }, { w: 430, h: 600 })
  }

  /** Пересоздать доску (видеокарта сбросила картинку). */
  let boardEpoch = $state(0)

  /** Двойной щелчок по токену: лист героя или окно действий существа. */
  function openToken(token: Token) {
    const hero = table.character(token.character)
    if (hero && (isMaster || hero.owner === table.me?.id)) return openSheet(hero.id)
    if (isMaster || (token.owner && token.owner === table.me?.id)) openActions(token)
  }

  function openTokenSettings(token: Token) {
    ui.windows.open(`token:${token.id}`, 'token', `Токен: ${token.name}`, { token: token.id }, { w: 330, h: 520 })
  }

  function openForms(hero: string) {
    const c = table.character(hero)
    ui.windows.open(`forms:${hero}`, 'forms', `Формы: ${c?.name || 'герой'}`, { hero }, { w: 440, h: 600 })
  }

  function openRequest(hero: string | null) {
    ui.windows.open('request', 'request', 'Запросить бросок', { heroes: hero ? [hero] : [] }, { w: 360, h: 440 })
  }

  reader.open = (id) => (table.wikiTarget = id)
  function openArticle(id: string, _kind: 'article' | 'item' = 'article') {
    const title = table.wikiCatalog?.find((a) => a.id === id)?.title ?? 'Статья'
    // Ссылки внутри статьи листают то же окно, а не плодят новые.
    ui.windows.open('article', 'article', title, { id }, { w: 560, h: 620 })
  }

  /** Строка света в «Атмосфере» под курсором: источник выделяется на карте, потом выделение возвращается. */
  let beforeHover: typeof ui.selected | undefined
  function hoverLight(id: string | null) {
    if (id) {
      if (beforeHover === undefined) beforeHover = ui.selected
      ui.selected = { kind: 'light', id }
    } else if (beforeHover !== undefined) {
      ui.selected = beforeHover
      beforeHover = undefined
    }
  }

  function openAtmosphere(tab: 'weather' | 'sound' | 'light') {
    // Звук живёт во вкладке «Звук» боковой панели, погода и свет — в окне «Атмосфера».
    if (tab === 'sound') {
      ui.collapsed = false
      ui.tab = 'sound'
      return
    }
    ui.windows.open('atmo', 'atmo', 'Атмосфера', { tab }, { w: 380, h: 600 })
  }

  function openSettings() {
    if (!isMaster) return
    ui.windows.open('settings', 'settings', 'Параметры', undefined, { w: 420, h: 520 })
  }

  // ---------- инструменты слоёв ----------
  function layerAction(action: string) {
    const s = table.scene
    if (action === 'clearArea') return clearArea()
    if (action === 'clearDrawings' && s) return link.send({ type: 'clearDrawings', sceneId: s.id, all: isMaster })
    if (!master || !s) return
    if (action === 'assets') openMedia()
    else if (action.startsWith('atmo:')) openAtmosphere(action.slice(5) as 'weather' | 'sound' | 'light')
    else if (action === 'toggleNotes') link.send({ type: 'setLayers', sceneId: s.id, layers: { ...s.layers, notes: { ...s.layers.notes, visible: !s.layers.notes.visible } } })
    else if (action === 'fogAll') master.actions.fogAll(true)
    else if (action === 'fogNone') master.actions.fogAll(false)
  }

  // ---------- действия на доске ----------
  /** Несколько выделенных токенов (рамка с Shift, Shift-щелчок). */
  let multi = $state<string[]>([])
  const group = $derived(multi.map((id) => table.tokens.find((t) => t.id === id)).filter((t): t is Token => !!t))
  function groupDo(kind: 'hide' | 'show' | 'join' | 'leave' | 'delete') {
    if (!master) return
    if (kind === 'delete' && !confirm(tr(`Удалить выделенные токены (${group.length})?`))) return
    for (const t of group) {
      if (kind === 'hide' || kind === 'show') master.actions.updateToken(t, { hidden: kind === 'hide' })
      else if (kind === 'join') link.send({ type: 'joinCombat', token: t.id })
      else if (kind === 'leave') link.send({ type: 'leaveCombat', token: t.id })
      else master.actions.deleteToken(t)
    }
    if (kind === 'delete') multi = []
  }
  function moveToken(t: Token, to: Cell, quiet = false) {
    // Мастер вне боя тащит группу: остальные сдвигаются на то же число клеток.
    if (master && !table.inCombat && multi.length > 1 && multi.includes(t.id)) {
      const dc = to.col - t.col
      const dr = to.row - t.row
      for (const g of group) {
        if (quiet) link.send({ type: 'quietMove', id: g.id, col: g.col + dc, row: g.row + dr })
        else master.actions.moveToken(g, g.col + dc, g.row + dr)
      }
      return
    }
    // Alt у мастера: токен переставлен молча, зоны не срабатывают.
    if (master && quiet) return link.send({ type: 'quietMove', id: t.id, ...to })
    if (master && editing) master.actions.updateToken(t, to)
    else if (table.inCombat) {
      if (table.turnMovement?.token === t.id) link.send({ type: 'moveToken', id: t.id, ...to })
    } else if (master) master.actions.moveToken(t, to.col, to.row)
    else link.send({ type: 'moveToken', id: t.id, ...to })
  }

  // ---------- зоны ----------
  /** Мастер показывает на карте, где герой выйдет из перехода. */
  let pointFor = $state<{ zone: Zone; home: string } | null>(null)
  let backTo: { scene: string; zone: string } | null = null

  function pickPoint(zone: Zone, sceneId: string) {
    if (!master || !table.scene) return
    pointFor = { zone: $state.snapshot(zone) as Zone, home: table.scene.id }
    if (sceneId !== table.scene.id) master.view(sceneId)
  }
  function endPoint(cell: Cell | null) {
    const p = pointFor
    pointFor = null
    if (!p || !master || !table.scene) return
    const here = table.scene.id
    if (cell && p.zone.what.kind === 'passage') {
      link.send({ type: 'updateZone', id: p.zone.id, zone: { ...zoneDraft(p.zone), what: { ...p.zone.what, to: { sceneId: here, ...cell } } } })
    }
    if (here !== p.home) {
      backTo = { scene: p.home, zone: p.zone.id }
      master.view(p.home)
    }
  }

  function addZone(box: { col: number; row: number; w: number; h: number }) {
    if (!table.scene) return
    const id = newId()
    const what: Zone['what'] = ui.toolId === 'event'
      ? { kind: 'event', when: 'enter', whom: 'heroes', once: true, acts: [] }
      : { kind: 'passage', to: null, who: 'one' }
    link.send({ type: 'createZone', sceneId: table.scene.id, id, zone: { name: '', ...box, hidden: what.kind === 'event', off: false, back: false, what } })
    ui.selected = { kind: 'zone', id }
    ui.setTool('select')
  }

  /** Щелчок по лестнице: спросить ещё раз, если свой токен на ней стоит. */
  function clickPassage(z: Zone): boolean {
    const own = table.tokens.filter((t) => stands(z, t) && (isMaster && !eyesHero ? true : eyesHero ? t.character === eyesHero : table.canMove(t) || t.owner === table.me?.id))
    const t = own.find((x) => x.id === selToken?.id) ?? own[0]
    if (!t) return false
    link.send({ type: 'askPassage', zone: z.id, token: t.id })
    return true
  }

  const passage = $derived(table.passage && cardHolds(table.passage, table.tokens, table.zones) ? table.passage : null)
  function pass(party: boolean | null) {
    const card = table.passage
    table.passage = null
    if (card) link.send({ type: 'usePassage', zone: card.zone, token: card.token, party })
  }

  let created = 0
  function place(t: Tool, cell: Cell, at: Pt) {
    if (!master) return
    if (t === 'token') {
      created += 1
      const id = master.actions.createToken({ name: `Токен ${created}`, col: cell.col, row: cell.row, size: 1, color: '#7a2a1f', owner: null, hidden: false, character: null, resources: {}, bars: [], conditions: [], stat: null })
      ui.selected = { kind: 'token', id }
      ui.setTool('select')
    } else if (t === 'chest' && table.scene) {
      const id = newId()
      link.send({ type: 'economy', action: { kind: 'createChest', id, scene: table.scene.id, x: at.x, y: at.y } })
      ui.selected = { kind: 'object', id }
      ui.setTool('select')
    } else if (t === 'note') {
      const trap = ui.toolId === 'trap'
      const id = master.actions.createNote({ x: Math.round(at.x), y: Math.round(at.y), title: trap ? 'Ловушка' : 'Заметка', text: '', ...(trap ? { mechanism: { kind: 'trap' as const, armed: true } } : {}) })
      ui.selected = { kind: 'note', id }
      ui.setTool('select')
    } else if (t === 'object') {
      const point = { x: at.x, y: at.y }
      pickMedia('Медиатека · картинка на сцену', { accept: 'image', button: 'Поставить на сцену', onPick: (f) => placeImage(f, point) })
    } else if (t === 'light') {
      const id = master.actions.createLight({ x: Math.round(at.x), y: Math.round(at.y), bright: 20, dim: 40, color: '#ffb35c', flame: true, disabled: false, hidden: false })
      ui.selected = { kind: 'light', id }
    } else if (t === 'mechanism' && table.scene) {
      const kind = (['lever', 'button', 'plate'].includes(ui.toolId) ? ui.toolId : 'lever') as MechanismKind
      const id = newId()
      link.send({ type: 'createMechanism', sceneId: table.scene.id, id, mechanism: { kind, col: cell.col, row: cell.row, label: '', hidden: kind === 'plate', links: [] } })
      ui.selected = { kind: 'mechanism', id }
      ui.setTool('select')
    }
  }

  /** Механизм, к которому подошёл герой: выбор «Потянуть рычаг» или «Нажать кнопку». */
  let mechanismAsk = $state<{ id: string; tokens: Token[] } | null>(null)
  const askedMechanism = $derived(mechanismAsk ? table.mechanisms.find((m) => m.id === mechanismAsk?.id) : undefined)

  /** Свои токены рядом с механизмом (сервер проверит то же самое). */
  function heroesNear(m: Mechanism): Token[] {
    const g = table.scene?.grid
    if (!g || !table.me) return []
    const at = cellCenter(g, m.col, m.row)
    return table.tokens.filter((t) => {
      const own = eyesHero ? t.character === eyesHero : t.owner === table.me?.id
      if (t.hidden || !own || lifeStatus(t)) return false
      const c = cellCenter(g, t.col, t.row)
      return Math.hypot(c.x - at.x, c.y - at.y) <= g.size * 1.5
    })
  }

  function useMechanism(m: Mechanism) {
    if (m.kind === 'plate') return
    if (isMaster && !eyesHero) {
      const near = heroesNear(m)
      mechanismAsk = { id: m.id, tokens: near }
      return
    }
    let near = heroesNear(m)
    if (selToken && near.some((t) => t.id === selToken.id)) near = [selToken]
    if (!near.length) return table.flash('Подойдите своим героем к механизму вплотную.')
    mechanismAsk = { id: m.id, tokens: near }
  }

  function pressMechanism(token: Token | null) {
    const ask = mechanismAsk
    mechanismAsk = null
    if (ask) link.send({ type: 'useMechanism', id: ask.id, token: token?.id ?? null })
  }

  /** Звук ставится щелчком по карте после выбора трека на пульте. */
  function placeSound(at: Pt) {
    const track = pendingSound
    if (!track) return
    sound?.audioAction({ kind: 'saveSource', source: { track, x: at.x, y: at.y, radius: pendingRadius, enabled: true, hidden: false } })
    selectedSource = track.id
    pendingSound = undefined
  }

  function toggleDoor(w: Wall) {
    if (!w.door) return
    // Глазами героя запертую дверь не открыть: ключей мастера у героя нет.
    const shut = w.door.locked || table.walls.find((x) => x.id === w.id)?.door?.locked
    if (shut && (eyesHero || !isMaster)) {
      if (table.gameSystem?.id !== 'dnd5e') return table.flash('Дверь заперта.')
      ui.windows.open('lock', 'lock', 'Замок', { id: w.id }, { w: 340, h: 260 })
      return
    }
    link.send({ type: 'toggleDoor', id: w.id })
  }

  // ---------- медиатека ----------
  function openMedia() {
    ui.windows.open('media', 'media', 'Медиатека', undefined, { w: 880, h: 540 })
  }

  /** Открыть медиатеку для выбора файла вместо проводника. */
  function pickMedia(title: string, p: MediaPick) {
    mediaPick = { ...p, onPick: (f) => { ui.windows.close('mediapick'); mediaPick = null; p.onPick(f) } }
    ui.windows.open('mediapick', 'mediapick', title, undefined, { w: 740, h: 500 })
  }

  function pickMap() {
    const s = table.scene
    if (!s) return
    pickMedia(`Медиатека · карта для сцены «${s.name}»`, {
      accept: 'image', button: 'Сделать картой сцены', uvttScene: s.id, video: true,
      onPick: (f) => useAsMap(f, s.id),
    })
  }

  function useAsMap(f: MediaFile, scene: string) {
    link.send({ type: 'media', action: { kind: 'useAsMap', asset: f.asset, scene } })
    master?.history.touch()
  }

  /** Картинка из медиатеки — объектом сцены в точке (не больше двух клеток). */
  function placeImage(f: MediaFile, at: Pt) {
    const s = table.scene
    if (!master || !s || f.kind !== 'image' || s.mapKind === 'world') return
    const [iw, ih] = f.size ?? [s.grid.size, s.grid.size]
    const k = Math.min(1, (s.grid.size * 2) / Math.max(iw, ih))
    const w = Math.max(4, Math.round(iw * k))
    const h = Math.max(4, Math.round(ih * k))
    const id = master.actions.createObject({ asset: f.asset, x: Math.round(at.x - w / 2), y: Math.round(at.y - h / 2), w, h })
    ui.selected = { kind: 'object', id }
    ui.setTool('select')
  }

  function soundTrack(f: MediaFile): AudioTrack {
    return { id: newId(), name: f.name, asset: f.asset, volume: 65, looping: true }
  }

  function dropMedia(asset: string, at: Pt) {
    const f = table.media?.files.find((x) => x.asset === asset)
    if (f) placeImage(f, at)
  }

  function dropTemplate(templateId: string, cell: Cell) {
    const t = table.templates.find((x) => x.id === templateId)
    if (!t || !master) return
    // НПЦ: портрет, хиты и бестиарий переходят токену, КЗ и атаки система берёт по ссылке на заготовку.
    const npc = t.npc
    const id = master.actions.createToken({
      name: t.name, col: cell.col, row: cell.row, size: t.size, color: t.color, owner: null, hidden: false, character: null,
      resources: { ...(npc?.resources ?? {}) }, bars: [...(npc?.bars ?? [])], conditions: [], stat: npc?.stat ?? null,
      image: t.img ?? undefined, template: t.id,
    })
    ui.selected = { kind: 'token', id }
  }

  /** Герой из каталога — его токеном в клетку (видимым, с владельцем героя). */
  function dropActor(heroId: string, cell: Cell) {
    const h = table.heroes.find((x) => x.id === heroId)
    if (!h || !master) return
    if (h.draft) return table.flash(`«${h.name}» ещё черновик — сначала доделайте героя.`)
    const id = master.actions.createToken({ name: h.name, col: cell.col, row: cell.row, size: 1, color: h.color, owner: h.owner, hidden: false, character: h.id, resources: {}, bars: [], conditions: [], stat: null })
    ui.selected = { kind: 'token', id }
  }

  /** Существо из бестиария брошено в клетку: статья с размером и хитами может ещё не прийти. */
  let monsterDrop = $state<{ stat: string; cell: Cell } | null>(null)
  function dropMonster(stat: string, cell: Cell) {
    monsterDrop = { stat, cell }
    if (!table.wikiCache[`monster/${stat}`]) link.send({ type: 'wikiOpen', id: `monster/${stat}` })
  }
  $effect(() => {
    if (!monsterDrop) return
    const t = table.wikiCache[`monster/${monsterDrop.stat}`]?.use.token
    if (!t) return
    const cell = monsterDrop.cell
    monsterDrop = null
    placeMonster(t, cell)
  })

  /** Монстр из вики — токеном в клетку или в центр видимой части карты (скрытым: мастер сам решит, когда показать). */
  function placeMonster(t: MonsterToken, at?: Cell) {
    if (!master || !board) return
    const cell = at ?? board.center().cell
    const id = master.actions.createToken({
      name: t.name, col: cell.col, row: cell.row, size: t.size, color: t.color, owner: null, hidden: true, character: null,
      resources: { hp: { current: t.hp, max: t.hp, temp: 0 } }, bars: ['hp'], conditions: [], stat: t.stat,
    })
    ui.selected = { kind: 'token', id }
    table.flash(`«${t.name}» на карте — пока скрыт от игроков.`)
  }

  /** Группа из конструктора встречи: квадратом вокруг центра видимой части карты, скрытой. */
  function placeGroup(group: MonsterToken[]) {
    if (!master || !board || !group.length) return
    const center = board.center().cell
    for (const t of gathered(group, center.col, center.row)) master.actions.createToken(t)
    table.flash(`Встреча на карте: ${group.length} — пока скрыта от игроков.`)
  }

  function calibrate(rect: { x: number; y: number; w: number; h: number }) {
    const s = table.scene
    if (!s || !master) return
    const size = Math.max(10, Math.min(500, Math.round((rect.w + rect.h) / 2)))
    const mod = (v: number) => Math.round((((v % size) + size) % size) * 2) / 2
    let grid = { ...s.grid, size, offsetX: mod(rect.x), offsetY: mod(rect.y) }
    if (s.map) grid = fitCells(grid, s.map.width, s.map.height)
    master.actions.setGrid(grid)
    ui.setTool('select')
    table.flash(`Сетка: клетка ${size} px.`)
  }

  function deleteSelection(sel: NonNullable<Selection>) {
    if (!master) return
    if (sel.kind === 'token') {
      const t = table.tokens.find((x) => x.id === sel.id)
      if (t) master.actions.deleteToken(t)
    } else if (sel.kind === 'object') {
      const o = table.objects.find((x) => x.id === sel.id)
      if (o) master.actions.deleteObject(o)
    } else if (sel.kind === 'note') {
      const n = table.notes.find((x) => x.id === sel.id)
      if (n) master.actions.deleteNote(n)
    } else if (sel.kind === 'wall') {
      const w = table.walls.find((x) => x.id === sel.id)
      if (w) master.actions.deleteWall(w)
    } else if (sel.kind === 'light') {
      const l = table.lights.find((x) => x.id === sel.id)
      if (l) master.actions.deleteLight(l)
    } else if (sel.kind === 'mechanism') {
      link.send({ type: 'deleteMechanism', id: sel.id })
    } else if (sel.kind === 'zone') {
      link.send({ type: 'deleteZone', id: sel.id })
    }
    ui.selected = null
  }

  /** Щелчок по доске забирает фокус после события, поэтому поле фокусируется следующей задачей. */
  function focusLater(el: HTMLInputElement) {
    setTimeout(() => el.focus())
  }
  // Подпись, начатая другим инструментом, не висит на экране.
  $effect(() => {
    if (ui.toolDef?.board !== 'drawText') textAt = null
  })

  function commitText() {
    const t = textAt
    textAt = null
    if (!t || !t.text.trim() || !table.scene) return
    link.send({ type: 'draw', sceneId: table.scene.id, id: null, drawing: { shape: 'text', points: [[Math.round(t.at.x), Math.round(t.at.y)]], width: 4, text: t.text, color: ui.drawColor || undefined } })
  }

  // ---------- клавиши ----------
  const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }
  const helpTools = $derived(LAYERS.filter((l) => isMaster || l.player).flatMap((l) => l.tools.filter((t) => t.key && (isMaster || !t.master)).map((t) => ({ key: t.key!, title: `${l.title}: ${t.title}` }))))

  function togglePause() {
    link.send({ type: 'setPaused', paused: !table.paused })
  }

  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement
    if (el.closest('input, textarea, select, [contenteditable]')) return
    // Поверх стола открыта вики или справка: работает только Esc.
    if (helpOpen || wikiOpen || desk) {
      if (e.key === 'Escape') {
        helpOpen = false
        wikiOpen = false
      }
      return
    }
    if (e.key === 'F1' || (e.key === '?' && !e.ctrlKey)) {
      e.preventDefault()
      helpOpen = true
      return
    }
    if (master && (e.ctrlKey || e.metaKey)) {
      const k = e.key.toLowerCase()
      if ((k === 'z' && !e.shiftKey) || k === 'я') {
        e.preventDefault()
        const label = master.history.undo()
        if (label) table.flash(`Отменено: ${label}`)
        return
      }
      if (k === 'y' || k === 'н' || (k === 'z' && e.shiftKey)) {
        e.preventDefault()
        const label = master.history.redo()
        if (label) table.flash(`Повторено: ${label}`)
        return
      }
      if (e.code === 'KeyE' && isMaster) {
        e.preventDefault()
        setEditing(!editing)
        table.flash(editing ? 'Слой правки: тайлы' : 'Слой токенов')
      }
      return
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return
    const arrow = ARROWS[e.key]
    if (arrow && selToken && table.canMove(selToken)) {
      e.preventDefault()
      moveToken(selToken, { col: selToken.col + arrow[0], row: selToken.row + arrow[1] })
      return
    }
    // Буква инструмента: сначала в текущем слое, потом в других доступных.
    const letter = /^Key([A-Z])$/.exec(e.code)?.[1]
    if (letter && !isWorld) {
      const own = ui.layerDef.tools.find((t) => t.key === letter && (isMaster || !t.master))
      if (own) return ui.setTool(own.id)
      const other = LAYERS.filter((l) => isMaster || l.player).find((l) => l.tools.some((t) => t.key === letter && (isMaster || !t.master)))
      if (other && letter !== 'V' && letter !== 'E') {
        ui.setLayer(other.id)
        ui.setTool(other.tools.find((t) => t.key === letter)!.id)
        return
      }
    }
    if (e.code === 'KeyK') wikiOpen = true
    if (e.code === 'KeyH' && isMaster && master && selToken) {
      const hidden = !selToken.hidden
      master.actions.updateToken(selToken, { hidden })
      table.flash(hidden ? `«${selToken.name}» скрыт от игроков` : `«${selToken.name}» виден игрокам`)
    }
    if (e.key === ' ' && isMaster && !e.repeat) {
      e.preventDefault()
      togglePause()
      return
    }
    if (e.key === 'Home') board?.fitScene()
    if (e.key === '+' || e.key === '=') board?.zoomBy(1.25)
    if (e.key === '-' || e.key === '_') board?.zoomBy(0.8)
    if (e.key === 'Enter') board?.finishWalls()
    if (e.key === 'Escape' && board?.wallsPending()) {
      // Esc посреди стены: поставленные отрезки сохраняются, инструмент остаётся.
      board.finishWalls()
      return
    }
    if (e.key === 'Escape') {
      board?.cancelWalls()
      board?.cancelTokenDrag()
      ui.selected = null
      if (ui.toolDef?.board !== 'select') ui.setTool(ui.layerDef.tools.find((t) => t.board)?.id ?? 'select')
      clearArea()
      table.attackPick = null
      table.summonPick = null
      table.combatReward = null
      pendingSound = undefined
      if (pointFor) endPoint(null)
      textAt = null
      groupRest = false
    }
    if (e.key === 'Delete' && isMaster && selected) deleteSelection(selected)
  }

  // Долгий отдых позволил повысить уровень — окно прокачки открывается само.
  let levelHero = $state<string | null>(null)
  let wasReady: Record<string, boolean> | null = null
  $effect(() => {
    const mine = table.characters.filter((c) => !isMaster && c.owner === table.me?.id && !c.draft && !c.masterControlled)
    const now = Object.fromEntries(mine.map((c) => [c.id, c.sheet.levelReady]))
    const before = wasReady
    if (!table.me) return
    wasReady = now
    if (before) levelHero = mine.find((c) => c.sheet.levelReady && before[c.id] === false)?.id ?? untrack(() => levelHero)
  })
  const levelling = $derived(table.character(levelHero))

  // Смена хода: выделение переходит на того, чей ход (если им можно управлять), иначе снимается.
  // У мастера окно действий существа открывается само, окно прошлого существа закрывается.
  let lastTurn: string | null = null
  let autoWindow: string | null = null
  $effect(() => {
    const turn = table.turnToken
    if (turn === lastTurn) return
    lastTurn = turn
    untrack(() => {
      const t = turn ? table.tokens.find((x) => x.id === turn) : undefined
      if (ui.selected?.kind === 'token' || !ui.selected) ui.selected = t && table.canMove(t) ? { kind: 'token', id: t.id } : null
      if (!isMaster) return
      if (autoWindow) ui.windows.close(autoWindow)
      autoWindow = null
      if (t && !t.character && !t.owner) {
        const key = `actions:${t.id}`
        if (!ui.windows.has(key)) {
          openActions(t)
          autoWindow = key
        } else ui.windows.focus(key)
      }
    })
  })

  const myTurn = $derived(table.tokens.some((t) => t.id === table.turnToken && table.canMove(t) && !isMaster))
  const heroForBar = $derived(table.character(heroId))
  $effect(() => {
    document.title = table.scene ? `${table.scene.name} · ${APP_NAME}` : APP_NAME
  })
</script>

<svelte:window onkeydown={onKey} onresize={onResize} onorientationchange={onResize} />
<SoundEngine bind:this={sound} {table} {link} {isMaster} bind:ready={soundReady} bind:muted bind:preview bind:volume />

<div class="screen vtt" class:edit={editing} class:phone class:possessed={!!possessed} style:--side={ui.collapsed ? '46px' : '320px'}>

  <main class="stage">
    {#if isWorld && table.scene}
      {#key table.scene.id}
        <WorldBoard scene={table.scene} {table} {link} {editing} {isMaster} onEdit={() => setEditing(true)} onDone={() => setEditing(false)} />
      {/key}
    {:else if table.scene}
      {#key boardEpoch}
      <Board
        bind:this={board}
        table={boardTable}
        {link}
        tool={pointFor ? 'point' : pendingSound ? 'sound' : tool}
        {editing}
        bind:selected={ui.selected}
        bind:multi
        targets={ui.targets}
        hudToken={hudToken?.id ?? null}
        onHudRect={(r) => (hudRect = r)}
        onTarget={(id) => ui.toggleTarget(id)}
        onMoveToken={moveToken}
        onGuideHand={guideHand}
        onShapeObject={(o, box) => master?.actions.updateObject(o, box)}
        gridPreview={isMaster ? gridPreview : null}
        onMoveNote={(n, x, y) => master?.actions.updateNote(n, { x, y })}
        onPlace={(t, cell, at) => (t === 'point' ? endPoint(cell) : t === 'sound' ? placeSound(at) : place(t, cell, at))}
        onDropTemplate={dropTemplate}
        onDropActor={isMaster ? dropActor : undefined}
        onDropMonster={isMaster ? dropMonster : undefined}
        onDropMedia={isMaster ? dropMedia : undefined}
        onCalibrate={calibrate}
        fogBrush={ui.fogBrush}
        wallBlocks={ui.wallBlocks}
        onWalls={(walls) => master?.actions.createWalls(walls)}
        onToggleDoor={toggleDoor}
        onToggleLight={(l) => master?.actions.updateLight(l, { disabled: !l.disabled })}
        onSelectSound={(id) => { selectedSource = id; openAtmosphere('sound') }}
        onMoveLight={(l, x, y) => master?.actions.updateLight(l, { x, y })}
        onUseMechanism={useMechanism}
        onZone={addZone}
        onMoveZone={(z, col, row) => link.send({ type: 'updateZone', id: z.id, zone: { ...zoneDraft(z), col, row } })}
        onZoneClick={clickPassage}
        onFog={(cells, reveal) => master?.actions.fog(cells, reveal)}
        surfaceKind={ui.layer !== 'surface' ? null : ui.toolId === 'surfaceIce' ? 'ice' : ui.toolId === 'surfaceErase' ? null : 'slow'}
        onSurface={(cells, kind) => table.scene && link.send({ type: 'setSurface', sceneId: table.scene.id, cells, kind })}
        onDelete={deleteSelection}
        onDraw={(drawing) => table.scene && link.send({ type: 'draw', sceneId: table.scene.id, id: null, drawing })}
        onEraseDrawing={(id) => link.send({ type: 'eraseDrawing', id })}
        onText={(at, screen) => (textAt = { at, screen, text: '' })}
        focus={ui.layer}
        onOpenToken={openToken}
        onRestart={() => boardEpoch++}
        drawColor={ui.drawColor}
        drawWidth={ui.drawWidth}
      />
      {/key}
      <BoardFx table={boardTable} view={() => board?.view() ?? null} />
    {/if}
    <DiceStage {table} view={() => (isWorld ? null : board?.view() ?? null)} side={ui.collapsed ? 46 : 320} />
  </main>

  <!-- Интерфейс поверх доски: пустые места пропускают щелчки к карте. -->
  <div class="hud-layer">
    {#if isMaster && group.length > 1}
      <div class="group-bar" role="toolbar" aria-label="Выделенные токены">
        <b>Выделено: {group.length}</b>
        <button class="b ghost" onclick={() => groupDo('show')}>Показать</button>
        <button class="b ghost" onclick={() => groupDo('hide')}>Скрыть</button>
        {#if table.combat}
          <button class="b ghost" onclick={() => groupDo('join')}>В инициативу</button>
          <button class="b ghost" onclick={() => groupDo('leave')}>Из инициативы</button>
        {/if}
        <button class="b ghost" onclick={() => groupDo('delete')}>Удалить</button>
        <button class="b ghost" onclick={() => (multi = [])}>Снять выделение</button>
      </div>
    {/if}
    {#if !isMaster && !soundReady && table.soundMix.length}
      <button class="b primary sound-ask" data-sound-control onclick={() => sound?.enable()}><Icon name="sound" size={15} />Мастер включил музыку — включить звук</button>
    {/if}
    {#if isMaster && table.gameSystem?.readOnly}
      <div class="read-only" role="alert">
        <strong>Только чтение · {table.gameSystem.title} {table.gameSystem.version}</strong>
        <span>{table.gameSystem.readOnly}</span>
      </div>
    {/if}
    {#if !isWorld}
      <div class="tl" style:top="{Math.max(48, navHeight + 16)}px">
        <SceneControls {ui} {isMaster} onAction={layerAction} onArea={pickArea}>
          {#snippet extra()}
            {#if ui.layer === 'measure'}
              <label class="opt tall" data-tip="Размер шаблона в футах: радиус круга, длина конуса и линии, сторона куба"><input type="number" min="5" max="500" step="5" bind:value={ui.areaFeet} aria-label="Размер шаблона, футы" /><small>фт</small></label>
            {:else if ui.layer === 'draw'}
              <label class="opt color" data-tip="Цвет линии">
                <input type="color" value={ui.drawColor || table.me?.color || '#ffffff'} aria-label="Цвет рисунка"
                  oninput={(e) => { ui.drawColor = e.currentTarget.value; localStorage.setItem('rf.drawColor', ui.drawColor) }} />
              </label>
              {#if ui.drawColor}
                <button class="opt sq" data-tip="Вернуть мой цвет игрока" aria-label="Вернуть мой цвет" onclick={() => { ui.drawColor = ''; localStorage.removeItem('rf.drawColor') }}><Icon name="undo" size={16} /></button>
              {/if}
              {#each [[0.05, 'Тонкая'], [0.1, 'Средняя'], [0.2, 'Толстая']] as const as [w, name] (w)}
                <button class="opt sq" class:on={ui.drawWidth === w} data-tip="{name} линия" aria-label="{name} линия" aria-pressed={ui.drawWidth === w}
                  onclick={() => { ui.drawWidth = w; localStorage.setItem('rf.drawWidth', String(w)) }}><span class="lw" style:height="{Math.round(w * 40)}px"></span></button>
              {/each}
            {:else if ui.layer === 'fog'}
              {#each [1, 3, 5] as n (n)}
                <button class="opt sq" class:on={ui.fogBrush.size === n} onclick={() => (ui.fogBrush = { ...ui.fogBrush, size: n })} data-tip="Кисть тумана: {n}×{n} клет." aria-label="Кисть {n} клеток">{n}</button>
              {/each}
              {#if master && table.scene}
                {@const fogOn = table.scene.lighting.fog}
                <button class="opt sq" class:on={fogOn} onclick={() => master.actions.setLighting({ fog: !fogOn })}
                  data-tip={fogOn ? 'Туман у игроков включён — выключить' : 'Туман у игроков выключен — включить'} aria-label={fogOn ? 'Туман включён' : 'Туман выключен'} aria-pressed={fogOn}><Icon name={fogOn ? 'fog' : 'eye'} size={18} /></button>
              {/if}
            {/if}
            <button class="opt sq" onclick={() => board?.fitScene()} data-tip="Развернуть: показать всю сцену (Home)" aria-label="Показать всю сцену"><Icon name="fit" size={18} /></button>
          {/snippet}
        </SceneControls>
      </div>
    {/if}
    <div class="nav-slot" class:world={isWorld} bind:clientHeight={navHeight}>
      <SceneNav {table} {link} onView={master ? (id) => master.view(id) : undefined} />
      {#if isMaster && !possessed && !editing && peekable.length}
        <label class="peek" title="Посмотреть сцену глазами героя: туман, свет и скрытое — как у игрока">
          <Icon name="eye" size={14} />
          <select class="f" value={peekHero ?? ''} onchange={(e) => peek((e.currentTarget as HTMLSelectElement).value || null)} aria-label="Как видит герой">
            <option value="">Обзор мастера</option>
            {#each peekable as h (h.id)}<option value={h.id}>Как видит {h.name}</option>{/each}
          </select>
        </label>
      {/if}
      {#if isMaster && master && editing}
        <span class="saved">{master.history.savedAt ? 'сохранено' : 'сохраняется само'}
          <button class="opt sq" disabled={!master.history.canUndo} onclick={() => master.history.undo()} title="Отменить (Ctrl+Z)" aria-label="Отменить"><Icon name="undo" size={15} /></button>
          <button class="opt sq" disabled={!master.history.canRedo} onclick={() => master.history.redo()} title="Повторить (Ctrl+Y)" aria-label="Повторить"><Icon name="redo" size={15} /></button>
        </span>
      {/if}
      {#if myTurn}<span class="tag turn">ваш ход</span>{/if}
    </div>

    {@render banner?.()}
    {#if possessed}
      <div class="possess" role="status">
        <Medallion portrait={possessed.sheet.portrait} color={possessed.sheet.color} name={possessed.sheet.name} {link} size={28} />
        <span>Вы играете за героя <b>{possessed.sheet.name || possessed.name}</b></span>
        {#if table.eyes}
          <span class="seg">
            <button class="b sm" class:on={!!eyesHero} aria-pressed={!!eyesHero} disabled={editing || table.eyes.scene.id !== table.scene?.id}
              title={table.eyes.scene.id !== table.scene?.id ? 'Герой на другой сцене' : undefined} onclick={() => (masterView = false)}>Глазами героя</button>
            <button class="b sm" class:on={!eyesHero} aria-pressed={!eyesHero} onclick={() => (masterView = true)}>Обзор мастера</button>
          </span>
        {:else}<small>токена героя нет на активной сцене</small>{/if}
        <button class="b sm primary" onclick={() => possess(possessed.id, false)}>Выйти и вернуть игроку</button>
      </div>
    {/if}
    {#if heroForBar?.draft && !desk}
      <div class="hint">Герой «{heroForBar.sheet?.name || heroForBar.name || 'без имени'}» ещё в конструкторе. <button class="b sm primary" onclick={() => heroForBar && (desk = { screen: 'builder', id: heroForBar.id })}>Продолжить</button></div>
    {/if}

    {#if table.areaTemplate}
      <div class="hint tpl">
        {#if table.placedArea}
          <span>Шаблон «{table.areaTemplate.label}»{#if (table.areaTemplate.area.count ?? 1) > 1} · областей {1 + (table.placedArea.more?.length ?? 0)} / {table.areaTemplate.area.count}, щелчок — ещё одна{/if}</span>
          {#if table.areaTemplate.moveImage}
            <button class="b sm primary" onclick={moveImage}>Переместить · действие</button>
          {:else if table.areaTemplate.ability}
            {#if table.areaPreview}<span>В области {impacted.length ? impacted.join(', ') : 'нет видимых целей'}</span>{/if}
            <button class="b sm primary" disabled={!table.areaPreview} onclick={useAbility}>Применить</button>
          {:else if (castable || areaAction) && areaCaster}
            {#if !areaAction && casters.length > 1}
              <select class="f" aria-label="Заклинатель" value={areaCaster.id} onchange={(e) => (caster = e.currentTarget.value)}>
                {#each casters as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
              </select>
            {/if}
            {#if imageSpell}
              <input class="f" aria-label="Описание образа" placeholder="Что видно или слышно?" maxlength="60" bind:value={imageLabel} />
            {:else if table.areaPreview}<span>В области {impacted.length ? impacted.join(', ') : 'нет видимых целей'}</span>{/if}
            <button class="b sm primary" disabled={!table.areaPreview} onclick={castArea}>{areaAction ? 'Сотворить' : 'Применить область'}</button>
          {:else if castable}
            <span>На сцене нет доступного героя с этим заклинанием.</span>
          {/if}
          <button class="b sm ghost" onclick={clearArea}>Убрать</button>
        {:else}
          Шаблон «{table.areaTemplate.label}» · {table.areaTemplate.area.shape === 'cone' || table.areaTemplate.area.shape === 'line' ? 'щелчок — начало, второй — направление' : 'щелчок — поставить'}. Esc или правая кнопка — убрать.
        {/if}
      </div>
    {:else if table.summonPick}
      {@const pick = table.summonPick}
      <div class="hint" role="dialog" aria-label={pick.label}>
        {#if pick.knock}
          <b>{pick.label}</b><span>Нажмите на запертую дверь или сундук в пределах 60 футов.</span>
        {:else if pick.hand}
          <b>{pick.label}</b>
          {#if pick.hand.cell}
            {#if handOptions.length}
              <select class="f sm" aria-label="Действие руки" bind:value={pick.choice}>
                <option value="">Без взаимодействия</option>
                {#each handOptions as option}
                  <option value={option.id}>{option.name}</option>
                {/each}
              </select>
            {/if}
            <button class="b sm primary" onclick={sendHand}>{pick.hand.guide ? 'Управлять · действие' : 'Сотворить'}</button>
          {:else}
            <span>Укажите клетку в пределах 30 футов. Рядом с дверью или сундуком можно выбрать действие.</span>
          {/if}
        {:else if pick.choices.length}
        <Icon name="paw" size={16} /><b>{pick.label}</b>
        <select class="f sm" aria-label="Кого призвать" value={pick.choice} onchange={(e) => (pick.choice = (e.currentTarget as HTMLSelectElement).value)}>
          {#each pick.choices as ch (ch.id)}<option value={ch.id}>{ch.name}</option>{/each}
        </select>
        <span>щёлкните по свободной клетке рядом с героем</span>
        {:else}
          <b>{pick.label}</b><span>{pick.hint ?? 'Выберите видимую свободную клетку в пределах 30 футов.'}</span>
        {/if}
        <button class="b sm ghost" onclick={() => (table.summonPick = null)}>Отмена</button>
      </div>
    {:else if table.attackPick?.group}
      {@const group = table.attackPick.group}
      <div class="hint" role="dialog" aria-label="Цели заклинания">
        <b>{group.label} · {group.ids.length} / {group.max}</b>
        {#if group.area && !group.center}
          <span>Выберите центр области · {group.area}</span>
        {:else}
          {#if group.center}
            <button class="b sm" onclick={() => { group.center = null; group.ids = [] }}>Изменить центр</button>
          {/if}
          <span>{group.spell.startsWith('feat:') ? 'Выберите цели на карте.' : group.repeat ? 'Каждый щелчок по цели назначает ей один луч или стрелу.' : group.spell === 'chain-lightning' ? 'Сначала выберите основную цель, затем соседние.' : 'Выберите цели на карте.'}</span>
        {/if}
        {#each [...new Set(group.ids)] as id (id)}
          {@const count = group.ids.filter((x) => x === id).length}
          <button class="b sm" title="Убрать одно назначение" onclick={() => group.ids.splice(group.ids.lastIndexOf(id), 1)}>
            {table.tokens.find((t) => t.id === id)?.name ?? 'Цель недоступна'}{count > 1 ? ' ×' + count : ''} ×
          </button>
        {/each}
        <button class="b sm primary" disabled={!group.ids.length || (group.repeat && group.ids.length !== group.max)}
          onclick={() => {
            link.send({ type: 'castTargets', hero: group.hero, spell: group.spell, circle: group.circle, targets: [...group.ids], center: group.center && [group.center[0], group.center[1]], variant: group.variant })
            table.attackPick = null
          }}>{group.spell.startsWith('feat:') ? 'Применить' : 'Сотворить'}</button>
        <button class="b sm ghost" onclick={() => (table.attackPick = null)}>Отмена</button>
      </div>
    {:else if table.attackPick}
      <div class="hint" role="status">{table.attackPick.run ? 'Выберите цель' : 'Выберите цель атаки'} — щёлкните по токену. <button class="b sm ghost" onclick={() => (table.attackPick = null)}>Отмена</button></div>
    {:else if askedMechanism && mechanismAsk}
      {@const verb = askedMechanism.kind === 'lever' ? 'Потянуть рычаг' : 'Нажать кнопку'}
      <div class="hint" role="dialog" aria-label={askedMechanism.label || verb}>
        <Icon name={askedMechanism.kind} size={16} /><b>{askedMechanism.label || (askedMechanism.kind === 'lever' ? 'Рычаг' : 'Кнопка')}</b>
        {#each mechanismAsk.tokens as t (t.id)}
          <button class="b sm" onclick={() => pressMechanism(t)}>{verb}{mechanismAsk.tokens.length > 1 || isMaster ? ` · ${t.name}` : ''}</button>
        {/each}
        {#if isMaster}<button class="b sm" onclick={() => pressMechanism(null)}>{verb} · мастер</button>{/if}
        <button class="b sm ghost" onclick={() => (mechanismAsk = null)}>Отмена</button>
      </div>
    {:else if pointFor}
      <div class="hint" role="status"><Icon name="stairs" size={16} />Щёлкните клетку, где герой выйдет: <b>{table.scene?.name}</b>. <button class="b sm ghost" onclick={() => endPoint(null)}>Отмена</button></div>
    {:else if passage}
      {@const verb = passVerb(passage.title)}
      <div class="hint" role="dialog" aria-label={passage.title}>
        <Icon name="stairs" size={16} /><b>{passage.title}</b>{#if passage.to}<span>Ведёт: {passage.to}</span>{/if}
        {#if isMaster && !eyesHero}
          <button class="b sm" class:primary={passage.mode !== 'party'} onclick={() => pass(false)}>{passage.who} — один</button>
          {#if !table.inCombat}<button class="b sm" class:primary={passage.mode === 'party'} onclick={() => pass(true)}>Всю группу</button>{/if}
        {:else}
          <button class="b sm primary" onclick={() => pass(null)}>{passage.mode === 'ask' ? 'Попросить мастера' : passage.mode === 'party' ? `${verb} всей группой` : verb}</button>
        {/if}
        <button class="b sm ghost" onclick={() => (table.passage = null)}>Остаться</button>
      </div>
    {:else if pendingSound}
      <div class="hint">Щёлкните, куда поставить «{pendingSound.name}». <button class="b sm ghost" onclick={() => (pendingSound = undefined)}>Отмена</button></div>
    {:else if editing}
      {#if tool === 'wall'}<div class="hint"><b>Стены</b> · щелчок — точка · двойной щелчок или Enter — конец · Shift — без сетки · Alt — дверь</div>
      {:else if tool === 'door'}<div class="hint"><b>Дверь</b> · щелчок — начало, второй — конец</div>
      {:else if tool === 'light'}<div class="hint"><b>Свет</b> · щелчок — поставить источник</div>
      {:else if tool === 'mechanism'}<div class="hint"><b>Механизм</b> · щелчок по клетке — поставить, затем связать с дверями и светом</div>
      {:else if tool === 'zone'}<div class="hint"><b>{ui.toolId === 'event' ? 'Событие' : 'Переход'}</b> · протяните рамку по клеткам</div>
      {:else if tool === 'note' && ui.toolId === 'trap'}<div class="hint">Щёлкните, куда поставить ловушку. Игроки её не увидят, пока не найдут.</div>
      {:else if tool === 'erase'}<div class="hint"><b>Ластик</b> · щелчок по объекту — удалить · Ctrl+Z — вернуть</div>
      {:else if tool === 'calibrate'}<div class="hint">Растяните рамку по <b>одной клетке</b> карты.</div>
      {:else if tool === 'object'}<div class="hint">Щёлкните, куда поставить картинку, — откроется выбор файла.</div>
      {:else if tool === 'chest'}<div class="hint">Щёлкните, куда поставить сундук.</div>
      {:else if tool === 'note'}<div class="hint">Щёлкните, где оставить заметку. Игроки её не увидят.</div>{/if}
    {:else if tool === 'target'}<div class="hint"><b>Цели</b> · щелчок по токену — выбрать или снять цель</div>
    {:else if tool === 'drawText'}<div class="hint"><b>Подпись</b> · щелчок — где написать</div>
    {:else if tool === 'drawErase'}<div class="hint"><b>Стереть</b> · щелчок по {isMaster ? 'любому' : 'своему'} рисунку</div>
    {/if}

    {#if textAt}
      <form class="text-in" style:left="{textAt.screen.x}px" style:top="{textAt.screen.y}px" onsubmit={(e) => { e.preventDefault(); commitText() }}>
        <input class="f" bind:value={textAt.text} maxlength="200" placeholder="Подпись, Enter" use:focusLater onblur={commitText} aria-label="Текст подписи" />
      </form>
    {/if}

    <div class="bl"><PlayersList {table} {link} onPause={isMaster ? togglePause : undefined} /></div>
    {#if table.paused}
      <div class="paused" role="status">
        <Icon name="hourglass" size={22} />
        <span>Пауза</span>
        {#if isMaster}<button class="b sm" onclick={togglePause}><Icon name="play" size={13} />Продолжить</button>{/if}
      </div>
    {/if}
    {#if isMaster}<div class="x-slot"><XCard {table} {link} /></div>{/if}
    {#if !isWorld}
      <div class="bc"><Hotbar {table} {play} hero={possessed?.id ?? null} own={possessed?.id ?? (isMaster ? null : heroId)} onSheet={openSheet} onArticle={(id) => openArticle(id, 'item')} onMacro={(slot, save) => (macro = { slot, save })} /></div>
    {/if}
    <div class="zoom" class:hidden={isWorld}>
      <button class="opt sq" onclick={() => board?.zoomBy(1.25)} title="Приблизить (+)" aria-label="Приблизить"><Icon name="plus" size={16} /></button>
      <button class="opt sq" onclick={() => board?.zoomBy(0.8)} title="Отдалить (−)" aria-label="Отдалить"><Icon name="minus" size={16} /></button>
    </div>

    <Sidebar {table} {link} {ui} {master} target={selToken ?? null} bind:selectedSource
      sound={{
        ready: soundReady, muted, previewId: preview?.id, volume,
        setVolume: (v) => (volume = v),
        toggle: () => sound?.toggle(),
        audio: (a) => sound?.audioAction(a),
        place: (t, r) => { pendingRadius = r; pendingSound = t },
        preview: (t) => { if (t) void sound?.enable(); preview = t },
      }}
      onSheet={openSheet} onArticle={openArticle} onHeroes={onPickHero ?? (() => (desk = { screen: 'list' }))} onParty={isMaster || table.gameSystem?.id === 'dnd5e' ? openParty : undefined} onNpc={isMaster ? () => (desk = { screen: 'npc', id: newId() }) : undefined} onRandomNpc={isMaster ? () => ui.windows.open('randomnpc', 'randomnpc', 'Случайный НПЦ', undefined, { w: 520, h: 560 }) : undefined} onEncounter={isMaster ? openEncounters : undefined} onQuest={openQuest} onHandout={openHandout} onRecap={isMaster ? openRecap : undefined} onWiki={() => (wikiOpen = true)}
      onScene={() => ui.windows.open('scene', 'scene', 'Настройки сцены', undefined, { w: 340, h: 640 })}
      onTemplate={(id) => (desk = { screen: 'npc', id })}
      onSelectToken={(id) => (ui.selected = { kind: 'token', id })}
      onBoundaries={openBoundaries} onSettings={openSettings} onMedia={isMaster ? openMedia : undefined} onHelp={() => (helpOpen = true)} onTour={table.gameSystem?.id === 'dnd5e' ? () => (tour = 'on') : undefined}
      onOwn={isMaster && table.gameSystem?.id === 'dnd5e' ? () => ui.windows.open('own', 'own', 'Своё содержимое', undefined, { w: 560, h: 420 }) : undefined}
      onRecipes={table.gameSystem?.id === 'dnd5e' ? () => ui.windows.open('recipes', 'recipes', 'Книга рецептов', undefined, { w: 420, h: 560 }) : undefined}>
      {#snippet settings()}
        {@render settingsExtra?.()}
        {#if isMaster}
          <button class="b sm" disabled={!table.characters.some((c) => table.tokens.some((t) => t.character === c.id))} data-tour="rest" onclick={() => (groupRest = true)}>Отдых группы</button>
          <button class="b sm" onclick={openMedia}><Icon name="image" size={14} />Медиатека</button>
        {/if}
      {/snippet}
      {#snippet footer()}{@render exit?.()}{/snippet}
    </Sidebar>
  </div>

  {#if phone}
    <PhoneShell {table} {link} {play} {heroId} bind:tab={phoneTab}>
      {#snippet sheet()}
        {@const c = table.character(heroId)}
        {#if c}<SheetWindow {c} {table} {link} {play} onBuilder={() => (desk = { screen: 'builder', id: c.id })} />{/if}
      {/snippet}
      {#snippet actions()}
        {@const c = table.character(heroId)}
        {#if c}<ActionsWindow {c} {table} {link} {play} onRest={() => (restHero = c.id)} />{/if}
      {/snippet}
    </PhoneShell>
  {/if}

  {#if hudToken && hudRect}
    <TokenHud token={hudToken} rect={hudRect} {table} {link} {ui} actions={isMaster ? master?.actions : undefined}
      onSheet={openSheet} onSettings={openTokenSettings} onActions={openActions} onRequest={openRequest} onForms={openForms} onPossess={possess} />
  {/if}

  {#snippet doorLock(w: Wall)}<LockFields target={{ kind: 'door', id: w.id }} lock={lockOf(w)} {link} />{/snippet}
  {#snippet zoneRule(rule: unknown, change: (rule: unknown) => void)}<ZoneRuleEditor {rule} onChange={change} />{/snippet}
  {#snippet trapRules(n: Note)}<TrapEditor note={n} {link} />{/snippet}

  {#if levelling && !levelling.masterControlled}
    {#key levelling.id}<LevelUp c={levelling} {link} afterRest={table.levelAfterRest} singleClass={table.houseRules.singleClass} onClose={() => (levelHero = null)} />{/key}
  {/if}

  <!-- Карточка с таймером — поверх окон: решать надо сейчас. -->
  {#if !isWorld}
    <div class="react-slot"><ReactionCard {table} {link} /><Standby {table} {link} target={(id) => play.target(table.tokens.find((t) => t.id === id))?.id} /></div>
  {/if}

  <!-- Отказ и подсказка — поверх окон: иначе щелчок в листе выглядит как «ничего не произошло». -->
  {#if table.notice}<div class="notice" role="status">{table.notice}</div>{/if}
  <div class="wins" hidden={pickingOnMap}>
  {#each ui.windows.list as win (win.id)}
    <AppWindow {win} wm={ui.windows}>
      {#if win.kind === 'sheet'}
        {@const c = table.character(win.data?.hero as string)}
        {#if c}<SheetWindow {c} {table} {link} {play} onPossess={isMaster ? possess : undefined} onBuilder={() => { ui.windows.close(win.id); desk = { screen: 'builder', id: c.id } }} />
        {:else}<p class="gone">Лист недоступен.</p>{/if}
      {:else if win.kind === 'actions'}
        {@const c = table.character(win.data?.hero as string | undefined)}
        {@const t = table.tokens.find((x) => x.id === win.data?.token)}
        {#if c}<ActionsWindow {c} {table} {link} {play} onRest={() => (restHero = c.id)} />
        {:else if t}<div class="pad"><TokenCombat token={t} {table} {link} {isMaster} /></div>
        {:else}<p class="gone">Токена больше нет на сцене.</p>{/if}
      {:else if win.kind === 'token'}
        {@const t = table.tokens.find((x) => x.id === win.data?.token)}
        {#if t}
          <div class="pad">
            {#if isMaster && master}<TokenProps token={t} {table} {link} actions={master.actions} />{/if}
            <TokenCombat token={t} {table} {link} {isMaster} />
            {#if isMaster}{#key t.id}<div class="sep"><EconomyPanel token={t} {table} {link} manage /></div>{/key}{/if}
          </div>
        {:else}<p class="gone">Токена больше нет на сцене.</p>{/if}
      {:else if win.kind === 'article' || win.kind === 'item'}
        <ArticleWindow id={win.data?.id as string} {table} {link} {isMaster}
          onOpen={(id) => openArticle(id)} onSheet={openSheet}
          onEdit={(id) => { wikiOpen = true; table.wikiTarget = id }}
          onTemplate={setTemplate}
          onToken={isMaster ? placeMonster : undefined} />
      {:else if win.kind === 'encounter' && isMaster}
        {@const id = win.data?.id as string | undefined}
        {#key id}<EncounterWindow {table} {link} onPlace={placeGroup} edit={table.encounters.find((e) => e.id === id)}
          onSaved={() => { ui.windows.close(win.id); openEncounters() }} />{/key}
      {:else if win.kind === 'encounters' && master && isMaster}
        <EncountersWindow {table} {link} picked={group} onBuild={openEncounter}
          onPlace={(e) => { const at = board?.center().cell; return at && master ? master.actions.placeEncounter(e, [at.col, at.row]) : [] }} />
      {:else if win.kind === 'quest' && isMaster}
        {@const q = table.quests.find((x) => x.id === win.data?.id)}
        {#if q}<QuestWindow quest={q} {table} {link} onTitle={(name) => (win.title = name)} onDeleted={() => ui.windows.close(win.id)} />{:else}<p class="gone">Задания больше нет.</p>{/if}
      {:else if win.kind === 'recap' && isMaster}
        <RecapWindow {table} {link} />
      {:else if win.kind === 'randomnpc' && isMaster}
        <RandomNpcWindow {table} {link} onOpen={(id) => (desk = { screen: 'npc', id })} />
      {:else if win.kind === 'party'}
        <PartyWindow {table} {link} onSheet={openSheet} onPossess={isMaster ? possess : undefined} />
      {:else if win.kind === 'forms' && isMaster}
        {@const c = table.character(win.data?.hero as string)}
        {#if c}<FormsWindow {c} {table} {link} />{:else}<p class="gone">Героя больше нет.</p>{/if}
      {:else if win.kind === 'request' && isMaster}
        <RequestDialog {table} {link} heroes={(win.data?.heroes as string[]) ?? []} onDone={() => ui.windows.close(win.id)} />
      {:else if win.kind === 'media' && master && isMaster}
        <MediaWindow {table} {link} {master} onClose={() => ui.windows.close(win.id)}
          onBackground={(f) => table.scene && useAsMap(f, table.scene.id)}
          onPlace={table.scene?.mapKind !== 'world' ? (f) => board && placeImage(f, board.center().at) : undefined}
          onShow={(f) => (showing = { asset: f.asset, name: f.name })}
          onPreview={(f) => { if (f) void sound?.enable(); preview = f ? { ...soundTrack(f), id: 'media:' + f.asset } : undefined }}
          previewing={preview?.id.startsWith('media:') ? preview.id.slice(6) : undefined}
          onPlaylist={(f) => { const t = soundTrack(f); sound?.audioAction({ kind: 'saveTrack', track: t }); table.flash(`«${f.name}» — в плейлисте сцены.`) }}
          onMapSound={(f) => { pendingRadius = 30; pendingSound = soundTrack(f); table.flash('Щёлкните по карте, где будет звучать.') }} />
      {:else if win.kind === 'mediapick' && master && isMaster}
        {#if mediaPick}
          <MediaWindow {table} {link} {master} pick={mediaPick} onClose={() => { mediaPick = null; ui.windows.close(win.id) }} />
        {:else}<p class="gone">Выбор уже закрыт.</p>{/if}
      {:else if win.kind === 'scene' && master && isMaster}
        <div class="pad">
          <ScenePanel {table} {link} actions={master.actions} onPickMap={pickMap} calibrating={tool === 'calibrate'}
            onCalibrate={() => { ui.setLayer('tiles'); ui.setTool(ui.toolId === 'calibrate' ? 'select' : 'calibrate') }} bind:wallBlocks={ui.wallBlocks} bind:preview={gridPreview} />
          <LayersPanel {table} {link} onChange={() => master.history.touch()} />
        </div>
      {:else if win.kind === 'atmo' && master && isMaster && table.scene}
        <AtmospherePanel only="scene" scene={table.scene} lights={table.lights} walls={table.walls} {link} tab={(win.data?.tab as 'weather' | 'sound' | 'light') ?? 'weather'} bind:selectedSource
          roster={table.roster} reports={table.playbackReports}
          onChange={(patch, darkness) => master.actions.setAtmosphere(patch, darkness)}
          onLight={(light, patch) => master.actions.updateLight(light, patch)} onWall={(wall, patch) => master.actions.updateWall(wall, patch)}
          onAudio={(a) => sound?.audioAction(a)} onPlace={(track, r) => { pendingRadius = r; pendingSound = track }}
          onPreview={(track) => { if (track) void sound?.enable(); preview = track }} previewId={preview?.id}
          calendar={table.calendar} onHoverLight={hoverLight} />
      {:else if win.kind === 'props' && master && isMaster}
        <div class="pad">
          {#if selToken}
            <TokenProps token={selToken} {table} {link} actions={master.actions} />
            {#key selToken.id}<div class="sep"><EconomyPanel token={selToken} {table} {link} manage /></div>{/key}
          {:else if selObject && chestOf(selObject)}
            {#key selObject.id}<EconomyPanel object={selObject} {table} {link} manage />{/key}
          {:else if selObject}<ItemProps objects={table.objects} object={selObject} actions={master.actions} />
          {:else if selNote}<ItemProps walls={table.walls} note={selNote} actions={master.actions}
            trap={table.gameSystem?.id === 'dnd5e' ? trapRules : undefined} />
          {:else if selMechanism}<MechanismProps mechanism={selMechanism} {table} {link} />
          {:else if selZone}
            {#key selZone.id}<ZoneProps zone={selZone} {table} {link} onPickPoint={pickPoint}
              onPickSound={(done) => pickMedia('Медиатека · звук зоны', { accept: 'sound', button: 'Взять звук', onPick: done })}
              rules={table.gameSystem?.id === 'dnd5e' ? ZONE_RULES : []} rule={table.gameSystem?.id === 'dnd5e' ? zoneRule : undefined} />{/key}
          {:else if selWall || selLight}<WallProps wall={selWall} light={selLight} actions={master.actions} lock={table.gameSystem?.id === 'dnd5e' ? doorLock : undefined} />
          {:else}<p class="gone">Выберите токен, объект, стену, свет, зону или заметку на карте.</p>{/if}
        </div>
      {:else if win.kind === 'economy'}
        <div class="pad">
          {#if shopOf(selToken) || chestOf(selObject)}
            {#key selToken?.id ?? selObject?.id}<EconomyPanel token={selToken} object={selObject} {table} {link} onClose={() => ui.windows.close(win.id)} />{/key}
          {:else}<p class="gone">Выберите лавку или сундук на карте.</p>{/if}
        </div>
      {:else if win.kind === 'lock'}
        {@const door = [...table.vision.doors, ...table.walls].find((w) => w.id === (win.data as { id?: string } | undefined)?.id)}
        <div class="pad">
          {#if door?.door?.locked}<LockPanel target={{ kind: 'door', id: door.id }} lock={lockOf(door)} at={{ x: (door.x1 + door.x2) / 2, y: (door.y1 + door.y2) / 2 }} {table} {link} onClose={() => ui.windows.close(win.id)} />
          {:else}<p>Дверь больше не заперта.</p>
            {#if door}<button class="b primary" onclick={() => { link.send({ type: 'toggleDoor', id: door.id }); ui.windows.close(win.id) }}>Открыть дверь</button>{/if}
          {/if}
        </div>
      {:else if win.kind === 'own' && isMaster}
        <OwnList {table} {link} onEdit={(id, kind, name) => ui.windows.open(`ownedit:${id}`, 'ownedit', name, { id, kind }, { w: 560, h: 620 })} />
      {:else if win.kind === 'ownedit' && isMaster}
        <OwnEditor id={win.data?.id as string} kind={win.data?.kind as OwnKind} {table} {link} onTitle={(t) => (win.title = t)} />
      {:else if win.kind === 'recipes'}
        <RecipesWindow {table} {link} />
      {:else if win.kind === 'settings'}
        <SettingsWindow {table} {link} onBoundaries={openBoundaries} />
      {:else if win.kind === 'boundaries'}
        <BoundariesWindow {table} {link} />
      {:else}
        <p class="gone">Окно недоступно.</p>
      {/if}
    </AppWindow>
  {/each}
  </div>

  <div class="over">

  {#if desk}
    <HeroDesk {table} {link} bind:view={desk} current={heroId} {onPickHero} {onChoose} {play} />
  {/if}
  {#if table.readyFor}
    {@const t = table.tokens.find((x) => x.id === table.readyFor)}
    {#if t}<ReadyDialog token={t} {table} {link} acts={t.character ? play.acts(t.character) : []} onClose={() => (table.readyFor = null)} />{/if}
  {/if}
  {#if play.variantPick}
    {@const pick = play.variantPick}
    <div class="shown" role="dialog" aria-modal="true" aria-label="Вариант: {pick.label}">
      <div class="glass" style="padding:16px;max-width:360px">
        <strong>{pick.label}</strong>
        <div class="chips" style="margin:10px 0 12px">
          {#each pick.options as o (o.id)}
            <button class="chip" class:on={pick.pick === o.id} onclick={() => (pick.pick = o.id)}>{o.name}</button>
          {/each}
        </div>
        <button class="b primary" onclick={() => { const { choose, pick: id } = pick; play.variantPick = null; choose(id) }}>Продолжить</button>
        <button class="b ghost" onclick={() => (play.variantPick = null)}>Отмена</button>
      </div>
    </div>
  {:else if play.transformation}
    {@const pick = play.transformation}
    <div class="shown" role="dialog" aria-modal="true" aria-label="Форма зверя">
      <div class="glass" style="padding:16px;max-width:400px">
        <strong>Превращение · форма зверя</strong>
        <p>Показатель опасности зверя не должен превышать уровень или ПО цели. После выбора формы укажите цель на карте.</p>
        <select class="f" aria-label="Зверь" style="width:100%;margin-bottom:12px" bind:value={pick.beast}>
          {#each (table.wikiCatalog ?? []).filter(b => b.id.startsWith('monster/') && b.subtitle.toLowerCase().includes('· зверь')) as beast}
            <option value={beast.id.slice(8)}>{beast.title} · {beast.subtitle.split('·')[1]}</option>
          {/each}
        </select>
        <button class="b primary" disabled={!pick.beast} onclick={() => { const {choose,beast} = pick; play.transformation=null; choose(beast) }}>Продолжить</button>
        <button class="b ghost" onclick={() => play.transformation=null}>Отмена</button>
      </div>
    </div>
  {:else if play.replacement}
    {@const change = play.replacement}
    <div class="shown" role="dialog" aria-modal="true" aria-label="Смена концентрации">
      <div class="glass" style="padding:16px;max-width:380px">
        <strong>Сменить концентрацию?</strong>
        <p>Когда вы начнёте творить «{change.next}», заклинание «{change.old}» прекратит действовать.</p>
        <button class="b primary" onclick={() => { const resume = change.resume; play.replacement = null; resume() }}>Продолжить</button>
        <button class="b ghost" onclick={() => play.replacement = null}>Отмена</button>
      </div>
    </div>
  {/if}
  {#if isMaster && table.combatReward && table.combatReward.combat === table.combat?.id}
    <RewardDialog reward={table.combatReward} {table} {link} />
  {/if}
  {#if isMaster && groupRest}
    <RestDialog heroes={table.characters.filter((c) => table.tokens.some((t) => t.character === c.id))} {link} onClose={() => (groupRest = false)} />
  {/if}
  {#if restHero && table.character(restHero)}
    <RestDialog heroes={[table.character(restHero)!]} {link} onClose={() => (restHero = null)} />
  {/if}
  {#if wikiOpen}
    <Wiki {table} {link} {isMaster} onClose={() => (wikiOpen = false)} onTemplate={setTemplate} onToken={isMaster ? placeMonster : undefined} onSheet={openSheet} />
  {/if}
  {#if helpOpen}
    <HotkeyHelp tools={helpTools} {isMaster} {editing} onClose={() => (helpOpen = false)} />
  {/if}
  {#if tour !== 'off' && table.gameSystem?.id === 'dnd5e'}
    <div class="tour-slot" class:phone>
      <Tour ctx={{ table, heroId, gateOpen }} asking={tour === 'ask'} onStart={() => (tour = 'on')} onEnd={() => (tour = 'off')} />
    </div>
  {/if}
  {#if macro}
    {@const m = macro}
    <MacroWindow {play} slot={m.slot} onSave={(s) => { m.save(s); macro = null }} onClose={() => (macro = null)} />
  {/if}
  {#if table.shownImage && shownImageUrl && !shownImageClosed}
    <div class="image-show" role="dialog" aria-modal="true" aria-label="Показанная картинка">
      {#if isVideo(table.shownImage.asset)}<video src={shownImageUrl} autoplay loop muted playsinline></video>
      {:else}<img src={shownImageUrl} alt="Картинка от мастера" />{/if}
      <div class="image-acts">
        {#if isMaster && table.shownImage.to}<span class="to">{shownTo(table, table.shownImage.to)}</span>{/if}
        <button class="b sm" onclick={() => (shownImageClosed = true)}>Закрыть</button>
        {#if isMaster}<button class="b sm" onclick={() => link.send({ type: 'showImage', asset: null, to: [], keep: false })}>Скрыть у всех</button>{/if}
      </div>
    </div>
  {/if}
  {#if reading}
    <div class="image-show" role="dialog" aria-modal="true" aria-label={reading.title}>
      {#if readingUrl}
        {#if isVideo(reading.asset!)}<video src={readingUrl} autoplay loop muted playsinline></video>
        {:else}<img src={readingUrl} alt={reading.title} />{/if}
      {/if}
      <div class="image-acts"><span class="to">{reading.title}</span><button class="b sm" onclick={() => (reading = null)}>Закрыть</button></div>
    </div>
  {/if}
  {#if showing}
    <ShowDialog {table} {link} title={showing.name} asset={showing.asset} onClose={() => (showing = null)} />
  {/if}
  {#if table.wikiShown}
    <div class="shown" role="dialog" aria-modal="true">
      <div class="shown-box">
        <button class="b ghost sq close" onclick={() => (table.wikiShown = null)} title="Закрыть"><Icon name="close" size={18} /></button>
        <div class="shown-tag">{isMaster ? 'Показано игрокам' : 'Мастер показывает'}</div>
        <ArticlePage article={table.wikiShown} {table} {link} isMaster={false} onOpen={(id) => { table.wikiShown = null; openArticle(id) }} onSheet={(h) => { table.wikiShown = null; openSheet(h) }} />
      </div>
    </div>
  {/if}
  </div>
</div>

<style>
  .group-bar { position: absolute; left: 50%; bottom: 96px; transform: translateX(-50%); display: flex; gap: 6px; align-items: center; padding: 6px 10px; background: var(--panel, #1d1914); border: 1px solid var(--brass, #8a6d3b); border-radius: 6px; pointer-events: auto; z-index: 5; }
  .sound-ask { position: absolute; top: 10px; left: 50%; transform: translateX(-50%); z-index: 40; pointer-events: auto; box-shadow: 0 4px 16px #000a; }
  .hidden { display: none; }
  .tour-slot { position: absolute; left: 60px; bottom: 130px; }
  .tour-slot.phone { left: 8px; right: 8px; bottom: auto; top: 60px; }
  .screen { height: 100%; position: relative; overflow: hidden; background: #0b0a09; }
  .stage { position: absolute; inset: 0; }
  .hud-layer { position: absolute; inset: 0; pointer-events: none; z-index: 10; }
  .hud-layer > * { pointer-events: auto; }
  .read-only {
    position: absolute; left: calc((100% - var(--side)) / 2); top: 52px; transform: translateX(-50%); z-index: 30;
    width: min(560px, calc(100% - var(--side) - 200px)); display: grid; gap: 2px;
    padding: 8px 12px; border: 1px solid #b4533c; border-radius: 4px;
    background: rgba(40, 18, 14, 0.92); color: #f0ddd6; font-size: 13px; line-height: 1.35;
  }
  .read-only strong { color: #ffb09c; }
  .wins { position: absolute; inset: 0; z-index: 40; pointer-events: none; }
  .wins > :global(*) { pointer-events: auto; }
  .over { position: absolute; inset: 0; z-index: 100; pointer-events: none; }
  .over > :global(*) { pointer-events: auto; }
  .tl { position: absolute; left: 8px; z-index: 20; pointer-events: none; }
  .nav-slot { position: absolute; left: 8px; top: 8px; right: calc(var(--side) + 10px); z-index: 20; display: flex; gap: 8px; align-items: center; flex-wrap: wrap; pointer-events: none; }
  .nav-slot > :global(*) { pointer-events: auto; }
  .nav-slot.world { left: 8px; }
  .saved { display: inline-flex; align-items: center; gap: 4px; color: var(--dim); font-size: 12px; background: var(--panel); border: 1px solid var(--line); border-radius: 5px; padding: 2px 4px 2px 8px; }
  .turn { border-color: var(--accent); color: #ffb27a; background: var(--panel); }
  .bl { position: absolute; left: 8px; bottom: 8px; z-index: 21; }
  .paused { position: absolute; left: 50%; bottom: 96px; transform: translateX(-50%); z-index: 25; display: flex; align-items: center; gap: 10px; padding: 8px 18px; border-radius: 6px;
    background: rgba(16, 12, 9, .9); border: 1px solid var(--brass); box-shadow: 0 0 0 1px #000, 0 8px 24px rgba(0, 0, 0, .7); color: var(--brass-hi); font: 600 20px var(--serif); letter-spacing: 2px; text-transform: uppercase; pointer-events: auto; }
  .paused :global(svg) { animation: pause-turn 2.4s ease-in-out infinite; }
  @keyframes pause-turn { 0%, 40% { transform: rotate(0); } 50%, 90% { transform: rotate(180deg); } 100% { transform: rotate(360deg); } }
  .bc { position: absolute; left: calc((100% - var(--side)) / 2); bottom: 8px; transform: translateX(-50%); z-index: 20; }
  .zoom { position: absolute; right: var(--side); bottom: 8px; z-index: 20; display: flex; flex-direction: column; gap: 3px; }
  .zoom.hidden { display: none; }
  .opt { min-width: 40px; height: 30px; display: inline-flex; align-items: center; justify-content: center; gap: 3px; background: var(--panel); border: 1px solid var(--line); border-radius: 5px; color: var(--dim); cursor: pointer; font: 12px var(--sans); padding: 0 4px; }
  .opt.sq { width: 30px; min-width: 30px; padding: 0; }
  .saved .opt.sq { width: 26px; min-width: 26px; height: 24px; }
  .opt:hover, .opt.on { color: #fff; border-color: var(--accent); }
  .opt input { width: 34px; background: none; border: 0; color: var(--text); font: inherit; text-align: right; }
  .tl :global(.col .opt) { width: 40px; height: 32px; position: relative; }
  .opt.color input { width: 26px; height: 22px; padding: 0; border: 0; background: none; cursor: pointer; }
  .opt .lw { display: block; width: 18px; background: currentColor; border-radius: 2px; }
  .tl :global(.col .opt.tall) { height: 44px; flex-direction: column; gap: 0; }
  .tl :global(.col .opt.tall input) { width: 34px; text-align: center; }
  .tl :global(.col .opt.tall small) { font-size: 10px; line-height: 1; }
  .tl :global(.col .opt[data-tip]:hover::after) {
    content: attr(data-tip); position: absolute; left: calc(100% + 6px); top: 50%; transform: translateY(-50%); white-space: nowrap;
    background: #000e; border: 1px solid var(--line); padding: 3px 8px; border-radius: 4px; color: var(--text); font: 12px var(--sans); pointer-events: none; z-index: 5;
  }
  .notice { position: absolute; top: 48px; left: 50%; transform: translateX(-50%); z-index: 110; pointer-events: none; padding: 6px 16px; background: #000d; border: 1px solid var(--brass); border-radius: 4px; color: var(--brass-hi); font-size: 14px; }
  .hint { position: absolute; left: calc(50% + 60px); top: 48px; transform: translateX(-50%); z-index: 18; padding: 5px 14px; background: #000d; border: 1px solid var(--accent); border-radius: 4px; font-size: 13px; display: flex; gap: 8px; align-items: center; flex-wrap: wrap; max-width: calc(100% - 520px); }
  /* Мастер вселился в героя: полоса на месте подсказок, они — строкой ниже. */
  .possess { position: absolute; left: calc((100% - var(--side)) / 2); top: 48px; transform: translateX(-50%); z-index: 19; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 5px 8px; background: #000d; border: 1px solid var(--accent); border-radius: 4px; font-size: 13px; max-width: calc(100% - var(--side) - 120px); pointer-events: auto; }
  .possess b { color: #ffb27a; font-weight: 600; }
  .possess small { color: var(--muted); }
  .seg { display: inline-flex; }
  .peek { display: inline-flex; align-items: center; gap: 4px; margin-left: 8px; color: var(--muted); pointer-events: auto; }
  .peek select { height: 26px; font-size: 12px; width: auto; }
  .seg .b { border-radius: 4px 0 0 4px; }
  .seg .b + .b { border-radius: 0 4px 4px 0; margin-left: -1px; }
  .possessed .hint:not(.tpl), .possessed .notice { top: 94px; }
  .x-slot { position: absolute; left: calc((100% - var(--side)) / 2); top: 96px; transform: translateX(-50%); z-index: 26; pointer-events: none; }
  .react-slot { position: absolute; left: calc((100% - var(--side)) / 2); bottom: 72px; transform: translateX(-50%); z-index: 42; pointer-events: none; }
  .hint b { color: #ffb27a; font-weight: 600; }
  .hint.tpl { top: auto; bottom: 72px; left: calc((100% - var(--side)) / 2); }
  .text-in { position: fixed; z-index: 70; transform: translate(-4px, -50%); }
  .text-in .f { width: 220px; }
  .pad { padding: 10px 12px; }
  .sep { border-top: 1px solid var(--line); margin-top: 10px; padding-top: 10px; }
  .gone { color: var(--dim); text-align: center; margin: 24px 10px; }
  .image-show { position: absolute; inset: 0; z-index: 70; background: rgba(0, 0, 0, .88); display: grid; place-items: center; padding: 30px; }
  .image-show img, .image-show video { max-width: 94%; max-height: 88%; object-fit: contain; border: 1px solid var(--brass); box-shadow: 0 14px 60px #000; }
  .image-acts { position: absolute; right: 18px; top: 18px; display: flex; align-items: center; gap: 6px; }
  .image-acts .to { padding: 2px 8px; border-radius: 4px; background: #000a; font-size: 13px; color: var(--text); }
  .shown { position: absolute; inset: 0; z-index: 80; background: rgba(0, 0, 0, .6); display: grid; place-items: center; padding: 30px; }
  .shown-box { position: relative; width: min(860px, 100%); max-height: 100%; overflow-y: auto; border-radius: 4px; }
  .shown-box .close { position: absolute; right: 8px; top: 8px; z-index: 3; color: #4a2e16; }
  .shown-tag { position: absolute; right: 52px; top: 14px; z-index: 3; font: 13px var(--sans); color: var(--rubric); }
  /* Телефон игрока: инструменты и хотбар прячутся, боковая панель — на весь экран. */
  .phone .tl, .phone .bl, .phone .bc, .phone .zoom { display: none; }
  .phone .react-slot { left: 50%; top: 104px; bottom: auto; z-index: 55; }
  .phone .nav-slot { top: 58px; left: 8px; right: 8px; }
  .phone :global(.sidebar.collapsed) { display: none; }
  .phone :global(.sidebar:not(.collapsed)) { top: 55px; bottom: 56px; width: 100%; z-index: 45; }
  @media (max-width: 900px) {
    /* Открытая панель лежит поверх карты, нижние элементы под неё не сдвигаются. */
    .screen { --side: 46px !important; }
    .bl { display: none; }
    .hint { max-width: calc(100% - 120px); }
  }
</style>
