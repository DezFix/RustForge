<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import { APP_NAME } from '../brand'
  import TableScreen from '../table/TableScreen.svelte'
  import { HeroActions, type HeroView } from '../hero/heroes'
  import { PlayerConnection, REJECT_TEXT } from './connection.svelte'
  import HeroPick from './HeroPick.svelte'

  const HERO_KEY = 'rustforge.hero'
  const PICKED_KEY = 'rustforge.heroPicked'

  const conn = new PlayerConnection()
  let name = $state(conn.lastName)
  let password = $state('')

  // Герой, которым играет игрок; выбор запоминается — второй раз не спрашиваем.
  let chosen = $state<string | null>(localStorage.getItem(HERO_KEY))
  let picked = $state(localStorage.getItem(PICKED_KEY) === '1')
  let desk = $state<HeroView | null>(null)
  /** Новый герой создан, но мастер ещё не подтвердил. */
  let pending = $state<string | null>(null)
  // Запомненный герой мог остаться от другого мира — тогда берём героя, которого
  // мастер отдал этому игроку.
  const heroId = $derived(
    conn.table.character(chosen) && conn.table.hero(chosen)?.approved
      ? chosen
      : (conn.table.heroes.find((h) => h.owner === conn.table.me?.id && !h.draft && h.approved)?.id ?? null),
  )
  const hero = $derived(conn.table.character(heroId))
  const pendingHero = $derived(pending ? conn.table.hero(pending) : undefined)
  const heroActions = new HeroActions(conn.table, conn.link)

  function choose(id: string | null) {
    chosen = id
    picked = true
    if (id) localStorage.setItem(HERO_KEY, id)
    else localStorage.removeItem(HERO_KEY)
    localStorage.setItem(PICKED_KEY, '1')
  }

  function pick(choice: string | null) {
    if (choice === 'new') {
      const id = heroActions.create('blank')
      choose(id)
      desk = { screen: 'builder', id }
      return
    }
    if (choice === 'random') {
      const id = heroActions.create('random')
      chosen = id
      pending = id
      return
    }
    if (choice && !conn.table.hero(choice)) {
      // Импорт: сервер ещё не прислал героя.
      chosen = choice
      pending = choice
      return
    }
    choose(choice)
  }

  // Как только мастер подтвердил героя, входим за стол без лишних нажатий.
  $effect(() => {
    const id = pending
    if (!id) return
    const hero = conn.table.heroes.find((h) => h.id === id)
    if (hero && !hero.draft && hero.approved) {
      pending = null
      choose(id)
    }
  })

  // Выбранный герой ждёт мастера или удалён — снова показываем выбор.
  $effect(() => {
    if (!picked || pending || !chosen) return
    const hero = conn.table.heroes.find((h) => h.id === chosen)
    if (!hero || !hero.approved) picked = false
  })

  function submit(e: SubmitEvent) {
    e.preventDefault()
    conn.join(name, password)
  }

  $effect(() => {
    document.title = conn.room ? `${conn.room.title} · ${APP_NAME}` : APP_NAME
  })
</script>

{#if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me && picked}
  <TableScreen table={conn.table} link={conn.link} bind:desk heroId={heroId} onChoose={(id) => choose(id)}>
    {#snippet settings()}
      <button class="b sm" onclick={() => { pending = null; picked = false; desk = null }}><Icon name="users" size={14} />Выбрать героя</button>
      <button class="b sm" onclick={() => (desk = { screen: 'list' })}><Icon name="users" size={14} />Герои</button>
      {#if hero}
        <button class="b sm" onclick={() => (desk = { screen: hero.draft ? 'builder' : 'sheet', id: hero.id })}><Icon name="scroll" size={14} />Мой герой: {hero.sheet?.name || hero.name || 'без имени'}</button>
      {/if}
      <button class="b sm" onclick={() => conn.leave()} title="Встать из-за стола">Выйти из игры</button>
    {/snippet}
    {#snippet banner()}
      {#if conn.phase === 'reconnecting'}
        <div class="lost">Связь с мастером потеряна — переподключаемся…</div>
      {/if}
    {/snippet}
  </TableScreen>
{:else if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me && pending}
  <div class="screen">
    <div class="topbar">
      <span class="logo">{APP_NAME}</span>
      <span class="crumbs">{conn.room?.title ?? 'Стол'} › <b>Новый герой</b></span>
      <span class="sp"></span>
      <button class="b sm" onclick={() => conn.leave()}>Выйти</button>
    </div>
    <div class="waiting">
      <h1>{pendingHero ? pendingHero.name : 'Герой создаётся…'}</h1>
      {#if pendingHero}
        <p>{pendingHero.line}</p>
        <p class="dim">Мастер должен подтвердить героя. Как только это случится, вы войдёте за стол автоматически.</p>
        <button class="b sm" onclick={() => (pending = null)}>Выбрать другого</button>
      {:else}
        <p class="dim">Ждём ответа сервера…</p>
      {/if}
    </div>
  </div>
{:else if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me}
  <div class="screen">
    <div class="topbar">
      <span class="logo">{APP_NAME}</span>
      <span class="crumbs">{conn.room?.title ?? 'Стол'} › <b>Кем вы придёте?</b></span>
      <span class="sp"></span>
      <button class="b sm" onclick={() => conn.leave()}>Выйти</button>
    </div>
    <div class="stage">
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
