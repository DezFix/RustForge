<!-- Панель героя внизу экрана игрока (экран 5): кольцо здоровья, щит КЗ,
     ячейки-самоцветы, действия (клик = бросок, клавиши 1–9). -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Character } from '../protocol/Character'
  import type { SheetRoll } from '../protocol/SheetRoll'
  import type { TableLink } from '../table/state.svelte'
  import type { HeroActions } from './heroes'
  import Medallion from './Medallion.svelte'
  import ItemArt from './ItemArt.svelte'
  import { findClass, findItem, findSpecies, findSpell, signed, srd } from './srd'
  import RestDialog from './RestDialog.svelte'

  let {
    c,
    link,
    actions,
    onSheet,
    onLevelUp,
    myTurn = false,
  }: { c: Character; link: TableLink; actions: HeroActions; onSheet: () => void; onLevelUp: () => void; myTurn?: boolean } = $props()
  const s = $derived(c.sheet)
  const d = $derived(c.derived)
  const sc = $derived(d.spellcasting)
  const nextXp = $derived(srd.meta.xp[s.level])
  const levelReady = $derived(!c.draft && nextXp !== undefined && s.xp >= nextXp)
  let resting = $state(false)
  $effect(() => { if (c.masterControlled) resting = false })
  const sub = $derived(findClass(s.class)?.subclasses.find((x) => x.id === s.subclass))
  const ring = $derived(Math.max(0, Math.min(1, d.hp / Math.max(1, d.hpMax))))
  const CIRC = 2 * Math.PI * 44
  const gear = $derived(s.inventory.filter((it) => it.equipped).slice(0, 3))

  type Slot = { key: string; icon: 'bow' | 'sword' | 'star' | 'heart' | 'flame'; name: string; mod?: string; spell: boolean; rolls: SheetRoll[] }
  const slots = $derived.by(() => {
    const out: Slot[] = d.attacks.slice(0, 5).map((a, i) => ({
      key: `a${i}`,
      icon: a.ranged ? 'bow' : 'sword',
      name: a.name,
      mod: signed(a.toHit),
      spell: false,
      rolls: [{ kind: 'attack', index: i }, { kind: 'damage', index: i }],
    }))
    const lineage = findSpecies(s.species)?.lineages.find((l) => l.id === s.lineage)
    const ids = [...(lineage?.cantrips ?? []), ...s.cantrips, ...s.backgroundFeat.spells, ...s.feats.flatMap((f) => f.spells), ...s.spells]
    for (const id of ids.filter((v, i, a) => a.indexOf(v) === i)) {
      const sp = findSpell(id)
      if (!sp?.damage || out.length >= 9) continue
      const rolls: SheetRoll[] = sp.attack ? [{ kind: 'spellAttack' }, { kind: 'spellEffect', spell: id }] : [{ kind: 'spellEffect', spell: id }]
      out.push({ key: id, icon: sp.summary.includes('восстанавлива') ? 'heart' : 'star', name: sp.name, spell: true, rolls })
    }
    return out
  })

  function fire(slot: Slot, secret = false) {
    if (c.masterControlled) return
    for (const r of slot.rolls) actions.roll(c, r, secret ? { kind: 'master' } : { kind: 'public' })
  }

  function onKey(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest('input, textarea, select') || e.ctrlKey || e.metaKey || e.altKey) return
    const n = Number(e.key)
    if (n >= 1 && n <= slots.length) fire(slots[n - 1], e.shiftKey)
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="hud">
  <button class="port" onclick={onSheet} title="Лист героя">
    <svg viewBox="0 0 96 96" aria-hidden="true">
      <circle cx="48" cy="48" r="44" fill="none" stroke="#2a0f0b" stroke-width="6" />
      <circle cx="48" cy="48" r="44" fill="none" stroke="#b0281c" stroke-width="6" stroke-linecap="round"
        stroke-dasharray="{CIRC * ring} {CIRC}" transform="rotate(-90 48 48)" />
    </svg>
    <span class="medw"><Medallion portrait={s.portrait} color={s.color} name={s.name} {link} size={72} /></span>
    <span class="hpv">{d.hp} / {d.hpMax}{s.hp.temp ? ` +${s.hp.temp}` : ''}</span>
  </button>
  <div class="who">
    <div class="nm">{s.name}</div>
    <div class="muted small">{findClass(s.class)?.name ?? ''} {s.level}{sub ? ` · ${sub.name}` : ''}</div>
    <div class="muted small">Опыт {s.xp.toLocaleString('ru')}{nextXp !== undefined ? ` / ${nextXp.toLocaleString('ru')}` : ''}</div>
    {#if c.masterControlled}<div class="tag">Героем управляет мастер</div>{/if}
    {#if levelReady && !c.masterControlled}
      <button class="b gold" title="Вы получили новый уровень" onclick={onLevelUp}>Прокачать героя</button>
    {/if}
    <button class="b ghost" onclick={() => (resting = true)} disabled={c.masterControlled || c.draft || d.hp === 0}>Отдых</button>
  </div>
  <div class="crest"><svg viewBox="0 0 56 62"><path d="M28 2l24 8v18c0 15-10 26-24 31C14 54 4 43 4 28V10z" fill="#1a130e" stroke="#c99a45" stroke-width="2.5" /></svg><b>{d.ac}</b><small>КЗ</small></div>
  <button class="crest clickable" disabled={c.masterControlled} onclick={(e) => actions.roll(c, { kind: 'initiative' }, e.shiftKey ? { kind: 'master' } : { kind: 'public' })} title="Бросить инициативу">
    <svg viewBox="0 0 56 62"><circle cx="28" cy="28" r="24" fill="#1a130e" stroke="#c99a45" stroke-width="2.5" /></svg><b>{signed(d.initiative)}</b><small>инициатива</small>
  </button>
  <div class="crest"><svg viewBox="0 0 56 62"><rect x="4" y="6" width="48" height="44" rx="6" fill="#1a130e" stroke="#c99a45" stroke-width="2.5" /></svg><b>{d.speed}</b><small>скорость</small></div>
  {#if gear.length}
    <div class="gear">
      {#each gear as it (it.id)}
        <button class="gitem" onclick={onSheet} title="{it.name} — надето">
          <ItemArt {link} seed={it.item && !it.item.includes('/') ? `item/${it.item}` : it.item || it.id} name={it.name} kind={it.kind ?? findItem(it.item)?.kind} asset={it.image} size={21} /><span>{it.name}</span>
        </button>
      {/each}
    </div>
  {/if}
  {#if sc && sc.slots.some((n) => n > 0)}
    <div class="gems">
      {#each sc.slots as n, l (l)}
        {#if n > 0}
          <div class="gr">{l + 1} кр.
            {#each Array.from({ length: n }, (_, i) => i) as i (i)}
              <button class="gem" disabled={c.masterControlled} class:f={i < n - s.slotsUsed[l]} aria-label="ячейка {l + 1} круга"
                onclick={() => {
                  const used = [...s.slotsUsed] as typeof s.slotsUsed
                  used[l] = i < n - s.slotsUsed[l] ? used[l] + 1 : Math.max(0, used[l] - 1)
                  actions.edit(c, { slotsUsed: used })
                }}></button>
            {/each}
          </div>
        {/if}
      {/each}
    </div>
  {/if}
  <span class="sp"></span>
  <div class="slots">
    {#each slots as sl, i (sl.key)}
      <button class="slot" disabled={c.masterControlled} class:spell={sl.spell} onclick={(e) => fire(sl, e.shiftKey)} title="{sl.name} — бросок ({i + 1}); Shift — тайно">
        <span class="k">{i + 1}</span>
        {#if sl.mod}<span class="m">{sl.mod}</span>{/if}
        <Icon name={sl.icon} size={26} />
        <span class="n">{sl.name}</span>
      </button>
    {/each}
  </div>
  <button class="b ember endturn" disabled={!myTurn} onclick={() => link.send({ type: 'nextTurn' })} title={myTurn ? 'Передать ход' : 'Сейчас не ваш ход'}>Конец хода</button>
</div>
{#if resting && !c.masterControlled}<RestDialog heroes={[c]} {link} onClose={() => (resting = false)} />{/if}

<style>
  .hud { height: 124px; flex: none; display: flex; align-items: center; gap: 16px; padding: 0 18px; position: relative; z-index: 3; background: var(--noise), linear-gradient(#2a2019, #130e0b); box-shadow: 0 -1px 0 #000, 0 -2px 0 var(--seam), 0 -8px 20px rgba(0, 0, 0, .6); overflow-x: auto; }
  .hud::before { content: ''; position: absolute; left: 0; right: 0; top: 0; height: 1px; background: linear-gradient(90deg, transparent, var(--brass) 50%, transparent); }
  .port { position: relative; width: 96px; height: 96px; flex: none; background: none; border: 0; padding: 0; cursor: pointer; }
  .port svg { position: absolute; inset: 0; }
  .medw { position: absolute; left: 12px; top: 12px; }
  .hpv { position: absolute; left: 50%; bottom: -6px; transform: translateX(-50%); padding: 1px 8px; background: #0c0907; border: 1px solid var(--blood); border-radius: 9px; font-size: 12px; white-space: nowrap; color: #ffd0c8; }
  .who { width: 170px; flex: none; }
  .nm { font: 22px var(--serif); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .crest { width: 56px; height: 62px; position: relative; display: grid; place-items: center; flex: none; background: none; border: 0; padding: 0; color: var(--text); }
  .crest.clickable { cursor: pointer; }
  .crest.clickable:hover b { color: var(--brass-hi); }
  .crest svg { position: absolute; inset: 0; }
  .crest b { position: relative; font: 22px var(--serif); font-weight: normal; margin-top: -6px; }
  .crest small { position: absolute; bottom: -14px; left: 50%; transform: translateX(-50%); font-size: 10px; color: var(--muted); white-space: nowrap; font-variant: small-caps; letter-spacing: .08em; }
  .gems { flex: none; display: flex; flex-direction: column; gap: 6px; }
  .gear { flex: none; display: flex; flex-direction: column; gap: 4px; max-width: 128px; }
  .gitem { display: flex; align-items: center; gap: 6px; padding: 3px 7px; border: 0; border-radius: 4px; background: rgba(0, 0, 0, .28); color: var(--brass-hi); font: 11.5px var(--serif); cursor: pointer; text-align: left; }
  .gitem:hover { background: rgba(201, 154, 69, .16); }
  .gitem span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .gr { white-space: nowrap; display: flex; align-items: center; gap: 5px; font-size: 11px; color: var(--muted); }
  .gem { width: 12px; height: 12px; transform: rotate(45deg); border: 1px solid #8a6ad0; background: #1a1428; padding: 0; cursor: pointer; }
  .gem.f { background: linear-gradient(135deg, #d8c8ff, #8a6ad0 50%, #4a3290); box-shadow: 0 0 6px rgba(155, 127, 224, .7); }
  .sp { flex: 1; }
  .slots { display: flex; gap: 8px; }
  .slot { width: 70px; height: 70px; border-radius: 5px; position: relative; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; border: 0; cursor: pointer; color: var(--brass-hi); background: radial-gradient(circle at 50% 35%, #3a2c20, #15100c); box-shadow: inset 0 0 0 1px #000, inset 0 0 0 2px var(--seam2), inset 0 2px 10px rgba(0, 0, 0, .8); }
  .slot:hover { box-shadow: inset 0 0 0 1px #000, inset 0 0 0 2px var(--brass-lo), 0 0 12px rgba(201, 154, 69, .3); }
  .slot.spell { color: #cbb8ff; }
  .slot .n { font-size: 10px; color: var(--muted); text-align: center; line-height: 1.1; padding: 0 3px; max-height: 22px; overflow: hidden; }
  .slot .k { position: absolute; left: 4px; top: 2px; font-size: 10px; color: var(--dim); }
  .slot .m { position: absolute; right: 4px; top: 2px; font-size: 10px; color: var(--brass); }
  .endturn { height: 46px; padding: 0 18px; flex: none; }
</style>
