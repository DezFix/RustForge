<!-- Умение из готовых блоков: когда, запас, что делает; внизу — что прочтёт
     игрок (макет: docs/mockup/own-content.html, блок 2). -->
<script lang="ts">
  import { ABILITIES, abilityName, srd } from '../hero/srd'
  import { CONDITIONS } from '../table/conditions'
  import type { ArmorKind } from '../protocol/dnd5e/ArmorKind'
  import type { BonusTo } from '../protocol/dnd5e/BonusTo'
  import type { OwnBlock } from '../protocol/dnd5e/OwnBlock'
  import type { OwnContent } from '../protocol/dnd5e/OwnContent'
  import type { OwnFeature } from '../protocol/dnd5e/OwnFeature'
  import type { OwnProf } from '../protocol/dnd5e/OwnProf'
  import type { OwnWhen } from '../protocol/dnd5e/OwnWhen'
  import Icon from '../ui/Icon.svelte'
  import { ARMOR, DAMAGE, DICE, ROUNDS, WHEN, abilityOf, aims, blockName, blocksFor, bonusNeeds, bonusValues, bonusesFor, featureText, isOwn, lasts, newBlock, newBonus, usesAbility } from './own.svelte'

  let { f = $bindable(), content, levels, onBack, onRemove }: {
    f: OwnFeature
    content: OwnContent
    levels: number[]
    onBack: () => void
    onRemove: () => void
  } = $props()

  let next = $state<OwnBlock['kind']>('damage')
  const kinds = $derived(blocksFor(f.when))
  const signed = (v: number) => (v > 0 ? `+${v}` : `${v}`)
  const spells = srd.spells.filter((s) => !isOwn(s.id)).sort((a, b) => a.level - b.level || a.name.localeCompare(b.name, 'ru'))
  const tools = srd.items.filter((i) => i.kind === 'tool').map((i) => i.name)
  const PROFS: [OwnProf['kind'], string][] = [['skill', 'навык'], ['save', 'спасбросок'], ['armor', 'доспех'], ['martial', 'воинское оружие'], ['tool', 'инструмент']]

  function setWhen(when: OwnWhen) {
    f.when = when
    // Что в новом режиме не работает, уходит из умения: лишнее сервер не примет.
    const ok = new Set(blocksFor(when).map(([k]) => k))
    const bonuses = new Set(bonusesFor(when).map(([k]) => k))
    f.blocks = f.blocks.filter((b) => ok.has(b.kind) && (b.kind !== 'bonus' || bonuses.has(b.to)))
    if (!ok.has(next)) next = 'bonus'
  }
  function setProf(i: number, kind: OwnProf['kind']) {
    const what: OwnProf = kind === 'skill' ? { kind, skill: 'perception' } : kind === 'save' ? { kind, ability: 'dex' }
      : kind === 'armor' ? { kind, armor: 'light' } : kind === 'tool' ? { kind, name: tools[0] } : { kind: 'martial' }
    f.blocks[i] = { kind: 'prof', what }
  }
  const taken = $derived(next === 'save' && f.blocks.some((b) => b.kind === 'save'))
</script>

<div class="pad">
  <button class="b sm ghost" onclick={onBack}><Icon name="back" size={14} />Ко всем умениям</button>
  <div class="fld"><span>Название</span><input class="f" bind:value={f.name} maxlength="60" placeholder="Название умения" aria-label="Название умения" /></div>
  {#if levels.length > 1}
    <div class="fld"><span>Уровень</span><span class="seg">{#each levels as l (l)}<button class="b sm" class:on={f.level === l} onclick={() => (f.level = l)}>{l}</button>{/each}</span></div>
  {/if}
  <div class="fld"><span>Когда</span><span class="seg">{#each WHEN as [k, name] (k)}<button class="b sm" class:on={f.when === k} onclick={() => setWhen(k)}>{name}</button>{/each}</span></div>
  {#if f.when !== 'always'}
    <div class="fld"><span>Запас</span>
      <select class="f" bind:value={f.uses} aria-label="Запас"><option value="prof">бонус мастерства</option><option value="one">1</option><option value="two">2</option><option value="free">без ограничений</option></select>
      {#if f.uses !== 'free'}
        <select class="f" value={f.short ? 'short' : 'long'} onchange={(e) => (f.short = e.currentTarget.value === 'short')} aria-label="Отдых"><option value="long">долгий отдых</option><option value="short">короткий отдых</option></select>
      {/if}
    </div>
  {/if}

  <p class="sec">Что делает</p>
  {#each f.blocks as b, i (i)}
    <div class="it">
      <span class="tag">{blockName(b.kind)}</span>
      <div class="m">
        {#if b.kind === 'damage' || b.kind === 'heal'}
          <select class="f" bind:value={b.count} aria-label="Сколько кубов">{#each Array.from({ length: 20 }, (_, n) => n + 1) as n (n)}<option value={n}>{n}</option>{/each}</select>
          <select class="f" bind:value={b.die} aria-label="Куб">{#each DICE as d (d)}<option value={d}>к{d}</option>{/each}</select>
          {#if b.kind === 'damage'}<select class="f" bind:value={b.type} aria-label="Вид урона">{#each DAMAGE as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>{/if}
          <button class="chip" class:on={b.modifier} onclick={() => (b.modifier = !b.modifier)}>+ {abilityName(abilityOf(f, content))}</button>
        {:else if b.kind === 'save'}
          <select class="f" bind:value={b.ability} aria-label="Спасбросок">{#each ABILITIES as a (a)}<option value={a}>{abilityName(a)}</option>{/each}</select>
          <button class="chip" class:on={b.half} onclick={() => (b.half = !b.half)}>при успехе половина урона</button>
        {:else if b.kind === 'condition'}
          <select class="f" bind:value={b.id} aria-label="Состояние">{#each CONDITIONS as x (x.id)}<option value={x.id}>{x.name}</option>{/each}</select>
          <button class="chip" class:on={b.repeat} onclick={() => (b.repeat = !b.repeat)}>спасбросок в конце хода</button>
        {:else if b.kind === 'bonus'}
          {@const needs = bonusNeeds(b.to)}
          <select class="f" value={b.to} aria-label="К чему бонус" onchange={(e) => (f.blocks[i] = { kind: 'bonus', ...newBonus(e.currentTarget.value as BonusTo) })}>{#each bonusesFor(f.when) as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>
          {#if needs.value}<select class="f" bind:value={b.value} aria-label="Сколько">{#each bonusValues(b.to) as v (v)}<option value={v}>{signed(v)}</option>{/each}</select>{/if}
          {#if needs.die}<select class="f" bind:value={b.die} aria-label="Кость">{#each DICE as d (d)}<option value={d}>1к{d}</option>{/each}</select>{/if}
          {#if needs.damage}<select class="f" bind:value={b.type} aria-label="Вид урона">{#each DAMAGE as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>{/if}
          {#if needs.ability}<select class="f" bind:value={b.ability} aria-label="Характеристика"><option value={null}>все</option>{#each ABILITIES as a (a)}<option value={a}>{abilityName(a)}</option>{/each}</select>{/if}
          {#if needs.skill}<select class="f" bind:value={b.skill} aria-label="Навык">{#each srd.meta.skills as k (k.id)}<option value={k.id}>{k.name}</option>{/each}</select>{/if}
        {:else if b.kind === 'spell'}
          <select class="f" bind:value={b.id} aria-label="Заклинание">{#each spells as x (x.id)}<option value={x.id}>{x.name} · {x.level ? `${x.level} круг` : 'заговор'}</option>{/each}</select>
        {:else if b.kind === 'prof'}
          <select class="f" value={b.what.kind} aria-label="Чем владеет" onchange={(e) => setProf(i, e.currentTarget.value as OwnProf['kind'])}>{#each PROFS as [k, n] (k)}<option value={k}>{n}</option>{/each}</select>
          {#if b.what.kind === 'skill'}<select class="f" bind:value={b.what.skill} aria-label="Навык">{#each srd.meta.skills as k (k.id)}<option value={k.id}>{k.name}</option>{/each}</select>
          {:else if b.what.kind === 'save'}<select class="f" bind:value={b.what.ability} aria-label="Спасбросок">{#each ABILITIES as a (a)}<option value={a}>{abilityName(a)}</option>{/each}</select>
          {:else if b.what.kind === 'armor'}<select class="f" bind:value={b.what.armor} aria-label="Доспех">{#each ARMOR as [k, n] (k)}<option value={k as ArmorKind}>{n}</option>{/each}</select>
          {:else if b.what.kind === 'tool'}<select class="f" bind:value={b.what.name} aria-label="Инструмент">{#each tools as n (n)}<option>{n}</option>{/each}</select>{/if}
        {:else}
          <textarea class="f" rows="2" bind:value={b.text} maxlength="2000" placeholder="Что происходит: решает мастер" aria-label="Текст"></textarea>
        {/if}
      </div>
      <button class="b sm sq ghost" aria-label="Убрать блок" title="Убрать блок" onclick={() => f.blocks.splice(i, 1)}><Icon name="close" size={13} /></button>
    </div>
  {:else}<p class="hint">Добавьте хотя бы один блок.</p>{/each}
  <div class="row">
    <select class="f" bind:value={next} aria-label="Блок">{#each kinds as [k, name] (k)}<option value={k}>{name}</option>{/each}</select>
    <button class="b" disabled={f.blocks.length >= 8 || taken} title={taken ? 'Спасбросок в умении один' : undefined} onclick={() => f.blocks.push(newBlock(next, f.when))}>Добавить блок</button>
  </div>

  {#if aims(f)}
    <p class="sec">На кого</p>
    <div class="row">
      <select class="f" bind:value={f.aim} aria-label="Цель"><option value="caster">на себя</option><option value="one">одно существо</option><option value="three">до трёх существ</option><option value="sphere">все в сфере</option></select>
      {#if f.aim !== 'caster'}<select class="f" bind:value={f.range} aria-label="Дальность">{#each [5, 10, 30, 60, 90, 120, 150] as v (v)}<option value={v}>{v === 5 ? 'касание' : `до ${v} фт`}</option>{/each}</select>{/if}
      {#if f.aim === 'sphere'}<select class="f" bind:value={f.radius} aria-label="Радиус">{#each [5, 10, 15, 20, 30] as v (v)}<option value={v}>радиус {v} фт</option>{/each}</select>{/if}
    </div>
  {/if}
  {#if lasts(f)}
    <div class="fld"><span>Держится</span><select class="f" bind:value={f.rounds} aria-label="Срок">{#each ROUNDS as [n, name] (n)}<option value={n}>{name}</option>{/each}</select></div>
  {/if}
  {#if usesAbility(f)}
    <div class="fld"><span>Характеристика</span>
      <select class="f" bind:value={f.ability} aria-label="Характеристика умения">
        {#if content.kind === 'subclass'}<option value={null}>по классу ({abilityName(abilityOf({ ...f, ability: null }, content))})</option>{/if}
        {#each ABILITIES as a (a)}<option value={a}>{abilityName(a)}</option>{/each}
      </select>
    </div>
  {/if}

  <div class="say"><b>{f.name || 'Новое умение'}.</b> {featureText(f, content)}</div>
  <div class="row"><button class="b sm ghost" onclick={onRemove}><Icon name="trash" size={13} />Убрать умение</button><span class="sp"></span><button class="b" onclick={onBack}>Готово</button></div>
</div>

<style>
  .pad { padding: 6px 12px 12px; }
  .fld, .row { display: flex; align-items: center; gap: 8px; margin-top: 8px; }
  .fld > span:first-child { width: 112px; flex: none; color: var(--muted); font-size: 13px; }
  .fld .f, .row .f { flex: 1; min-width: 0; }
  .seg { display: inline-flex; flex-wrap: wrap; }
  .seg .b { border-radius: 0; margin-left: -1px; }
  .seg .b:first-child { border-radius: 4px 0 0 4px; }
  .seg .b:last-child { border-radius: 0 4px 4px 0; }
  .sec { margin: 14px 0 2px; font: 600 11.5px var(--sans); color: var(--brass); text-transform: uppercase; letter-spacing: .5px; }
  .it { display: flex; align-items: flex-start; gap: 8px; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .it .tag { flex: none; margin-top: 5px; }
  .m { flex: 1; min-width: 0; display: flex; flex-wrap: wrap; gap: 4px; }
  .m .f { width: auto; max-width: 100%; }
  .m textarea { flex: 1; }
  .say { margin-top: 12px; padding: 7px 10px; border-left: 2px solid var(--brass); background: #0005; font-size: 13px; line-height: 1.45; }
  .sp { flex: 1; }
  .hint { margin: 4px 0; }
</style>
