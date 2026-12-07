<!-- Лист героя (экран 7): пергамент, как бумажный, но живой — всё красное с точками
     бросает кубы в летопись (Shift+клик — тайно, только мастеру). -->
<script lang="ts">
  import type { Audience } from '../protocol/Audience'
  import type { Character } from './character'
  import type { SheetRoll } from '../protocol/dnd5e/SheetRoll'
  import type { TableLink, TableState } from '../table/state.svelte'
  import type { HeroActions } from './heroes'
  import Medallion from './Medallion.svelte'
  import Inventory from './Inventory.svelte'
  import TextField from './TextField.svelte'
  import { dragSlot } from '../table/shell/play.svelte'
  import { ABILITIES, abilityName, abilityShort, findBackground, findClass, findSpecies, findSpell, signed, skillAbility, srd } from './srd'

  let { c, table, link, actions, onBuilder }: { c: Character; table: TableState; link: TableLink; actions: HeroActions; onBuilder: (step: number) => void } = $props()
  const readOnly = $derived(c.masterControlled && !table.me?.isMaster)
  const s = $derived(c.sheet)
  const d = $derived(c.derived)
  const sc = $derived(d.spellcasting)
  const cl = $derived(findClass(s.class))
  const sub = $derived(cl?.subclasses.find((x) => x.id === s.subclass))
  const lineage = $derived(findSpecies(s.species)?.lineages.find((l) => l.id === s.lineage))
  const nextXp = $derived(srd.meta.xp[s.level] ?? null)

  function roll(e: MouseEvent, r: SheetRoll) {
    if (readOnly) return
    const audience: Audience = e.shiftKey ? { kind: 'master' } : { kind: 'public' }
    actions.roll(c, r, audience)
  }

  const species = $derived(findSpecies(s.species))
  const background = $derived(findBackground(s.background))
  const identity = $derived([
    species && { id: `species/${species.id}`, label: lineage ? `${species.name} (${lineage.name.toLowerCase()})` : species.name },
    cl && { id: `class/${cl.id}`, label: `${cl.name} ${s.level}${sub ? `, ${sub.name.toLowerCase()}` : ''}` },
    background && { id: `background/${background.id}`, label: background.name },
  ].filter((entry) => !!entry))

  // --- хиты ---
  let hpDelta = $state(5)
  const token = $derived(table.tokens.find(t => t.id === table.combat?.turn && t.character === c.id)
    ?? table.tokens.find(t => t.character === c.id))
  const canSave = $derived(!!table.combat?.deathSaveAvailable && !!token && token.id === table.combat?.turn)
  function setHp(current: number) {
    if (token) return link.send({type: 'changeHp', id: token.id, change: {kind: 'heal', value: Math.max(0, current - d.hp)}})
    actions.edit(c, { hp: { ...s.hp, current: Math.max(0, Math.min(d.hpMax, current)) } })
  }
  function damage(n: number) {
    if (token) return link.send({type: 'changeHp', id: token.id, change: {kind: 'damage', value: n}})
    // Урон сначала снимает временные хиты.
    const temp = Math.max(0, s.hp.temp - n)
    const rest = Math.max(0, n - s.hp.temp)
    actions.edit(c, { hp: { ...s.hp, temp, current: Math.max(0, d.hp - rest) } })
  }

  // --- ячейки: закрашено — свободна ---
  function slotClick(level: number, i: number) {
    const total = sc?.slots[level] ?? 0
    const used = s.slotsUsed[level]
    const free = total - used
    const next = [...s.slotsUsed] as typeof s.slotsUsed
    next[level] = i < free ? used + 1 : Math.max(0, used - 1)
    actions.edit(c, { slotsUsed: next })
  }

  const knownSpells = $derived(
    [
      ...(lineage?.cantrips ?? []),
      ...s.cantrips,
      ...s.backgroundFeat.spells,
      ...s.feats.flatMap((f) => f.spells),
      ...s.spells,
    ]
      .filter((v, i, a) => a.indexOf(v) === i)
      .map((id) => findSpell(id))
      .filter((x) => !!x)
      .sort((a, b) => a.level - b.level || a.name.localeCompare(b.name)),
  )
  const SAVE_ORDER = ABILITIES
</script>

<div class="wrap">
  <article class="sheet parch">
    {#if readOnly}<div class="todo">Героем управляет мастер</div>{/if}
    {#if d.issues.length && !readOnly}
      <div class="todo">
        Не всё выбрано: {d.issues[0].text}
        <button class="lnk" onclick={() => onBuilder(d.issues[0].step)}>Открыть конструктор →</button>
      </div>
    {/if}
    <header class="sh-head">
      <Medallion portrait={s.portrait} color={s.color} name={s.name} {link} size={96} ring="#8a6a38" />
      <div class="who">
        <h1>{s.name || 'Безымянный'}</h1>
        <div class="cl">
          {#each identity as part, i (part.id)}
            {#if i} · {/if}<button class="wiki-ref" onclick={() => (actions.table.wikiTarget = part.id)}>{part.label}</button>
          {/each}
          {#if s.details.alignment}{identity.length ? ' · ' : ''}{s.details.alignment}{/if}
        </div>
        <div class="meta">
          <span>Опыт
            {#if actions.table.me?.isMaster}
              <input class="xp" aria-label="Опыт" type="number" min="0" max="999999" value={s.xp} onchange={(e) => actions.edit(c, { xp: Math.max(0, Number(e.currentTarget.value) || 0) })} />
            {:else}{s.xp.toLocaleString('ru')}{/if}
            {nextXp ? ` / ${nextXp.toLocaleString('ru')}` : ''}
          </span>
          <button class="insp" disabled={readOnly} class:on={s.inspiration} onclick={() => actions.edit(c, { inspiration: !s.inspiration })}>Вдохновение {s.inspiration ? '◆' : '◇'}</button>
          <span>Мастерство {signed(d.prof)}</span>
        </div>
      </div>
      <div class="vit">
        <div class="vb shield"><div class="n">Класс доспеха</div><b>{d.ac}</b></div>
        <div class="vb"><div class="n">Инициатива</div><b class="clk" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'initiative' })} onkeydown={() => {}}>{signed(d.initiative)}</b></div>
        <div class="vb"><div class="n">Скорость</div><b>{d.speed}</b></div>
        <div class="vb hp">
          <div class="n">Хиты</div>
          <div class="hpline"><b>{d.hp}</b><span class="max"> / {d.hpMax}</span>{#if s.hp.temp}<span class="tmp"> +{s.hp.temp} врем.</span>{/if}</div>
          <div class="bar"><i style="width:{Math.round((100 * d.hp) / Math.max(1, d.hpMax))}%"></i></div>
          {#if !readOnly}<div class="hpctl">
            <button onclick={() => damage(hpDelta)} title="Урон">−</button>
            <input type="number" min="1" max="999" bind:value={hpDelta} aria-label="Сколько" />
            <button onclick={() => setHp(d.hp + hpDelta)} title="Лечение">+</button>
            <button onclick={() => actions.edit(c, { hp: { ...s.hp, temp: hpDelta } })} title="Временные хиты">врем.</button>
          </div>
          {/if}
          <div class="small2">
            Кости хитов {s.level - s.hp.diceUsed}/{s.level} к{d.hitDie}
            {#if d.hp === 0}
              · {s.hp.deathFailures >= 3 ? 'Мёртв' : s.hp.deathSuccesses >= 3 ? 'Стабилен' : 'Без сознания'}
              · Успехи {s.hp.deathSuccesses}/3 · Провалы {s.hp.deathFailures}/3
              {#if canSave && !readOnly}<button onclick={(e) => roll(e, { kind: 'deathSave' })}>Спасбросок · d20</button>{/if}
            {/if}
          </div>
          {#each d.resources ?? [] as pool (pool.id)}
            <div class="muted small">{pool.name} · {pool.remaining} / {pool.max}
              <button class="b ghost" disabled={readOnly || pool.remaining === 0 || c.draft}
                onclick={() => link.send({ type: 'progress', action: { kind: 'spendResource', hero: c.id, resource: pool.id } })}>Потратить</button>
            </div>
          {/each}
        </div>
      </div>
    </header>
    <div class="rule" style="margin:14px 0 18px"></div>

    <div class="sh-cols">
      <div>
        {#each ABILITIES as a, i (a)}
          <div class="abx" draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'roll', hero: c.id, roll: { kind: 'ability', ability: a }, name: `Проверка: ${abilityName(a)}` })} role="group">
            <div class="n">{abilityName(a)}</div>
            <div class="m clk" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'ability', ability: a })} onkeydown={() => {}}>{signed(d.mods[i])}</div>
            <div class="v">{d.scores[i]}</div>
          </div>
        {/each}
      </div>

      <div>
        <div class="rub h">Спасброски</div><div class="rule thin"></div>
        {#each SAVE_ORDER as a (a)}
          {@const sv = d.saves.find((x) => x.ability === a)}
          <div class="sk" draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'roll', hero: c.id, roll: { kind: 'save', ability: a }, name: `Спасбросок: ${abilityName(a)}` })} role="group"><span class="p" class:on={sv?.proficient}></span>{abilityName(a)}
            <span class="val clk" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'save', ability: a })} onkeydown={() => {}}>{signed(sv?.bonus ?? 0)}</span></div>
        {/each}
        <div class="rub h" style="margin-top:18px">Навыки</div><div class="rule thin"></div>
        {#each d.skills as k (k.skill)}
          <div class="sk" draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'roll', hero: c.id, roll: { kind: 'skill', skill: k.skill }, name: srd.meta.skills.find((m) => m.id === k.skill)?.name ?? k.skill })} role="group"><span class="p" class:on={k.prof !== 'none'} class:ex={k.prof === 'expert'}></span>{srd.meta.skills.find((m) => m.id === k.skill)?.name}
            <span class="a">{abilityShort(skillAbility(k.skill)).toLowerCase()}</span>
            <span class="val clk" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'skill', skill: k.skill })} onkeydown={() => {}}>{signed(k.bonus)}</span></div>
        {/each}
        <div class="pp">Пассивное восприятие {d.passivePerception}{d.darkvision ? ` · тёмное зрение ${d.darkvision} фт` : ''}</div>
      </div>

      <div>
        <div class="rub h">Атаки</div><div class="rule thin"></div>
        <table class="atk">
          <thead><tr><th>Оружие</th><th>Попад.</th><th>Урон</th></tr></thead>
          <tbody>
            {#each d.attacks as at, i (at.name)}
              <tr title="{at.note ? `${at.note} · ` : ''}перетащите в хотбар" draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'attack', hero: c.id, index: i, name: at.name })}>
                <td>{at.name}</td>
                <td><span class="clk" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'attack', index: i })} onkeydown={() => {}}>{signed(at.toHit)}</span></td>
                <td><span class="clk" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'damage', index: i })} onkeydown={() => {}}>{at.damage}</span> <span class="dt">{at.damageType.slice(0, 4)}.</span></td>
              </tr>
            {/each}
          </tbody>
        </table>
        <div class="rub h" style="margin-top:18px">Умения</div><div class="rule thin"></div>
        <div class="feat">
          {#each d.features as f (f.source + f.name)}
            <div class="fl" title={f.source}><b>{f.name}.</b> {f.text}</div>
          {/each}
        </div>
        <div class="rub h" style="margin-top:18px">Владения</div><div class="rule thin"></div>
        <div class="feat">
          <b>Доспехи:</b> {d.armorProf}<br /><b>Оружие:</b> {d.weaponProf || '—'}<br /><b>Инструменты:</b> {d.toolProf || '—'}
        </div>
      </div>

      <div class="sheet-extra">
        {#if sc}
          <div class="sph"><span class="rub h">Заклинания</span><span class="sp"></span>
            <span class="sdc">Сл {sc.dc} · атака <span class="clk" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'spellAttack' })} onkeydown={() => {}}>{signed(sc.attack)}</span></span></div>
          <div class="rule thin"></div>
          <div class="slots">
            {#each sc.slots as n, l (l)}
              {#if n > 0}
                <span class="lv">{l + 1} кр.
                  {#each Array.from({ length: n }, (_, i) => i) as i (i)}
                    <button class="pip" disabled={readOnly} class:f={i < n - s.slotsUsed[l]} onclick={() => slotClick(l, i)} aria-label="ячейка"></button>
                  {/each}
                </span>
              {/if}
            {/each}
          </div>
          {#each knownSpells as sp (sp.id)}
            <div class="sk" title={sp.summary} draggable="true" ondragstart={(e) => dragSlot(e, { kind: 'spell', hero: c.id, spell: sp.id, name: sp.name })} role="group">
              <button class="spn wiki-ref" onclick={() => (actions.table.wikiTarget = `spell/${sp.id}`)}>{sp.name}</button>
              {#if sp.damage}<span class="clk dmg" role="button" tabindex={readOnly ? -1 : 0} aria-disabled={readOnly} onclick={(e) => roll(e, { kind: 'spellEffect', spell: sp.id })} onkeydown={() => {}}>{sp.damage}</span>{/if}
              <span class="val lvl">{sp.level ? sp.level : 'загов.'}{sp.concentration ? ' · конц.' : ''}</span>
            </div>
          {/each}
        {/if}
        <div class="rub h" style="margin-top:18px">Характер</div><div class="rule thin"></div>
        <div class="feat">
          {#if s.details.ideal}<b>Идеал.</b> {s.details.ideal}<br />{/if}
          {#if s.details.bond}<b>Привязанность.</b> {s.details.bond}<br />{/if}
          {#if s.details.flaw}<b>Слабость.</b> {s.details.flaw}{/if}
          {#if !s.details.ideal && !s.details.bond && !s.details.flaw}<i>не записан</i>{/if}
        </div>
        <div class="rub h" style="margin-top:18px">Заметки</div><div class="rule thin"></div>
        {#if readOnly}<div class="feat">{s.details.notes}</div>{:else}
        <TextField multiline rows={4} value={s.details.notes} onCommit={(v) => actions.edit(c, { details: { ...s.details, notes: v } })} placeholder="Что важно не забыть…" cls="notes" />
        {/if}
      </div>
    </div>
    <section class="equipment" aria-label="Инвентарь">
      <div class="rub h">Снаряжение</div><div class="rule thin"></div>
      <Inventory {c} {actions} />
    </section>
    {#if !readOnly}<p class="foot">Красное с точками — бросок в летопись; Shift+клик — тайно, только мастеру.</p>{/if}
  </article>
</div>

<style>
  .wrap { height: 100%; overflow-y: auto; background: radial-gradient(ellipse at center, #22190f, #0d0907); padding: 22px 26px; }
  .sheet { border-radius: 3px; padding: 26px 34px; position: relative; max-width: 1500px; margin: 0 auto; }
  .todo { margin: -10px 0 12px; padding: 6px 12px; border: 1px dashed var(--rubric); border-radius: 4px; font: 14px var(--serif); color: #5a1a10; }
  .lnk { background: none; border: 0; color: var(--rubric); cursor: pointer; font: inherit; text-decoration: underline; }
  .sh-head { display: flex; align-items: center; gap: 22px; padding-bottom: 6px; flex-wrap: wrap; }
  .who { min-width: 260px; }
  h1 { font-size: 46px; color: #2a1608; font-variant: small-caps; letter-spacing: .04em; line-height: 1; }
  .cl { font: italic 16px var(--serif); color: #5a4128; margin-top: 4px; }
  .meta { display: flex; gap: 16px; margin-top: 8px; font: 14px var(--serif); color: #5a4128; align-items: center; }
  .xp { width: 70px; background: transparent; border: 0; border-bottom: 1px solid #a08a68; font: 14px var(--serif); color: #2a1608; }
  .insp { background: none; border: 0; font: 14px var(--serif); color: #5a4128; cursor: pointer; padding: 0; }
  .insp.on { color: var(--rubric); }
  .vit { display: flex; gap: 12px; margin-left: auto; flex-wrap: wrap; }
  .vb { width: 86px; height: 82px; border: 1.5px solid #6a4a28; border-radius: 6px; text-align: center; background: rgba(255, 250, 235, .35); padding-top: 6px; }
  .vb .n { font: 11px var(--serif); font-variant: small-caps; letter-spacing: .1em; color: var(--rubric); }
  .vb b { display: block; font: 32px/1.2 var(--serif); font-weight: normal; color: #2a1608; }
  .vb b.clk { display: inline-block; }
  .vb.shield { border-radius: 6px 6px 40px 40px; }
  .vb.hp { width: 270px; height: auto; text-align: left; padding: 6px 12px 8px; }
  .hpline b { display: inline; }
  .max { font: 18px var(--serif); color: #7a6448; }
  .tmp { font: 13px var(--serif); color: #2a4a8a; }
  .bar { height: 6px; border-radius: 3px; background: rgba(106, 74, 40, .25); margin-top: 4px; }
  .bar i { display: block; height: 100%; border-radius: 3px; background: #8e1f17; }
  .hpctl { display: flex; gap: 4px; margin-top: 6px; }
  .hpctl button { height: 22px; min-width: 24px; border: 1px solid #6a4a28; background: rgba(255, 250, 235, .5); border-radius: 3px; cursor: pointer; font: 13px var(--serif); color: #2a1608; }
  .hpctl input { width: 52px; height: 22px; border: 1px solid #6a4a28; background: rgba(255, 250, 235, .5); border-radius: 3px; text-align: center; font: 13px var(--serif); }
  .small2 { font: 11.5px var(--serif); color: #7a6448; margin-top: 5px; display: flex; flex-wrap: wrap; align-items: center; gap: 3px; }
  .pip { display: inline-block; width: 12px; height: 12px; border-radius: 50%; border: 1.3px solid #6a4a28; padding: 0; background: none; cursor: pointer; vertical-align: -1px; margin-right: 3px; }
  .pip.f { background: #6a4a28; }

  .sh-cols { display: grid; grid-template-columns: 150px 1fr 1fr 1.15fr; gap: 26px; margin-top: 6px; }
  .abx { position: relative; height: 96px; margin-bottom: 18px; border: 1.5px solid #6a4a28; border-radius: 8px 8px 30px 30px; text-align: center; background: rgba(255, 250, 235, .35); }
  .abx .n { font: 12px var(--serif); font-variant: small-caps; letter-spacing: .12em; color: var(--rubric); margin-top: 6px; }
  .abx .m { display: inline-block; font: 36px/1.1 var(--serif); color: #2a1608; }
  .abx .v { position: absolute; left: 50%; bottom: -11px; transform: translateX(-50%); width: 42px; height: 24px; border-radius: 12px; background: #efe3c6; border: 1.5px solid #6a4a28; font: 14px/21px var(--serif); }
  .h { font-size: 15px; }
  .rule.thin { height: 3px; margin: 4px 0 6px; }
  .sk { display: flex; align-items: center; gap: 8px; padding: 3px 0; font: 14.5px var(--serif); border-bottom: 1px dotted rgba(106, 74, 40, .35); }
  .sk .p { width: 9px; height: 9px; transform: rotate(45deg); border: 1.2px solid #6a4a28; flex: none; }
  .sk .p.on { background: #6a4a28; }
  .sk .p.ex { background: var(--rubric); border-color: var(--rubric); }
  .sk .a { font: 10.5px var(--sans); color: #8a6a48; }
  .sk .val { margin-left: auto; font-size: 16px; color: #2a1608; }
  .sk .lvl { font-size: 13px; color: #7a6448; }
  .spn { flex: 1; }
  .wiki-ref { background: none; border: 0; padding: 0; font: inherit; text-align: left; color: #2a4a8a; cursor: pointer; text-decoration: underline dashed; text-underline-offset: 3px; }
  .wiki-ref:hover { color: var(--rubric); }
  .dmg { font-size: 13px; }
  .pp { font: italic 13px var(--serif); color: #7a6448; margin-top: 6px; }
  .clk:not([aria-disabled="true"]) { color: #7a1a12 !important; border-bottom: 1px dotted var(--rubric) !important; cursor: pointer; }
  .atk { width: 100%; border-collapse: collapse; font: 14.5px var(--serif); }
  .atk th { font-variant: small-caps; letter-spacing: .08em; font-weight: normal; color: #8a6a48; font-size: 12px; text-align: left; padding: 3px 4px; border-bottom: 1px solid #6a4a28; }
  .atk td { padding: 6px 4px; border-bottom: 1px dotted rgba(106, 74, 40, .4); }
  .dt { color: #7a6448; font-size: 12px; }
  .feat { font: 14.5px/1.55 var(--serif); }
  .feat b { font-weight: normal; font-style: italic; color: #7a1a12; }
  .fl { margin-bottom: 3px; }
  .sph { display: flex; align-items: baseline; }
  .sph .sp { flex: 1; }
  .sdc { font: 13px var(--serif); color: #5a4128; }
  .slots { display: flex; flex-wrap: wrap; gap: 4px 14px; font: 14px var(--serif); margin-bottom: 8px; }
  .wrap :global(.notes) { width: 100%; background: rgba(255, 250, 235, .35); border: 1px solid rgba(106, 74, 40, .5); border-radius: 3px; font: italic 14px var(--serif); color: #3a2412; padding: 6px 8px; }
  .foot { margin: 18px 0 0; font: italic 12px var(--serif); color: #7a6448; text-align: center; }
  .equipment { margin-top: 22px; min-width: 0; }

  @media (max-width: 1250px) { .sh-cols { grid-template-columns: 150px 1fr 1fr; } .sheet-extra { grid-column: 2 / -1; } }
  @media (max-width: 900px) { .sh-cols { grid-template-columns: 1fr 1fr; } .sheet-extra { grid-column: 1 / -1; } .sheet { padding: 18px; } }
  @media (max-width: 600px) { .sh-cols { grid-template-columns: 1fr; } h1 { font-size: 34px; } }
</style>
