<!-- «Настройки» на полке миров: папка миров, имя и язык мастера, приветствие
     и обучение (макет first-run.html). -->
<script lang="ts">
  import LangSwitch from '../i18n/LangSwitch.svelte'
  import { prefs } from './prefs.svelte'
  import WorldsFolder from './WorldsFolder.svelte'

  let { onChanged, onTutorial, onError }: {
    onChanged: () => void; onTutorial: () => void; onError: (text: string) => void
  } = $props()

  let name = $state(prefs.masterName)
  function saveName() {
    if (name.trim() !== prefs.masterName) prefs.setName(name).catch((e) => onError(String(e)))
    name = name.trim()
  }
</script>

<div class="settings">
  <h3>Папка миров</h3>
  <WorldsFolder {onChanged} />

  <h3>Мастер</h3>
  <label class="fld"><span>Имя</span>
    <input class="f" bind:value={name} placeholder="Мастер" maxlength="32" onchange={saveName}
      onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
  </label>
  <p class="note">Так вас видят игроки в списке за столом и в летописи.</p>
  <div class="fld"><span>Язык</span><LangSwitch onPick={(lang) => prefs.setLang(lang)} /></div>
  <p class="note">Язык этого окна. Игроки выбирают свой у себя.</p>

  <div class="row">
    <button class="b" onclick={() => (prefs.welcome = true)}>Показать приветствие</button>
    <button class="b" onclick={onTutorial}>Пройти обучение</button>
  </div>
</div>

<style>
  .settings { max-width: 720px; }
  h3 { font: 600 17px var(--serif); color: var(--brass-hi); margin: 18px 0 8px; }
  h3:first-child { margin-top: 0; }
  .fld { display: flex; align-items: center; gap: 10px; margin-top: 8px; }
  .fld > span:first-child { width: 70px; color: var(--muted); }
  .fld .f { max-width: 260px; }
  .note { color: var(--muted); font-size: 12.5px; margin: 4px 0 0 80px; }
  .row { display: flex; gap: 8px; margin-top: 20px; flex-wrap: wrap; }
</style>
