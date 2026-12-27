<!-- Страница вики на пергаменте: буквица, характеристики, текст со ссылками
     (наведение — записка с кратким содержанием), действия и указание источника. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Article } from '../protocol/Article'
  import type { ArticleMeta } from '../protocol/ArticleMeta'
  import type { Area } from '../protocol/Area'
  import type { MonsterToken } from '../protocol/MonsterToken'
  import type { TableLink, TableState } from '../table/state.svelte'
  import { HeroActions } from '../hero/heroes'
  import { uploadItemImage } from '../hero/items'
  import WikiArtwork from './WikiArtwork.svelte'
  import ShowDialog from '../campaign/ShowDialog.svelte'
  import { findSpell, spellsOf, withSpells } from '../hero/srd'
  import { renderMarkdown } from './markdown'
  import { copyText, shownArticle, shownMeta } from '../i18n/wiki'
  import { SECTIONS, WORLD_SECTIONS } from './sections'

  let {
    article: raw,
    table,
    link,
    isMaster,
    onOpen,
    onEdit,
    onTemplate,
    onToken,
    onSheet,
  }: {
    article: Article
    table: TableState
    link: TableLink
    isMaster: boolean
    onOpen: (id: string) => void
    onEdit?: () => void
    onTemplate?: (area: Area, label: string, spell?: string) => void
    onToken?: (t: MonsterToken) => void
    /** Ссылка на персонажа — открыть его лист. */
    onSheet?: (id: string) => void
  } = $props()

  /** Текст — на языке интерфейса, механика и запросы к серверу — из `raw`. */
  const article = $derived(shownArticle(raw))

  /** Страница записи журнала; у статей без страниц — весь текст. */
  let pageId = $state('')
  const pages = $derived(article.pages ?? [])
  const current = $derived(pages.find((p) => p.id === pageId) ?? pages[0])
  const html = $derived(renderMarkdown(current ? current.body : article.body))
  const emblem = $derived([...SECTIONS, ...WORLD_SECTIONS].find((s) => s.id === article.meta.section)?.icon ?? 'book')
  const u = $derived(article.use)
  const heroes = $derived(table.characters.filter((c) => article.meta.inventoryItem || !c.draft))
  let heroPick = $state(false)
  let showing = $state(false)
  let uploading = $state(false)
  let note = $state<{ id: string; x: number; y: number } | null>(null)
  const preview = $derived.by(() => {
    const m = table.wikiCatalog?.find((m) => m.id === note?.id)
    return m && shownMeta(m)
  })
  let page: HTMLElement

  // Подсказкам у ссылок нужно оглавление.
  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })

  function byTitle(title: string): ArticleMeta | undefined {
    const norm = (s: string) => s.trim().toLowerCase().replaceAll('ё', 'е')
    const t = norm(title)
    return table.wikiCatalog?.find((m) => norm(shownMeta(m).title) === t)
  }

  /** Статья по ссылке: по id (`[[@item:…]]`) или по названию. */
  function target(a: HTMLElement): ArticleMeta | undefined {
    if (a.dataset.kind === 'actor') return undefined
    if (a.dataset.id) return table.wikiCatalog?.find((m) => m.id === a.dataset.id)
    return byTitle(a.dataset.wiki ?? '')
  }

  function over(e: MouseEvent | FocusEvent) {
    const a = (e.target as HTMLElement).closest('a.wl') as HTMLElement | null
    if (!a) { note = null; return }
    const meta = target(a)
    if (!meta) return
    const r = a.getBoundingClientRect()
    const box = page.getBoundingClientRect()
    note = { id: meta.id, x: Math.max(8, Math.min(r.left - box.left, box.width - 320)), y: r.bottom - box.top + 10 }
  }
  function click(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest('a.wl') as HTMLElement | null
    if (!a) return
    e.preventDefault()
    note = null
    if (a.dataset.kind === 'actor') {
      const id = a.dataset.id ?? ''
      if (table.character(id) && onSheet) onSheet(id)
      else table.flash(table.heroes.some((h) => h.id === id) ? 'Лист этого персонажа видят владелец и мастер.' : 'Такого персонажа нет.')
      return
    }
    const meta = target(a)
    if (meta) onOpen(meta.id)
    else table.flash(`Статьи «${a.textContent}» пока нет.`)
  }

  /** Выдаёт только мастер: игрок выбирает заклинания в листе героя. */
  function toHero(id: string) {
    heroPick = false
    if (article.meta.inventoryItem) {
      link.send({ type: 'inventory', hero: id, action: { kind: 'add', article: article.meta.id, quantity: 1 } })
      return
    }
    const c = table.character(id)
    const sp = u.spell ? findSpell(u.spell) : undefined
    if (!c || !sp) return
    const kind = sp.level === 0 ? 'cantrips' : 'spells'
    if ([c.sheet, ...(c.sheet.multi ?? [])].some((x) => x[kind].includes(sp.id)) || c.sheet.granted.includes(sp.id)) return table.flash('Это заклинание уже у героя.')
    // Класс героя, которому заклинание подходит по списку, кругу и числу подготовленных.
    const by = c.derived.casters.find((k) => sp.classes.includes(k.class)
      && (sp.level === 0 ? spellsOf(c.sheet, k.class).cantrips.length < k.cantripsMax
        : sp.level <= k.maxLevel && spellsOf(c.sheet, k.class).spells.length < k.preparedMax))
    if (by) {
      new HeroActions(table, link).edit(c, withSpells(c.sheet, by.class, kind, [...spellsOf(c.sheet, by.class)[kind], sp.id]))
      table.flash(`«${sp.name}» — герою ${c.sheet.name}.`)
    } else {
      // Дар мастера: вне списка класса и лимитов, одно применение без ячейки.
      new HeroActions(table, link).edit(c, { granted: [...c.sheet.granted, sp.id] })
      table.flash(`«${sp.name}» — дар мастера герою ${c.sheet.name}: одно применение без ячейки.`)
    }
  }

  function roll() {
    if (u.roll) link.send({ type: 'roll', formula: u.roll, label: raw.meta.title, audience: { kind: 'public' } })
  }

  async function uploadArt(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    const id = article.meta.id
    uploading = true
    try {
      const asset = await uploadItemImage(file, link, table)
      if (asset) link.send({ type: 'wikiArtwork', id, asset })
    } finally {
      uploading = false
    }
  }
</script>

{#if showing}
  <ShowDialog {table} {link} title={raw.meta.title} article={article.meta.id}
    page={pages.length > 1 && current ? { id: current.id, title: current.title } : undefined} onClose={() => (showing = false)} />
{/if}

<article class="page parch" bind:this={page} onmouseover={over} onmouseleave={() => (note = null)} onfocusin={over} onfocusout={() => (note = null)} onclick={click} onkeydown={() => {}} role="presentation">
  <div class="pagebar">
    {#if isMaster && (u.spell || article.meta.inventoryItem) && heroes.length}
      <span class="hp">
        <button class="pb2" onclick={() => (heroPick = !heroPick)}><Icon name="token" size={15} />Герою</button>
        {#if heroPick}
          <span class="menu">
            {#each heroes as h (h.id)}<button onclick={() => toHero(h.id)}>{h.sheet.name || 'Безымянный герой'}</button>{/each}
          </span>
        {/if}
      </span>
    {/if}
    {#if u.roll}<button class="pb2" onclick={roll}><Icon name="dice" size={15} />Бросить {u.roll}</button>{/if}
    {#if u.area && onTemplate}<button class="pb2" onclick={() => onTemplate(u.area!, raw.meta.title, u.spell ?? undefined)}><Icon name="ping" size={15} />Шаблон на карту</button>{/if}
    {#if u.token && isMaster && onToken}<button class="pb2" onclick={() => onToken(u.token!)}><Icon name="token" size={15} />Токен на карту</button>{/if}
    {#if isMaster}<button class="pb2" onclick={() => (showing = true)}><Icon name="broadcast" size={15} />Показать…</button>{/if}
    {#if isMaster && article.meta.pack}<button class="pb2" onclick={() => link.send({ type: 'wikiImport', id: article.meta.id, text: copyText(article.meta.id) })} title="Скопировать в «Мой мир»: статью можно будет править"><Icon name="download" size={15} />В мой мир</button>{/if}
    {#if isMaster && article.editable && onEdit}<button class="pb2" onclick={onEdit}><Icon name="quill" size={15} />Править</button>{/if}
    {#if isMaster}
      <label class="pb2 upload">
        <Icon name="quill" size={15} />{uploading ? 'Загрузка…' : 'Заменить иллюстрацию'}
        <input type="file" aria-label="Заменить иллюстрацию" accept="image/png,image/jpeg,image/webp" onchange={uploadArt} disabled={uploading} />
      </label>
      {#if article.meta.art?.custom}<button class="pb2" onclick={() => link.send({ type: 'wikiArtwork', id: article.meta.id, asset: null })} disabled={uploading}>Вернуть исходную</button>{/if}
    {/if}
  </div>
  <span class="emblem" aria-hidden="true"><Icon name={emblem} size={34} /></span>
  <div class="heading">
    <WikiArtwork {link} meta={article.meta} size={128} />
    <div>
      <h1 translate={article.editable ? 'no' : undefined}>{article.meta.title}</h1>
      <div class="sub">{article.meta.subtitle}{#if article.editable && !article.meta.visible}<span class="hidden-tag"> · скрыта от игроков</span>{/if}</div>
    </div>
  </div>
  {#if article.facts.length}
    <div class="stats">
      {#each article.facts as f (f.label)}<div><small>{f.label}</small>{f.value}</div>{/each}
    </div>
    <div class="rule"></div>
  {/if}
  {#if pages.length > 1}
    <nav class="pages" aria-label="Страницы записи">
      {#each pages as p, i (p.id)}
        <button class:on={current?.id === p.id} class:secret={p.secret} onclick={() => (pageId = p.id)}>{p.title || `Страница ${i + 1}`}{#if p.secret} · секрет{/if}</button>
      {/each}
    </nav>
  {/if}
  {#if current?.secret}<div class="secret-tag">Секрет мастера — игроки эту страницу не получают.</div>{/if}
  {#if current?.title && pages.length === 1}<h2 class="ptitle" translate="no">{current.title}</h2>{/if}
  <div class="text" translate={article.editable ? 'no' : undefined}>{@html html}</div>
  {#if article.source}
    <details class="attr">
      <summary>Источник и лицензия</summary>
      <p>{#each article.source.split(/(https?:\/\/[^\s()]*[^\s().,])/g) as part}{#if part.startsWith('https://') || part.startsWith('http://')}<a href={part} target="_blank" rel="noreferrer">{part}</a>{:else}{part}{/if}{/each}</p>
    </details>
  {/if}

  {#if note && preview}
    <div class="note parch" style="left:{note.x}px;top:{note.y}px">
      <div class="preview">
        <WikiArtwork {link} meta={preview} size={52} />
        <div><h4>{preview.title}</h4><div class="src">{preview.subtitle}</div></div>
      </div>
      {preview.summary}
      <div class="open">Открыть статью →</div>
    </div>
  {/if}
</article>

<style>
  .page { border-radius: 3px; padding: 30px 48px 56px; position: relative; min-height: 100%; }
  .pagebar { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 18px; }
  .pb2 { display: inline-flex; align-items: center; gap: 6px; padding: 5px 12px; border: 1px solid #8a6a48; border-radius: 3px; font: 14px var(--serif); font-variant: small-caps; letter-spacing: .06em; color: #4a2e16; background: rgba(255, 250, 235, .35); cursor: pointer; }
  .pb2 :global(svg) { color: var(--rubric); }
  .pb2:hover { background: rgba(255, 250, 235, .6); }
  .upload { position: relative; }
  .upload:focus-within { outline: 2px solid #2a4a8a; }
  .upload input { position: absolute; inset: 0; width: 100%; opacity: 0; cursor: pointer; }
  .hp { position: relative; }
  .heading { display: flex; align-items: center; gap: 14px; }
  .menu { position: absolute; top: 34px; left: 0; z-index: 6; display: flex; flex-direction: column; min-width: 160px; background: #f1e6cc; border: 1px solid #8a6a48; border-radius: 3px; box-shadow: 0 6px 16px rgba(0, 0, 0, .4); }
  .menu button { text-align: left; padding: 6px 12px; background: none; border: 0; font: 15px var(--serif); color: #2a1a0e; cursor: pointer; }
  .menu button:hover { background: rgba(142, 31, 23, .1); }
  h1 { font-size: 44px; color: var(--rubric); font-variant: small-caps; letter-spacing: .04em; line-height: 1; }
  .emblem { position: absolute; right: 40px; bottom: 34px; color: var(--rubric); opacity: .14; pointer-events: none; }
  .emblem :global(svg) { width: 90px; height: 90px; }
  .sub { font: italic 16px var(--serif); color: #5a4128; margin: 6px 0 4px; }
  .hidden-tag { color: var(--rubric); }
  .stats { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 8px 24px; font: 15px var(--serif); margin: 10px 0; color: #2a1a0e; }
  .stats small { display: block; font-variant: small-caps; letter-spacing: .1em; color: var(--rubric); font-size: 12px; }
  .text { max-width: 780px; }
  .text :global(p) { font: 16.5px/1.62 var(--serif); margin: 0 0 12px; color: #2a1a0e; }
  .text > :global(p:first-child::first-letter) { float: left; font-size: 64px; line-height: .85; margin: 6px 8px 0 0; color: var(--rubric); font-family: var(--serif); }
  .text :global(h2), .text :global(h3), .text :global(h4) { color: var(--rubric); font-variant: small-caps; letter-spacing: .06em; margin: 18px 0 6px; font-size: 20px; }
  .text :global(ul) { font: 16px/1.55 var(--serif); color: #2a1a0e; padding-left: 22px; margin: 0 0 12px; }
  .text :global(li) { margin-bottom: 4px; }
  .text :global(b) { color: #5a1a10; font-weight: normal; font-style: italic; }
  .text :global(table) { border-collapse: collapse; font: 14.5px var(--serif); margin: 6px 0 14px; color: #2a1a0e; }
  .text :global(th) { font-variant: small-caps; letter-spacing: .06em; font-weight: normal; color: var(--rubric); text-align: left; padding: 3px 10px 3px 4px; border-bottom: 1px solid #6a4a28; }
  .text :global(td) { padding: 4px 10px 4px 4px; border-bottom: 1px dotted rgba(106, 74, 40, .4); vertical-align: top; }
  .text :global(blockquote) { margin: 0 0 12px; padding-left: 12px; border-left: 3px solid var(--rubric); font: italic 16px var(--serif); color: #4a2e16; }
  .text :global(a.wl) { color: #2a4a8a; border-bottom: 1px dashed #2a4a8a; cursor: pointer; text-decoration: none; }
  .pages { display: flex; flex-wrap: wrap; gap: 4px; margin: 10px 0 12px; border-bottom: 1px solid rgba(106, 74, 40, .4); }
  .pages button { background: none; border: 0; border-bottom: 3px solid transparent; padding: 4px 10px; font: 15px var(--serif); font-variant: small-caps; color: #5a4128; cursor: pointer; }
  .pages button.on { color: var(--rubric); border-bottom-color: var(--rubric); }
  .pages button.secret { font-style: italic; }
  .secret-tag { font: italic 13px var(--serif); color: var(--rubric); border: 1px dashed var(--rubric); padding: 4px 10px; margin-bottom: 10px; border-radius: 3px; }
  .ptitle { color: var(--rubric); font-variant: small-caps; font-size: 22px; margin: 10px 0 6px; }
  .attr { margin-top: 26px; font: italic 11.5px var(--serif); color: #7a6448; border-top: 1px solid rgba(106, 74, 40, .4); padding-top: 8px; }
  .note { position: absolute; z-index: 5; width: 310px; padding: 14px 16px; border-radius: 2px; transform: rotate(.8deg); font: 14px/1.5 var(--serif); color: #2a1a0e; pointer-events: none; }
  .note h4 { font-size: 18px; color: #2a4a8a; font-variant: small-caps; letter-spacing: .05em; }
  .preview { display: flex; align-items: center; gap: 9px; margin-bottom: 6px; }
  .note .src { font: 11px var(--sans); color: #7a6448; margin-bottom: 6px; }
  .note .open { margin-top: 6px; font-size: 12px; color: #2a4a8a; }
  @media (max-width: 1050px) {
    .page { padding-inline: 20px; }
    .heading { flex-wrap: wrap; }
    h1 { font-size: 32px; overflow-wrap: anywhere; }
    .note { max-width: calc(100% - 16px); }
  }
  .attr summary { cursor: pointer; }
  .attr p { white-space: pre-line; overflow-wrap: anywhere; }
  .attr a { color: inherit; }
</style>
