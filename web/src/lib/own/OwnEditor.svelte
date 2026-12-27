<!-- Окно-редактор своей записи: подкласс, вид, предыстория или черта
     (макет: docs/mockup/own-content.html, блоки 1 и 2). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { ABILITIES, abilityName, skillName, srd } from '../hero/srd'
  import type { TableLink, TableState } from '../table/state.svelte'
  import type { Ability } from '../protocol/dnd5e/Ability'
  import type { OwnContent } from '../protocol/dnd5e/OwnContent'
  import type { OwnKind } from '../protocol/dnd5e/OwnKind'
  import type { Size } from '../protocol/dnd5e/Size'
  import FeatureEditor from './FeatureEditor.svelte'
  import { featureNote, featureText, levelsOf, newContent, newFeature, offered, subclassLevels, usersOf } from './own.svelte'

  let { id, kind, table, link, onTitle }: {
    id: string
    kind: OwnKind
    table: TableState
    link: TableLink
    onTitle: (title: string) => void
  } = $props()

  const plain = (c: OwnContent) => JSON.stringify(c)
  // svelte-ignore state_referenced_locally
  const saved = table.own.find((c) => c.id === id)
  // svelte-ignore state_referenced_locally
  let c = $state<OwnContent>(saved ? structuredClone(saved) : newContent(kind, id.slice(4)))
  let base = $state(saved ? plain(saved) : '')
  let feature = $state<number | null>(null)
  /** Список, который был до отправки: пришёл новый — сервер принял запись. */
  let sent: OwnContent[] | null = null

  const dirty = $derived(plain(c) !== base)
  const levels = $derived(levelsOf(c))
  const users = $derived(usersOf(id, table.characters).map((h) => h.sheet.name || h.name))
  const label = $derived({ subclass: 'Подкласс', species: 'Вид', background: 'Предыстория', feat: 'Черта' }[c.kind])
  const originFeats = $derived(srd.feats.filter((f) => f.category === 'origin' && offered(f.id, c.feat)))
  const tools = srd.items.filter((i) => i.kind === 'tool').map((i) => i.name)
  const SIZES: [Size, string][] = [['small', 'маленький'], ['medium', 'средний']]

  $effect(() => onTitle(`${label}: ${c.name.trim() || 'новая запись'}`))
  $effect(() => {
    const now = table.own.find((x) => x.id === id)
    if (!sent || table.own === sent || !now) return
    sent = null
    untrack(() => {
      c = structuredClone(now)
      base = plain(now)
      table.flash(now.open ? `«${now.name}» сохранено и открыто игрокам.` : `«${now.name}» сохранено черновиком.`)
    })
  })

  function setClass(next: string) {
    // Уровни подкласса у классов разные: умения переезжают по порядку.
    const [from, to] = [subclassLevels(c.class), subclassLevels(next)]
    for (const f of c.features) f.level = to[Math.min(Math.max(from.indexOf(f.level), 0), to.length - 1)]
    c.class = next
  }
  const flip = <T,>(list: T[], v: T, max: number) => (list.includes(v) ? list.filter((x) => x !== v) : list.length < max ? [...list, v] : list)

  function add() {
    const used = new Set(c.features.map((f) => f.level))
    c.features.push(newFeature(levels.find((l) => !used.has(l)) ?? levels[levels.length - 1]))
    feature = c.features.length - 1
  }
  function save(open: boolean) {
    const content = $state.snapshot(c) as OwnContent
    content.open = open
    for (const f of content.features) f.text = featureText(f, content)
    sent = table.own
    link.send({ type: 'saveOwn', content })
  }
</script>

{#if feature !== null && c.features[feature]}
  <FeatureEditor bind:f={c.features[feature]} content={c} {levels} onBack={() => (feature = null)}
    onRemove={() => { c.features.splice(feature!, 1); feature = null }} />
{:else}
  <div class="pad">
    <div class="fld"><span>Название</span><input class="f" bind:value={c.name} maxlength="60" aria-label="Название" /></div>
    {#if c.kind === 'subclass'}
      <div class="fld"><span>Класс</span>
        <select class="f" value={c.class} disabled={users.length > 0} aria-label="Класс" onchange={(e) => setClass(e.currentTarget.value)}>
          {#each srd.classes as k (k.id)}<option value={k.id}>{k.name}</option>{/each}
        </select>
      </div>
    {/if}
    <div class="fld"><span>Описание</span><textarea class="f" rows="2" bind:value={c.text} maxlength="2000" aria-label="Описание"></textarea></div>

    {#if c.kind === 'species'}
      <div class="fld"><span>Размер</span>
        <span class="chips">{#each SIZES as [s, name] (s)}
          <button class="chip" class:on={c.sizes.includes(s)} onclick={() => { const next = flip(c.sizes, s, 2); if (next.length) c.sizes = next }}>{name}</button>
        {/each}</span>
      </div>
      <div class="fld"><span>Скорость</span><select class="f" bind:value={c.speed} aria-label="Скорость">{#each [25, 30, 35, 40] as v (v)}<option value={v}>{v} фт</option>{/each}</select></div>
      <div class="fld"><span>Тёмное зрение</span><select class="f" bind:value={c.darkvision} aria-label="Тёмное зрение">{#each [0, 60, 120] as v (v)}<option value={v}>{v ? `${v} фт` : 'нет'}</option>{/each}</select></div>
    {:else if c.kind === 'background'}
      <div class="fld"><span>Характеристики</span><span class="chips">{@render abilities(3)}</span><small class="dim">{c.abilities.length} из 3</small></div>
      <div class="fld"><span>Навыки</span>
        <span class="chips">{#each srd.meta.skills as k (k.id)}
          <button class="chip" class:on={c.skills.includes(k.id)} disabled={c.skills.length >= 2 && !c.skills.includes(k.id)} onclick={() => (c.skills = flip(c.skills, k.id, 2))}>{skillName(k.id)}</button>
        {/each}</span><small class="dim">{c.skills.length} из 2</small>
      </div>
      <div class="fld"><span>Черта</span>
        <select class="f" value={c.feat} aria-label="Черта" onchange={(e) => { c.feat = e.currentTarget.value; c.featList = c.feat === 'magic-initiate' ? 'wizard' : '' }}>
          {#each originFeats as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
        </select>
        {#if c.feat === 'magic-initiate'}
          <select class="f" bind:value={c.featList} aria-label="Список заклинаний"><option value="cleric">список жреца</option><option value="druid">список друида</option><option value="wizard">список волшебника</option></select>
        {/if}
      </div>
      <div class="fld"><span>Инструмент</span>
        <select class="f" bind:value={c.tool} aria-label="Инструмент"><option value="">— выберите —</option>{#each tools as t (t)}<option>{t}</option>{/each}</select>
      </div>
      <p class="hint">Умений у предысторий нет: их даёт черта. Вместо набора вещей герой получает 50 зм.</p>
    {:else if c.kind === 'feat'}
      <div class="fld"><span>Вид черты</span>
        <span class="seg">
          <button class="b sm" class:on={!c.general} onclick={() => (c.general = false)}>Происхождения</button>
          <button class="b sm" class:on={c.general} onclick={() => (c.general = true)}>Общая, с 4 уровня</button>
        </span>
      </div>
      <div class="fld"><span>+1 на выбор</span><span class="chips">{@render abilities(6)}</span><small class="dim">{c.abilities.length ? '' : 'не увеличивает'}</small></div>
    {/if}

    {#if c.kind !== 'background'}
      <p class="sec">{c.kind === 'feat' ? 'Умения' : 'Умения по уровням'}</p>
      {#each c.features as f, i (i)}
        <div class="it">
          {#if f.level}<span class="lv" title="Уровень">{f.level}</span>{/if}
          <div class="m">{f.name || 'Новое умение'}<small>{featureNote(f)}</small></div>
          <button class="b sm" onclick={() => (feature = i)}>Править</button>
        </div>
      {:else}<p class="hint">Умений пока нет.</p>{/each}
    {/if}

    {#if users.length}<p class="hint">Используют: {users.join(', ')}. Правка сразу изменит их листы.</p>{/if}
    <div class="end">
      {#if c.kind !== 'background'}<button class="b" onclick={add} disabled={c.features.length >= 20}>+ Умение</button>{/if}
      <span class="sp"></span>
      <span class="tag" class:ok={base && !dirty && c.open}>{dirty ? 'не сохранено' : c.open ? 'открыто игрокам' : 'черновик'}</span>
      <button class="b" onclick={() => save(false)} title="Игроки не увидят">{c.open ? 'Скрыть в черновики' : 'Сохранить черновик'}</button>
      <button class="b primary" onclick={() => save(true)}>{c.open ? 'Сохранить' : 'Открыть игрокам'}</button>
    </div>
  </div>
{/if}

{#snippet abilities(max: number)}
  {#each ABILITIES as a (a)}
    <button class="chip" class:on={c.abilities.includes(a)} disabled={c.abilities.length >= max && !c.abilities.includes(a)} onclick={() => (c.abilities = flip<Ability>(c.abilities, a, max))}>{abilityName(a)}</button>
  {/each}
{/snippet}

<style>
  .pad { padding: 4px 12px 12px; }
  .fld { display: flex; align-items: center; gap: 8px; margin-top: 8px; }
  .fld > span:first-child { width: 112px; flex: none; color: var(--muted); font-size: 13px; }
  .fld .f { flex: 1; min-width: 0; }
  .fld .chips { flex: 1; }
  .seg { display: inline-flex; }
  .seg .b { border-radius: 0; margin-left: -1px; }
  .seg .b:first-child { border-radius: 4px 0 0 4px; }
  .seg .b:last-child { border-radius: 0 4px 4px 0; }
  .sec { margin: 14px 0 2px; font: 600 11.5px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; }
  .it { display: flex; align-items: center; gap: 8px; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .m { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .m small { display: block; color: var(--muted); font-size: 12px; }
  .lv { width: 26px; height: 26px; flex: none; display: grid; place-items: center; border: 1px solid var(--line); border-radius: 50%; color: var(--brass-hi); font-size: 12px; }
  .end { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 12px; }
  .sp { flex: 1; }
  .hint { margin: 8px 0 0; }
</style>
