<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import LangSwitch from '../i18n/LangSwitch.svelte'
  import { APP_NAME } from '../brand'
  import TableScreen from '../table/TableScreen.svelte'
  import type { HeroView } from '../hero/heroes'
  import { PlayerConnection, REJECT_TEXT } from './connection.svelte'
  import HeroPick from './HeroPick.svelte'

  const HERO_KEY = 'rustforge.hero'
  const PICKED_KEY = 'rustforge.heroPicked'
  const TOUR_KEY = 'rustforge.tour'

  const conn = new PlayerConnection(() => {
    if (requested) showPicker()
  })
  let name = $state(conn.lastName)
  let password = $state('')

  // Герой, которым играет игрок; выбор запоминается — второй раз не спрашиваем.
  let chosen = $state<string | null>(localStorage.getItem(HERO_KEY))
  let picked = $state(localStorage.getItem(PICKED_KEY) === '1')
  let desk = $state<HeroView | null>(null)
  // Обучение предлагается при первом входе за стол.
  let tour = $state<'off' | 'ask' | 'on'>(localStorage.getItem(TOUR_KEY) ? 'off' : 'ask')
  $effect(() => {
    if (tour !== 'ask') localStorage.setItem(TOUR_KEY, '1')
  })
  // Запрос ещё в пути. Переходим дальше только после назначения владельца.
  let requested = $state<string | null>(null)
  const selected = $derived(conn.table.hero(chosen))
  const owned = $derived(selected && selected.owner === conn.table.me?.id ? selected : undefined)
  const pendingHero = $derived(picked && owned && !owned.draft && !owned.approved ? owned : undefined)
  const heroId = $derived(owned?.id ?? (chosen === null
    ? conn.table.heroes.find((h) => h.owner === conn.table.me?.id && !h.draft && h.approved)?.id
    : null) ?? null)
  const hero = $derived(conn.table.character(heroId))

  function choose(id: string | null) {
    chosen = id
    picked = true
    if (id) localStorage.setItem(HERO_KEY, id)
    else localStorage.removeItem(HERO_KEY)
    localStorage.setItem(PICKED_KEY, '1')
  }

  function showPicker() {
    requested = null
    picked = false
    desk = null
    localStorage.removeItem(PICKED_KEY)
  }

  function pick(choice: string | null) {
    if (choice === null) return choose(null)
    requested = choice
  }

  function leave() {
    showPicker()
    conn.leave()
  }

  $effect(() => {
    const id = requested
    if (!id) return
    const summary = conn.table.hero(id)
    if (summary && summary.owner === conn.table.me?.id && conn.table.character(id)) {
      desk = summary.draft ? { screen: 'builder', id } : null
      requested = null
      choose(id)
    }
  })

  function submit(e: SubmitEvent) {
    e.preventDefault()
    conn.join(name, password)
  }

  $effect(() => {
    document.title = conn.room ? `${conn.room.title} · ${APP_NAME}` : APP_NAME
  })

  $effect(() => {
    if (pendingHero) desk = null
  })
</script>

{#if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me && picked && !requested && !pendingHero && (!chosen || owned)}
  <TableScreen table={conn.table} link={conn.link} bind:desk bind:tour heroId={heroId} onChoose={pick} onPickHero={showPicker}>
    {#snippet settings()}
      <button class="b sm" data-tour="pick-hero" onclick={showPicker}><Icon name="users" size={14} />Выбрать героя</button>
      {#if hero}
        <button class="b sm" data-tour="my-hero" onclick={() => (desk = { screen: hero.draft ? 'builder' : 'sheet', id: hero.id })}><Icon name="scroll" size={14} />Мой герой: {hero.sheet?.name || hero.name || 'без имени'}</button>
      {/if}
      <button class="b sm" onclick={leave} title="Встать из-за стола">Выйти из игры</button>
    {/snippet}
    {#snippet banner()}
      {#if conn.phase === 'reconnecting'}
        <div class="lost">Связь с мастером потеряна — переподключаемся…</div>
      {/if}
    {/snippet}
  </TableScreen>
{:else if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me && (requested || pendingHero)}
  <div class="screen">
    <div class="topbar">
      <span class="logo">{APP_NAME}</span>
      <span class="crumbs">{conn.room?.title ?? 'Стол'} › <b>Выбор героя</b></span>
      <span class="sp"></span>
      <button class="b sm" onclick={leave}>Выйти</button>
    </div>
    <div class="waiting">
      <h1>{pendingHero ? pendingHero.name : 'Выбираем героя…'}</h1>
      {#if pendingHero}
        <p>{pendingHero.line}</p>
        <p class="dim">Мастер должен подтвердить героя. Как только это случится, вы войдёте за стол автоматически.</p>
      {:else}
        <p class="dim">Ждём ответа сервера…</p>
      {/if}
      {#if conn.table.notice}<p role="alert">{conn.table.notice}</p>{/if}
      <button class="b sm" onclick={showPicker}>Вернуться к выбору</button>
    </div>
  </div>
{:else if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me}
  <div class="screen">
    <div class="topbar">
      <span class="logo">{APP_NAME}</span>
      <span class="crumbs">{conn.room?.title ?? 'Стол'}</span>
      <span class="sp"></span>
      <button class="b sm" onclick={leave}>Выйти</button>
    </div>
    <div class="stage">
      {#if conn.table.notice}<p role="alert">{conn.table.notice}</p>{/if}
      <HeroPick table={conn.table} link={conn.link} onPick={pick} />
    </div>
  </div>
{:else}
  <main class="join">
    <div class="about">
      {#if conn.room?.system}<span class="tag sys">{conn.room.system}</span>{/if}
      <h1>{conn.room?.title ?? 'Приглашение к столу'}</h1>
      <p>Мастер зовёт вас в игру.{#if conn.room?.scene}{' '}Сегодня: «{conn.room.scene}».{/if}</p>
    </div>
    <form class="card" onsubmit={submit}>
      <h2>Войти в игру</h2>
      <label class="lbl">Ваше имя
        <!-- svelte-ignore a11y_autofocus -->
        <input class="f" bind:value={name} maxlength="32" autocomplete="nickname" autofocus required />
      </label>
      <label class="lbl">Слово-пропуск
        <input class="f" type="password" bind:value={password} autocomplete="off" placeholder={conn.room && !conn.room.hasPassword ? 'мастер его не задал' : 'если мастер его задал'} />
      </label>
      {#if conn.error}<p class="err" role="alert">{REJECT_TEXT[conn.error]}</p>{/if}
      <button class="b primary big" disabled={conn.phase === 'connecting' || !name.trim()}>
        {conn.phase === 'connecting' ? 'Стучимся…' : 'Войти'}
      </button>
      <div class="lang"><span class="note">Язык</span><LangSwitch /></div>
      <p class="note">Имя запоминается на этом устройстве: в следующий раз вход в один щелчок.</p>
    </form>
  </main>
{/if}

<style>
  .lost {
    position: absolute; top: 0; left: 0; right: 0; z-index: 7; padding: 6px; text-align: center;
    background: #4a1c10; border-bottom: 1px solid var(--bad); color: #ffe0d6; font-size: 13px;
  }
  .waiting { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; padding: 30px; text-align: center; }
  .waiting h1 { margin: 0; font: 700 34px var(--serif); color: var(--text); }
  .waiting p { margin: 0; color: #cfc6bb; max-width: 520px; }
  .waiting .dim { color: var(--dim); }
  .join { height: 100%; display: flex; background: radial-gradient(circle at 30% 40%, #2c3a33, #0b0a09 70%); overflow: auto; }
  .about { flex: 1; padding: 60px 50px; display: flex; flex-direction: column; justify-content: flex-end; align-items: flex-start; gap: 8px; }
  .about h1 { font: 700 44px var(--serif); margin: 0; letter-spacing: 1px; color: var(--text); }
  .about p { color: #cfc6bb; max-width: 560px; margin: 0; font-size: 15px; }
  .lang { display: flex; align-items: center; gap: 8px; }
  .card {
    width: 360px; margin: auto 60px auto 0; background: var(--panel); border: 1px solid var(--line-hi); border-radius: 8px; padding: 18px;
    display: flex; flex-direction: column; gap: 10px; box-shadow: 0 8px 40px #000c; flex: none;
  }
  .card h2 { margin: 0; font: 600 20px var(--serif); color: var(--brass-hi); letter-spacing: .5px; }
  .lbl { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .note { color: var(--dim); font-size: 12px; margin: 0; }
  .err { color: #f0a8a0; font-size: 13px; margin: 0; }

  .screen { height: 100%; display: flex; flex-direction: column; background: var(--ink); }
  .topbar { display: flex; align-items: center; gap: 8px; padding: 6px 12px; background: #000a; border-bottom: 1px solid var(--line); min-height: 44px; flex: none; }
  .logo { font: 700 19px var(--serif); letter-spacing: 1px; color: var(--brass-hi); margin-right: 10px; }
  .crumbs { color: var(--dim); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .crumbs b { color: var(--text); font-weight: 600; }
  .sp { flex: 1; }
  .stage { flex: 1; min-height: 0; overflow: auto; padding: 18px; }

  @media (max-width: 700px) {
    .join { flex-direction: column; }
    .about { flex: none; padding: 40px 20px 16px; justify-content: flex-start; }
    .about h1 { font-size: 32px; }
    .card { width: auto; margin: 0 16px 24px; }
    .logo { display: none; }
    .stage { padding: 12px; }
  }
</style>
