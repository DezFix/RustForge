<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import Vista from '../ui/Vista.svelte'
  import { APP_NAME } from '../brand'
  import TableScreen from '../table/TableScreen.svelte'
  import HeroDesk from '../hero/HeroDesk.svelte'
  import HeroHud from '../hero/HeroHud.svelte'
  import { HeroActions, type HeroView } from '../hero/heroes'
  import { PlayerConnection, REJECT_TEXT } from './connection.svelte'
  import HeroPick from './HeroPick.svelte'

  const HERO_KEY = 'rustforge.hero'
  const PICKED_KEY = 'rustforge.heroPicked'

  const conn = new PlayerConnection()
  let name = $state(conn.lastName)
  let password = $state('')

  // Герой, которым играет игрок; выбор запоминается — второй раз не спрашиваем.
  let heroId = $state<string | null>(localStorage.getItem(HERO_KEY))
  let picked = $state(localStorage.getItem(PICKED_KEY) === '1')
  let desk = $state<HeroView | null>(null)
  const hero = $derived(conn.table.character(heroId))
  const heroActions = new HeroActions(conn.table, conn.link)
  /** Сейчас ход моего токена. */
  const myTurn = $derived.by(() => {
    const id = conn.table.turnToken
    const token = conn.table.tokens.find((t) => t.id === id)
    return !!token && conn.table.canMove(token)
  })

  function choose(id: string | null) {
    heroId = id
    picked = true
    if (id) localStorage.setItem(HERO_KEY, id)
    else localStorage.removeItem(HERO_KEY)
    localStorage.setItem(PICKED_KEY, '1')
  }

  function pick(choice: string | null) {
    if (choice === 'new' || choice === 'random') {
      const id = heroActions.create(choice === 'new' ? 'blank' : 'random')
      choose(id)
      desk = { screen: 'builder', id }
    } else choose(choice)
  }

  function submit(e: SubmitEvent) {
    e.preventDefault()
    conn.join(name, password)
  }

  $effect(() => {
    document.title = conn.room ? `${conn.room.title} · ${APP_NAME}` : APP_NAME
  })
</script>

{#if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me && picked}
  <TableScreen table={conn.table} link={conn.link}>
    {#snippet actions()}
      {#if myTurn}<span class="tag turn">ваш ход</span>{/if}
      <button class="b" onclick={() => (desk = { screen: 'list' })}><Icon name="users" size={16} />Герои</button>
      {#if hero}
        <button class="b" onclick={() => (desk = { screen: hero.draft ? 'builder' : 'sheet', id: hero.id })}><Icon name="scroll" size={16} />Лист героя</button>
      {/if}
      <span class="me-chip"><span class="dot" style="--c:{conn.table.me?.color}"></span>{conn.table.me?.name}</span>
      <button class="b" onclick={() => conn.leave()} title="Встать из-за стола">Выйти</button>
    {/snippet}
    {#snippet banner()}
      {#if conn.phase === 'reconnecting'}
        <div class="lost">Связь с мастером потеряна — переподключаемся…</div>
      {/if}
    {/snippet}
    {#snippet hud()}
      {#if hero && !desk}
        {#if hero.draft}
          <div class="draft-bar">Герой «{hero.sheet.name || 'без имени'}» ещё в конструкторе.
            <button class="b gold" onclick={() => (desk = { screen: 'builder', id: hero.id })}>Продолжить</button></div>
        {:else}
          <HeroHud c={hero} link={conn.link} actions={heroActions} {myTurn}
            onSheet={() => (desk = { screen: 'sheet', id: hero.id })}
            onLevelUp={() => (desk = { screen: 'sheet', id: hero.id, levelUp: true })} />
        {/if}
      {/if}
    {/snippet}
    {#snippet overlay()}
      {#if desk}
        <HeroDesk table={conn.table} link={conn.link} bind:view={desk} current={heroId} onChoose={(id) => choose(id)} />
      {/if}
    {/snippet}
  </TableScreen>
{:else}
<main class="scene">
  <Vista />
  <div class="ground"></div>
  <svg class="arch" viewBox="0 0 560 520" preserveAspectRatio="xMidYMax meet" aria-hidden="true">
    <path d="M0 520 V280 Q280 -10 560 280 V520z" fill="#16110d" />
    <path d="M70 520 V300 Q280 60 490 300 V520z" fill="#ffb24a" opacity=".12" />
    <path d="M90 520 V310 Q280 90 470 310 V520z" fill="#1a0f08" />
  </svg>
  <div class="torch l"></div>
  <div class="torch r"></div>

  {#if (conn.phase === 'online' || conn.phase === 'reconnecting') && conn.table.me && !picked}
    <section class="letter parch">
      <div class="emblem"><Icon name="d20" size={34} /></div>
      <h1 class="sc">{conn.room?.title ?? 'Приглашение к столу'}</h1>
      <p class="lead">Добро пожаловать, {conn.table.me.name}. Мастер ждёт вас за столом.</p>
      <div class="rule"></div>
      <HeroPick table={conn.table} link={conn.link} onPick={pick} />
    </section>
  {:else if conn.phase === 'online' || conn.phase === 'reconnecting'}
    <section class="letter parch"><p class="lead">Садимся за стол…</p></section>
  {:else}
    <form class="letter parch" onsubmit={submit}>
      <div class="emblem"><Icon name="d20" size={34} /></div>
      <h1 class="sc">{conn.room?.title ?? 'Приглашение к столу'}</h1>
      <p class="lead">Мастер зовёт вас в игру. Назовитесь и скажите слово-пропуск.</p>
      <div class="rule"></div>
      <label class="ink">
        <span>Ваше имя</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input bind:value={name} maxlength="32" autocomplete="nickname" autofocus required />
      </label>
      <label class="ink">
        <span>Слово-пропуск</span>
        <input bind:value={password} autocomplete="off" placeholder="если мастер его задал" />
      </label>
      {#if conn.error}
        <p class="err" role="alert">{REJECT_TEXT[conn.error]}</p>
      {/if}
      <div class="center">
        <button class="b gold big" disabled={conn.phase === 'connecting' || !name.trim()}>
          {conn.phase === 'connecting' ? 'Стучимся…' : 'Войти в игру'}
        </button>
      </div>
      <svg class="seal" viewBox="0 0 110 110" aria-hidden="true">
        <path d="M55 6 C70 4 78 14 90 18 C100 30 104 40 104 55 C106 70 96 80 90 92 C78 100 68 106 55 104 C40 106 30 98 20 92 C10 80 4 70 6 55 C4 40 12 28 20 18 C32 10 42 4 55 6z" fill="#8e1f17" />
        <circle cx="55" cy="55" r="34" fill="#a8261c" stroke="#6a1610" stroke-width="3" />
        <g transform="translate(37 37) scale(1.5)" fill="none" stroke="#5a100a" stroke-width="1.8">
          <path d="M12 2l8.7 5v10L12 22l-8.7-5V7z" /><path d="M12 2L7.5 9.5h9zM7.5 9.5L12 17l4.5-7.5" />
        </g>
      </svg>
    </form>
  {/if}
</main>
{/if}

<style>
  .me-chip { display: flex; align-items: center; gap: 8px; font: 15px var(--serif); }
  .me-chip .dot { width: 12px; height: 12px; border-radius: 50%; background: var(--c); box-shadow: 0 0 0 1px #000, 0 0 0 2px var(--brass-lo); }
  .turn { font-size: 12px; border-color: var(--brass); color: var(--brass-hi); }
  .draft-bar { flex: none; display: flex; align-items: center; justify-content: center; gap: 14px; padding: 10px; font: 15px var(--serif); color: var(--muted); background: linear-gradient(#2a2019, #130e0b); box-shadow: 0 -1px 0 #000, 0 -2px 0 var(--seam); }
  .lost {
    position: absolute; top: 0; left: 0; right: 0; z-index: 7; padding: 8px; text-align: center;
    background: linear-gradient(#5a1d10, #3a1008); border-bottom: 1px solid #c0583a; color: #ffe0c8; font: 15px var(--serif);
  }
  .scene { position: relative; height: 100%; min-height: 560px; overflow: hidden; background: #0b0809; display: grid; place-items: center; padding: 24px; }
  .ground { position: absolute; left: 0; right: 0; bottom: 0; height: 32%; background: #0b0809; }
  .arch { position: absolute; left: 50%; bottom: 0; transform: translateX(-50%); width: min(560px, 90vw); height: 75%; }
  .torch { position: absolute; bottom: 30%; width: 180px; height: 180px; border-radius: 50%; background: radial-gradient(circle, rgba(255, 176, 74, .55), rgba(255, 138, 42, .12) 45%, transparent 70%); animation: glow 3s infinite alternate; }
  .torch.l { left: calc(50% - min(330px, 48vw)); }
  .torch.r { right: calc(50% - min(330px, 48vw)); }
  @keyframes glow { to { opacity: .75; transform: scale(.95); } }

  .letter { position: relative; z-index: 1; width: min(560px, 100%); padding: 40px 48px 34px; border-radius: 3px; transform: rotate(-.5deg); }
  .emblem { text-align: center; color: var(--rubric); }
  h1 { font-size: 32px; text-align: center; color: #3a2412; line-height: 1.15; margin-top: 4px; }
  .lead { text-align: center; font-family: var(--serif); font-style: italic; font-size: 16px; color: #5a4128; margin: 8px 0 14px; }
  .ink { display: flex; align-items: flex-end; gap: 14px; margin: 18px 0; font-family: var(--serif); }
  .ink span { font-variant: small-caps; letter-spacing: .08em; color: #7a5a38; width: 140px; flex: none; font-size: 15px; }
  .ink input {
    flex: 1; min-width: 0; border: 0; border-bottom: 1px solid #8a6a48; background: transparent; outline: none;
    font: italic 21px 'Segoe Script', var(--serif); color: #1f3a6a; padding: 0 4px 2px;
  }
  .ink input::placeholder { font: italic 14px var(--serif); color: #a08a68; }
  .ink input:focus { border-bottom-color: var(--rubric); }
  .err { text-align: center; color: var(--rubric); font-family: var(--serif); font-size: 15px; margin: 4px 0 0; }
  .center { text-align: center; margin-top: 18px; }
  .big { height: 44px; padding: 0 36px; font-size: 17px; }
  .seal { position: absolute; right: -24px; bottom: -24px; width: 104px; height: 104px; }


  @media (max-width: 560px) {
    .letter { padding: 30px 22px 28px; transform: none; }
    .ink { flex-direction: column; align-items: stretch; gap: 2px; }
    .ink span { width: auto; }
    .seal { width: 80px; height: 80px; right: -10px; bottom: -14px; }
    .torch { display: none; }
  }
</style>
