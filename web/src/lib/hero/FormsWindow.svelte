<!-- Формы героя (мастер): добавить из бестиария или пустую, поправить облик,
     характеристики, КЗ, скорость, временные хиты и атаки. Владелец выбирает
     форму кнопкой «Сменить форму» на токене. -->
<script lang="ts">
  import { both } from '../i18n/screen'
  import Icon from '../ui/Icon.svelte'
  import Medallion from './Medallion.svelte'
  import type { Character } from './character'
  import type { HeroForm } from '../protocol/dnd5e/HeroForm'
  import type { Attack } from '../protocol/dnd5e/Attack'
  import type { TableLink, TableState } from '../table/state.svelte'
  import { uploadItemImage } from './items'

  let { c, table, link }: { c: Character; table: TableState; link: TableLink } = $props()

  const ABILITIES = ['Сил', 'Лвк', 'Тел', 'Инт', 'Мдр', 'Хар']
  const forms = $derived(c.sheet.forms)
  let query = $state('')
  let open = $state<string | null>(null)

  $effect(() => {
    if (!table.wikiCatalog) link.send({ type: 'wikiCatalog' })
  })
  const beasts = $derived.by(() => {
    const q = query.trim().toLowerCase()
    if (q.length < 2) return []
    return (table.wikiCatalog ?? [])
      .filter((a) => a.id.startsWith('monster/') && both(a.title).toLowerCase().includes(q))
      .slice(0, 8)
  })

  function save(list: HeroForm[]) {
    link.send({ type: 'setForms', hero: c.id, forms: list })
  }
  function patch(id: string, p: Partial<HeroForm>) {
    save(forms.map((f) => (f.id === id ? { ...f, ...p } : f)))
  }
  function setAttack(f: HeroForm, i: number, p: Partial<Attack>) {
    patch(f.id, { attacks: f.attacks.map((a, j) => (j === i ? { ...a, ...p } : a)) })
  }
  function addBeast(id: string) {
    link.send({ type: 'addBeastForm', hero: c.id, beast: id.slice('monster/'.length) })
    query = ''
  }
  function addBlank() {
    const id = `f${Date.now().toString(36)}`
    save([...forms, {
      id, name: 'Новая форма', beast: '', image: null, scores: [0, 0, 0, 0, 0, 0], ac: null, speed: null,
      darkvision: null, tempHp: 0, attacks: [], keepWeapons: true,
    }])
    open = id
  }
  async function upload(f: HeroForm, e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    const asset = await uploadItemImage(file, link, table)
    if (asset) patch(f.id, { image: { kind: 'upload', asset } })
  }
  const num = (e: Event) => {
    const v = (e.currentTarget as HTMLInputElement).value.trim()
    return v === '' ? null : Math.max(0, Math.round(Number(v)) || 0)
  }
  const look = (f: HeroForm) => f.image ?? (f.beast ? { kind: 'art' as const, article: `monster/${f.beast}` } : null)
</script>

<div class="pad">
  <p class="hint">Формы назначает мастер. В форме меняются характеристики, КЗ, скорость и атаки, а имя, инвентарь, опыт, хиты и место в инициативе остаются героя. Владелец выбирает форму кнопкой «Сменить форму» на токене; в бою это бонусное действие.</p>

  {#each forms as f (f.id)}
    <div class="form" class:cur={c.sheet.form === f.id}>
      <button class="row" onclick={() => (open = open === f.id ? null : f.id)} aria-expanded={open === f.id}>
        <Medallion portrait={look(f)} color={c.sheet.color} name={f.name} {link} size={34} />
        <span class="nm"><b>{f.name}</b><span class="dim small">{f.ac != null ? `КЗ ${f.ac}` : 'КЗ своя'} · {f.speed != null ? `${f.speed} фт` : 'скорость своя'} · атак: {f.attacks.length}{c.sheet.form === f.id ? ' · сейчас' : ''}</span></span>
        <Icon name={open === f.id ? 'minus' : 'plus'} size={14} />
      </button>
      {#if open === f.id}
        <div class="body">
          <label><span class="lab">Название</span>
            <input class="f" maxlength="40" value={f.name} onchange={(e) => patch(f.id, { name: (e.currentTarget as HTMLInputElement).value })} /></label>
          <div class="img">
            <label class="b sm"><Icon name="plus" size={13} />Своя картинка<input type="file" accept="image/png,image/jpeg,image/webp" hidden onchange={(e) => upload(f, e)} /></label>
            {#if f.image}<button class="b sm ghost" onclick={() => patch(f.id, { image: null })}>{f.beast ? 'Картинка существа' : 'Без картинки'}</button>{/if}
          </div>
          <span class="lab">Характеристики (пусто — свои)</span>
          <div class="six">
            {#each ABILITIES as a, i (a)}
              <label><span class="lab">{a}</span>
                <input class="f" inputmode="numeric" value={f.scores[i] || ''} placeholder="—"
                  onchange={(e) => patch(f.id, { scores: f.scores.map((v, j) => (j === i ? Math.min(30, num(e) ?? 0) : v)) as HeroForm["scores"] })} /></label>
            {/each}
          </div>
          <div class="four">
            <label><span class="lab">КЗ</span><input class="f" inputmode="numeric" value={f.ac ?? ''} placeholder="своя" onchange={(e) => patch(f.id, { ac: num(e) })} /></label>
            <label><span class="lab">Скорость, фт</span><input class="f" inputmode="numeric" value={f.speed ?? ''} placeholder="своя" onchange={(e) => patch(f.id, { speed: num(e) })} /></label>
            <label><span class="lab">Тёмн. зрение</span><input class="f" inputmode="numeric" value={f.darkvision ?? ''} placeholder="своё" onchange={(e) => patch(f.id, { darkvision: num(e) })} /></label>
            <label><span class="lab">Врем. хиты</span><input class="f" inputmode="numeric" value={f.tempHp || ''} placeholder="0" onchange={(e) => patch(f.id, { tempHp: num(e) ?? 0 })} /></label>
          </div>
          <span class="lab">Атаки формы</span>
          {#each f.attacks as a, i (i)}
            <div class="atk">
              <input class="f" maxlength="40" value={a.name} aria-label="Название атаки" onchange={(e) => setAttack(f, i, { name: (e.currentTarget as HTMLInputElement).value })} />
              <input class="f s" value={a.toHit} aria-label="Бонус попадания" title="Бонус попадания" onchange={(e) => setAttack(f, i, { toHit: Math.round(Number((e.currentTarget as HTMLInputElement).value)) || 0 })} />
              <input class="f m" value={a.damage} aria-label="Урон" title="Урон, например 1d6+2" onchange={(e) => setAttack(f, i, { damage: (e.currentTarget as HTMLInputElement).value.replace(/\s/g, '') })} />
              <input class="f m" value={a.damageType} aria-label="Вид урона" title="Вид урона" onchange={(e) => setAttack(f, i, { damageType: (e.currentTarget as HTMLInputElement).value })} />
              <button class="b sm ghost" title="Убрать атаку" aria-label="Убрать атаку" onclick={() => patch(f.id, { attacks: f.attacks.filter((_, j) => j !== i) })}><Icon name="close" size={12} /></button>
            </div>
          {/each}
          <button class="b sm" onclick={() => patch(f.id, { attacks: [...f.attacks, { name: 'Удар', toHit: 4, damage: '1d6+2', damageType: 'дробящий', note: '', ranged: false, abilityMod: 0, masteryDc: 0 }] })}><Icon name="plus" size={13} />Атака</button>
          <label class="chk"><input type="checkbox" checked={f.keepWeapons} onchange={(e) => patch(f.id, { keepWeapons: (e.currentTarget as HTMLInputElement).checked })} />Оставить и оружие героя</label>
          <button class="b ember sm" onclick={() => save(forms.filter((x) => x.id !== f.id))}><Icon name="trash" size={13} />Удалить форму</button>
        </div>
      {/if}
    </div>
  {:else}
    <p class="hint">Форм пока нет.</p>
  {/each}

  <div class="ph left">Добавить форму</div>
  <input class="f" placeholder="Существо из бестиария: волк, медведь…" bind:value={query} aria-label="Поиск существа" />
  {#each beasts as b (b.id)}
    <button class="pick" onclick={() => addBeast(b.id)}><Icon name="paw" size={14} />{b.title}<span class="dim small">{b.subtitle.replace('Бестиарий · ', '')}</span></button>
  {/each}
  <button class="b sm wide" onclick={addBlank}><Icon name="plus" size={13} />Пустая форма</button>
</div>

<style>
  .pad { padding: 10px 12px; }
  .hint { margin: 4px 0 10px; }
  .form { border: 1px solid var(--seam2); border-radius: 4px; margin-bottom: 6px; }
  .form.cur { border-color: var(--accent); }
  .row { display: flex; align-items: center; gap: 8px; width: 100%; background: none; border: 0; padding: 6px 8px; color: var(--text); cursor: pointer; text-align: left; }
  .nm { flex: 1; display: flex; flex-direction: column; }
  .body { padding: 4px 8px 8px; display: flex; flex-direction: column; gap: 6px; }
  .img { display: flex; gap: 6px; }
  .six { display: grid; grid-template-columns: repeat(6, 1fr); gap: 4px; }
  .four { display: grid; grid-template-columns: repeat(4, 1fr); gap: 4px; }
  .atk { display: flex; gap: 4px; align-items: center; }
  .atk .s { width: 44px; }
  .atk .m { width: 78px; }
  .chk { display: flex; align-items: center; gap: 8px; cursor: pointer; }
  .chk input { accent-color: var(--accent); }
  .ph { padding: 12px 0 6px; }
  .pick { display: flex; align-items: center; gap: 6px; width: 100%; background: none; border: 0; border-bottom: 1px solid var(--seam2); padding: 5px 4px; color: var(--text); cursor: pointer; text-align: left; }
  .pick:hover { color: var(--accent); }
  .pick .small { margin-left: auto; }
  .wide { width: 100%; margin-top: 8px; }
</style>
