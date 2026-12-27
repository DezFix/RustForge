<!-- Приветствие: один раз при первом запуске, снова — из «Настроек». Любой шаг
     можно пропустить (макет first-run.html). -->
<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from '../ui/Icon.svelte'
  import Modal from '../ui/Modal.svelte'
  import LangSwitch from '../i18n/LangSwitch.svelte'
  import { prefs } from './prefs.svelte'
  import WorldsFolder from './WorldsFolder.svelte'
  import { canExample } from './worlds'

  let { onExample, onNew, onImport, onChanged, onError }: {
    onExample: () => void; onNew: () => void; onImport: () => void; onChanged: () => void; onError: (text: string) => void
  } = $props()

  const STEPS = ['Что это', 'Как вас называть', 'Где хранить миры', 'С чего начать']
  const STEP_KEY = 'rustforge.welcomeStep'
  // Смена языка перезагружает окно: приветствие продолжается с того же шага.
  let step = $state(Number(sessionStorage.getItem(STEP_KEY)) || 0)
  $effect(() => sessionStorage.setItem(STEP_KEY, String(step)))
  let name = $state(prefs.masterName)
  let example = $state(false)
  onMount(() => { canExample().then((yes) => (example = yes), () => {}) })

  const saveName = () => {
    if (name.trim() !== prefs.masterName) prefs.setName(name).catch((e) => onError(String(e)))
  }
  function go(to: number) {
    saveName()
    step = to
  }
  function finish(then?: () => void) {
    saveName()
    sessionStorage.removeItem(STEP_KEY)
    prefs.welcomed().catch((e) => onError(String(e)))
    then?.()
  }
</script>

<Modal title="Добро пожаловать в RustForge" width={580} onClose={() => finish()}>
  <div class="step">
    <p class="at"><b>{STEPS[step]}</b><span>{step + 1} из {STEPS.length}</span></p>
    {#if step === 0}
      <p>Стол для D&D: вы ведёте игру здесь, игроки заходят браузером по ссылке. Броски, урон и отдых считаются сами.</p>
      <p class="note">Настроек немного, и каждую можно изменить потом на вкладке «Настройки».</p>
    {:else if step === 1}
      <label class="fld"><span>Имя мастера</span><input class="f" bind:value={name} placeholder="Мастер" maxlength="32" /></label>
      <p class="note">Так вас увидят игроки за столом.</p>
      <div class="fld"><span>Язык</span><LangSwitch onPick={async (lang) => { saveName(); await prefs.setLang(lang) }} /></div>
    {:else if step === 2}
      <WorldsFolder {onChanged} />
      <p class="note">Здесь лежат миры, их карты и звуки. Если не уверены — оставьте как есть.</p>
    {:else}
      <div class="start">
        {#if example}
          <button class="card main" onclick={() => finish(onExample)}><Icon name="play" size={20} /><b>Открыть пример</b><small>Готовая сцена, четыре героя и бой. На нём же — короткое обучение.</small></button>
        {/if}
        <button class="card" class:main={!example} onclick={() => finish(onNew)}><Icon name="plus" size={20} /><b>Создать свой мир</b><small>Название, система и первая кампания.</small></button>
        <button class="card" onclick={() => finish(onImport)}><Icon name="folder" size={20} /><b>Из архива…</b><small>Мир, который вы сохранили раньше или получили от другого мастера.</small></button>
      </div>
    {/if}
  </div>
  {#snippet foot()}
    <button class="b ghost" onclick={() => go(step - 1)} disabled={!step}>Назад</button>
    <span class="sp"></span>
    {#if step < STEPS.length - 1}<button class="b primary" onclick={() => go(step + 1)}>Дальше</button>
    {:else}<button class="b" onclick={() => finish()}>Готово</button>{/if}
  {/snippet}
</Modal>

<style>
  .step { min-height: 170px; display: flex; flex-direction: column; gap: 10px; }
  p { margin: 0; }
  .at { display: flex; justify-content: space-between; color: var(--muted); font-size: 13px; }
  .at b { font: 600 17px var(--serif); color: var(--brass-hi); }
  .note { color: var(--muted); font-size: 12.5px; }
  .fld { display: flex; align-items: center; gap: 10px; }
  .fld > span:first-child { width: 110px; color: var(--muted); }
  .fld .f { max-width: 280px; }
  .sp { flex: 1; }
  .start { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 8px; }
  .card { display: flex; flex-direction: column; gap: 4px; align-items: flex-start; text-align: left; padding: 12px; border: 1px solid var(--line); border-radius: 6px; background: #0004; color: var(--text); font: inherit; cursor: pointer; }
  .card:hover, .card:focus-visible { border-color: var(--line-hi); }
  .card.main { border-color: var(--accent); box-shadow: 0 0 10px #ff640044 inset; }
  .card small { color: var(--muted); font-size: 12px; }
</style>
