<!-- «Кем вы придёте?» — выбор героя после входа (макет: экран «Выбор героя»).
     Свои и свободные герои — на выбор, занятые другими — бледные. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Medallion from '../hero/Medallion.svelte'
  import { HeroActions } from '../hero/heroes'
  import { confirmAction } from '../ui/ask.svelte'
  import type { TableLink, TableState } from '../table/state.svelte'

  let {
    table,
    link,
    onPick,
  }: {
    table: TableState
    link: TableLink
    onPick: (id: string | null) => void
  } = $props()

  const me = $derived(table.me?.id)
  const actions = $derived(new HeroActions(table, link))
  let importer: HTMLInputElement
  const ownHero = $derived(table.heroes.find((h) => h.owner === me))
  /** Перед новым героем или чужой заменой отпускаем прежнего. */
  async function releaseOwn(except?: string) {
    if (!ownHero || ownHero.id === except) return true
    const { id, name } = ownHero
    if (!(await confirmAction(`Отпустить героя «${name}» и выбрать другого?`, 'Отпустить'))) return false
    link.send({ type: 'releaseCharacter', id })
    return true
  }
  async function create(start: 'blank' | 'random') {
    if (await releaseOwn()) onPick(actions.create(start))
  }

  function status(h: { owner?: string | null; draft: boolean; approved: boolean; line: string }) {
    if (h.owner && h.owner !== me) return `играет ${table.playerName(h.owner)}`
    const line = h.draft ? 'черновик' : !h.approved ? 'ждёт подтверждения мастера' : h.line.split(' · ').slice(1, 2).join('') || h.line
    return `${line} · ${h.owner === me ? 'ваш герой' : 'свободен'}`
  }

  async function enter(id: string) {
    const h = table.hero(id)
    if (!h || (h.owner && h.owner !== me)) return table.flash('Этот герой больше недоступен.')
    if (!(await releaseOwn(h.id))) return
    if (!h.owner) link.send({ type: 'claimCharacter', id: h.id })
    onPick(id)
  }

  async function importFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    const sheet = await actions.readFile(file)
    if (!sheet) return table.flash('Это не похоже на файл героя.')
    if (!(await releaseOwn())) return
    onPick(actions.import(sheet))
  }
</script>

<input class="hidden" type="file" accept="application/json,.json" bind:this={importer} onchange={importFile} />

<section class="roster" aria-label="Выбор героя">
  <header>
    <h1>Выбор героя</h1>
    <button class="b sm" onclick={() => onPick(null)}>Войти без героя</button>
  </header>
  {#if table.heroes.length}
    <div class="picks">
      {#each table.heroes as h (h.id)}
        {@const taken = !!h.owner && h.owner !== me}
        <button class="pick" disabled={taken} onclick={() => enter(h.id)}>
          <Medallion portrait={h.portrait} color={h.color} name={h.name} {link} size={76} />
          <b>{h.name}</b><small>{status(h)}</small>
        </button>
      {/each}
    </div>
  {:else}
    <p>В этом мире пока нет героев.</p>
  {/if}
  <footer>
    <button class="b primary" onclick={() => create('blank')}><Icon name="plus" size={15} />Создать героя</button>
    <button class="b" onclick={() => create('random')}><Icon name="dice" size={15} />Случайный герой</button>
    <button class="b" onclick={() => importer.click()}><Icon name="upload" size={15} />Из файла</button>
  </footer>
</section>

<style>
  .hidden { display: none; }
  .roster { max-width: 980px; margin: auto; }
  header, footer { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  header { justify-content: space-between; margin-bottom: 16px; }
  h1 { margin: 0; font: 600 24px var(--serif); }
  p { color: var(--muted); }
  footer { margin-top: 16px; }
  .picks { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 12px; max-width: 980px; margin: 0 auto; width: 100%; }
  .pick {
    border: 1px solid var(--line); border-radius: 8px; background: var(--panel); padding: 14px; display: flex; flex-direction: column;
    align-items: center; gap: 6px; text-align: center; cursor: pointer; color: var(--text); font: inherit;
  }
  .pick:hover:not(:disabled) { border-color: var(--accent); box-shadow: 0 0 12px #ff640033 inset; }
  .pick b { font-size: 15px; }
  .pick small { color: var(--dim); font-size: 12px; }
  .pick:disabled { opacity: .5; cursor: default; }
  @media (max-width: 700px) {
    .picks { grid-template-columns: repeat(2, 1fr); gap: 8px; }
    .pick { padding: 10px 6px; }
  }
</style>
