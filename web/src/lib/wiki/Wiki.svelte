<!-- Вики (экран 8): слева оглавление (SRD + «Мой мир»), по центру поиск
     со словоформами и фильтрами, справа страница на пергаменте. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Area } from '../protocol/Area'
  import type { MonsterToken } from '../protocol/MonsterToken'
  import type { SnippetPart } from '../protocol/SnippetPart'
  import { blankPage, itemOf, type ItemDraft } from './item'
  import type { WikiFilter } from '../protocol/WikiFilter'
  import type { WikiSection } from '../protocol/WikiSection'
  import { newId, type TableLink, type TableState } from '../table/state.svelte'
  import { srd } from '../hero/srd'
  import { shownMeta } from '../i18n/wiki'
  import { locale } from '../i18n/lang'
  import { newItemTemplate } from '../hero/items'
  import ArticlePage from './ArticlePage.svelte'
  import { SECTIONS, WORLD_SECTIONS, sectionName } from './sections'
  import WikiEditor from './WikiEditor.svelte'
  import WikiArtwork from './WikiArtwork.svelte'
  import SpellForge from './SpellForge.svelte'
  import type { Homebrew } from '../hero/srd'

  let {
    table,
    link,
    isMaster,
    onClose,
    onTemplate,
    onToken,
    onSheet,
  }: {
    table: TableState
    link: TableLink
    isMaster: boolean
    onClose: () => void
    onTemplate: (area: Area, label: string, spell?: string) => void
    onToken?: (t: MonsterToken) => void
    onSheet?: (hero: string) => void
  } = $props()

  let section = $state<WikiSection | null>(null)
  let query = $state('')
  let level = $state<number | null>(null)
  let school = $state('')
  let klass = $state('')
  let cr = $state('')
  let selected = $state<string | null>(null)
  let editing = $state<{ id: string; draft: ItemDraft; isNew: boolean } | null>(null)
  /** Конструктор магии: новое заклинание (`null` в `edit`) или правка своего. */
  let forging = $state<{ edit: { id: string; homebrew: Homebrew; art?: string | null } | null } | null>(null)
  let req = 0

  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })
  $effect(() => {
    const id = table.wikiTarget
    if (id) {
      table.wikiTarget = null
      open(id)
    }
  })

  // Поиск при каждом изменении запроса или фильтров (с короткой задержкой).
  $effect(() => {
    const filter: WikiFilter = {
      section,
      level: section === 'spells' ? level : null,
      school: section === 'spells' && school ? school : null,
      class: section === 'spells' && klass ? klass : null,
      cr: section === 'monsters' && cr ? cr : null,
    }
    const q = query
    const t = setTimeout(() => {
      req = Math.max(req, table.wikiHits?.req ?? 0) + 1
      table.wikiAsk = { req, query: q, filter }
      link.send({ type: 'wikiSearch', req, query: q, filter })
    }, q ? 120 : 0)
    return () => clearTimeout(t)
  })

  const article = $derived(selected ? table.wikiCache[selected] : undefined)
  const counts = $derived.by(() => {
    const m = new Map<WikiSection, number>()
    for (const a of table.wikiCatalog ?? []) m.set(a.section, (m.get(a.section) ?? 0) + 1)
    return m
  })
  const rulesList = $derived((table.wikiCatalog ?? []).filter((a) => a.section === 'rules').map(shownMeta).sort((a, b) => a.title.localeCompare(b.title, locale)))
  const hits = $derived(table.wikiHits?.hits ?? [])
  const crs = $derived.by(() => {
    const set = new Set((table.wikiCatalog ?? []).filter((a) => a.section === 'monsters').map((a) => /ПО ([\d/]+)/.exec(a.subtitle)?.[1] ?? ''))
    const val = (s: string) => (s.includes('/') ? 1 / Number(s.split('/')[1]) : Number(s))
    return [...set].filter(Boolean).sort((a, b) => val(a) - val(b))
  })

  function open(id: string) {
    selected = id
    editing = null
    forging = null
    link.send({ type: 'wikiOpen', id })
  }
  function pickSection(s: WikiSection | null) {
    section = section === s ? null : s
    level = null
    school = ''
    klass = ''
    cr = ''
  }
  function newArticle() {
    const s: WikiSection = section && WORLD_SECTIONS.some((w) => w.id === section) ? section : 'places'
    editing = { id: `world/${newId()}`, isNew: true, draft: { section: s, title: '', summary: '', body: '', visible: false, pages: [blankPage()] } }
  }
  function newItem() {
    section = 'homebrew'
    editing = { id: `world/${newId()}`, isNew: true, draft: {
      section: 'homebrew', title: '', summary: '', body: '', visible: false, pages: [blankPage()], item: newItemTemplate(),
    } }
  }
  function edit() {
    const a = article
    if (!a) return
    const homebrew = (a.use as { homebrewSpell?: Homebrew }).homebrewSpell
    if (homebrew) {
      forging = { edit: { id: a.meta.id, homebrew, art: a.meta.art?.custom ? a.meta.art.asset : null } }
      return
    }
    editing = { id: a.meta.id, isNew: false, draft: { section: a.meta.section, title: a.meta.title, summary: a.meta.summary, body: '', visible: a.meta.visible, pages: a.pages.length ? a.pages.map((p) => ({ ...p })) : [{ ...blankPage(), body: a.body }], item: itemOf(a.use) } }
  }
  function save(d: ItemDraft) {
    if (!editing) return
    const id = editing.id
    link.send({ type: 'wikiSave', id, draft: d })
    editing = null
    selected = id
  }
  function remove() {
    if (!editing) return
    link.send({ type: 'wikiDelete', id: editing.id })
    editing = null
    selected = null
  }
  const levelOf = (sub: string) => (/^(Заговор|Cantrip)/.test(sub) ? '0' : (/(\d) круга|^Level (\d)/.exec(sub)?.slice(1).find(Boolean) ?? ''))
  const crumbs = $derived(article ? [sectionName(article.meta.section), shownMeta(article.meta).title] : [section ? sectionName(section) : 'Все разделы'])
</script>

{#snippet marked(parts: SnippetPart[])}{#each parts as p, i (i)}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}{/snippet}

<div class="wiki">
  <header class="bar">
    <button class="b ghost" onclick={onClose} title="Вернуться к столу"><Icon name="back" size={16} />К столу</button>
    <div class="logo"><Icon name="book" size={24} /><span>Вики</span></div>
    {#if article || editing}
      <button class="b ghost search-back" onclick={() => { selected = null; editing = null }}>К поиску</button>
    {/if}
    <div class="crumb">{#each crumbs as c, i (i)}{#if i}<i>›</i>{/if}{#if i === crumbs.length - 1}<b>{c}</b>{:else}{c}{/if}{/each}</div>
    <span class="sp"></span>
    {#if isMaster}
      <button class="b" onclick={() => { editing = null; forging = { edit: null } }} title="Конструктор магии: своё заклинание из блоков"><Icon name="sparkle" size={16} />Новое заклинание</button>
      <button class="b" onclick={newItem}><Icon name="sparkle" size={16} />Новый предмет</button>
      <button class="b" onclick={newArticle}><Icon name="plus" size={16} />Новая статья</button>
    {/if}
  </header>

  <div class="body" class:reading={!!(article || editing || forging)}>
    <nav class="pnl idx">
      <div class="ph">Оглавление</div>
      <div class="pb">
        {#each SECTIONS as s (s.id)}
          <button class="c" class:on={section === s.id} onclick={() => pickSection(s.id)}>
            <Icon name={s.icon} size={17} />{s.name}<span class="n">{counts.get(s.id) ?? ''}</span>
          </button>
          {#if s.id === 'rules' && section === 'rules'}
            <div class="sub">{#each rulesList as r (r.id)}<button class="c" class:on={selected === r.id} onclick={() => open(r.id)}><WikiArtwork meta={r} {link} size={23} />{r.title}</button>{/each}</div>
          {/if}
        {/each}
        <div class="world">Мой мир</div>
        {#each WORLD_SECTIONS as s (s.id)}
          <button class="c" class:on={section === s.id} onclick={() => pickSection(s.id)}>
            <Icon name={s.icon} size={17} />{s.name}<span class="n">{counts.get(s.id) ?? ''}</span>
          </button>
        {/each}
      </div>
    </nav>

    <section class="pnl mid">
      <label class="srch"><Icon name="search" size={18} /><input bind:value={query} placeholder="Поиск: «огненного шара», «спасбросок»…" /></label>
      {#if section === 'spells'}
        <div class="chips">
          {#each [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] as l (l)}
            <button class="chip" class:on={level === l} onclick={() => (level = level === l ? null : l)}>{l === 0 ? 'заговор' : `${l} круг`}</button>
          {/each}
        </div>
        <div class="chips">
          <select class="f mini" bind:value={school}><option value="">любая школа</option>{#each srd.meta.schools as s (s.id)}<option value={s.id}>{s.name}</option>{/each}</select>
          <select class="f mini" bind:value={klass}><option value="">любой класс</option>{#each srd.classes.filter((c) => c.spellcasting) as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select>
        </div>
      {:else if section === 'monsters'}
        <div class="chips">{#each crs as c (c)}<button class="chip" class:on={cr === c} onclick={() => (cr = cr === c ? '' : c)}>ПО {c}</button>{/each}</div>
      {/if}
      <div class="count dim small">
        {#if table.wikiHits}{table.wikiHits.total} {table.wikiHits.total === 1 ? 'находка' : 'находок'} · {(table.wikiHits.micros / 1000).toFixed(1)} мс{/if}
      </div>
      <div class="hits">
        {#each hits as h (h.meta.id)}
          <button class="hit" class:on={selected === h.meta.id} onclick={() => open(h.meta.id)}>
            <span class="em"><WikiArtwork meta={h.meta} {link} size={38} /></span>
            <b translate={h.meta.pack ? undefined : 'no'}>{@render marked(h.title)}</b>
            <div class="m">{h.meta.subtitle}</div>
            {#if h.snippet.length}<div class="q">{@render marked(h.snippet)}</div>{/if}
            {#if h.meta.section === 'spells'}<span class="lvl">{levelOf(h.meta.subtitle)}</span>{/if}
          </button>
        {:else}
          <p class="empty">{query ? 'Ничего не нашлось.' : 'Выберите раздел или начните искать.'}</p>
        {/each}
      </div>
    </section>

    <main class="view">
      {#if forging}
        <div class="forge">
          {#key forging.edit?.id ?? "new"}<SpellForge {table} {link} edit={forging.edit} onDone={() => {
            const id = forging?.edit?.id
            forging = null
            if (id) setTimeout(() => open(id), 300)
          }} />{/key}
        </div>
      {:else if editing}
        {#key editing.id}
          <WikiEditor initial={editing.draft} isNew={editing.isNew} {link} {table} onSave={save} onDelete={remove} onCancel={() => (editing = null)} />
        {/key}
      {:else if article}
        <div class="scroll">
          {#key article.meta.id}
            <ArticlePage {article} {table} {link} {isMaster} onOpen={open} onEdit={edit} onTemplate={(a, l, spell) => (onTemplate(a, l, spell), onClose())}
              onToken={onToken ? (t) => (onToken(t), onClose()) : undefined}
              onSheet={onSheet ? (h) => (onSheet(h), onClose()) : undefined} />
          {/key}
        </div>
      {:else}
        <div class="welcome">
          <Icon name="book" size={48} />
          <p>Правила, заклинания, бестиарий и ваш собственный мир.</p>
          <p class="dim small">Ищите словами в любой форме: «огненного шара» найдёт «Огненный шар». Наведите на синюю ссылку в статье — появится подсказка.</p>
        </div>
      {/if}
    </main>
  </div>
</div>

<style>
  .forge { display: flex; flex-direction: column; height: 100%; min-height: 0; background: var(--panel); container: forge / inline-size; }
  .wiki { position: absolute; inset: 0; z-index: 9; display: flex; flex-direction: column; background: var(--ink); }
  .bar { height: 54px; flex: none; display: flex; align-items: center; gap: 14px; padding: 0 14px; background: #000a; box-shadow: 0 2px 10px rgba(0, 0, 0, .6); position: relative; z-index: 2; }
  .logo { display: flex; align-items: center; gap: 8px; color: var(--brass-hi); font: 19px var(--serif); letter-spacing: .1em; }
  .crumb { font: 15px var(--sans); color: var(--muted); }
  .crumb i { font-style: normal; color: var(--dim); margin: 0 6px; }
  .crumb b { font-weight: normal; color: var(--text); }
  .sp { flex: 1; }
  .search-back { display: none; }
  .body { flex: 1; display: flex; min-height: 0; }
  .idx { width: 250px; flex: none; overflow-y: auto; box-shadow: 1px 0 0 #000, 2px 0 0 var(--seam); }
  .pb { padding: 0 8px 14px; display: flex; flex-direction: column; }
  .c { display: flex; align-items: center; gap: 10px; padding: 7px 10px; font: 14px var(--sans); color: #bfae92; border-radius: 3px; background: none; border: 0; cursor: pointer; text-align: left; }
  .c :global(svg) { color: var(--brass-lo); }
  .c .n { margin-left: auto; font: 11px var(--sans); color: var(--dim); }
  .c:hover { color: var(--text); }
  .c.on { background: #ff640014; color: var(--brass-hi); }
  .c.on :global(svg) { color: var(--brass-hi); }
  .sub .c { padding-left: 18px; font-size: 14px; color: var(--muted); width: 100%; }
  .world { margin: 14px 10px 4px; font: 13px var(--sans); color: var(--brass-hi); border-top: 1px solid var(--seam); padding-top: 10px; }
  .mid { width: 380px; flex: none; box-shadow: 1px 0 0 #000, 2px 0 0 var(--seam); }
  .srch { display: flex; align-items: center; gap: 10px; margin: 14px; padding: 0 14px; height: 44px; border-radius: 22px; background: #0006; box-shadow: inset 0 1px 5px #000, 0 0 0 1px var(--seam2); color: var(--brass); }
  .srch input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--text); font: 17px var(--sans); }
  .chips { padding: 0 14px 8px; }
  .mini { height: 28px; font-size: 12.5px; width: auto; flex: 1; }
  .count { padding: 0 16px 6px; min-height: 18px; }
  .hits { flex: 1; overflow-y: auto; }
  .hit { display: block; width: 100%; min-height: 61px; text-align: left; padding: 11px 48px 11px 62px; border: 0; border-bottom: 1px solid rgba(59, 45, 32, .6); position: relative; background: none; color: var(--text); cursor: pointer; }
  .hit .em { position: absolute; left: 14px; top: 12px; color: var(--brass-lo); }
  .hit.on .em { color: var(--brass-hi); }
  .hit:hover { background: rgba(240, 211, 136, .05); }
  .hit b { font: 15px var(--sans); font-weight: normal; }
  .hit .m { font-size: 11.5px; color: var(--muted); }
  .hit .q { font: 12.5px var(--sans); color: #a8977c; margin-top: 2px; }
  .hit :global(mark) { background: none; color: var(--brass-hi); border-bottom: 1px solid var(--brass); }
  .hit.on { background: #ff640014; }
  .hit.on::before { content: ''; position: absolute; left: 0; top: 8px; bottom: 8px; width: 3px; background: var(--brass-hi); box-shadow: 0 0 8px var(--brass); }
  .lvl { position: absolute; right: 16px; top: 12px; width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; font: 13px var(--sans); color: var(--brass-hi); box-shadow: 0 0 0 1px var(--brass-lo); }
  .empty { text-align: center; font: 14px var(--sans); color: var(--muted); margin-top: 30px; }
  .view { flex: 1; min-width: 0; position: relative; }
  .scroll { position: absolute; inset: 0; overflow-y: auto; padding: 18px 22px 18px 4px; }
  .welcome { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; color: var(--brass-lo); text-align: center; padding: 30px; }
  .welcome p { font: 16px var(--sans); color: var(--muted); max-width: 420px; margin: 0; }
  @media (max-width: 1100px) { .idx { width: 200px; } .mid { width: 300px; } }
  @media (max-width: 800px) { .idx { display: none; } }
  @media (max-width: 620px) {
    .bar { height: auto; min-height: 54px; padding-block: 8px; flex-wrap: wrap; gap: 8px; }
    .crumb, .view, .reading .mid { display: none; }
    .mid { width: 100%; }
    .reading .view, .search-back { display: flex; }
    .scroll { padding: 8px; }
  }
</style>
