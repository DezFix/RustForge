<!-- Переключатель языка интерфейса. `onPick` — запомнить выбор ещё где-то. -->
<script lang="ts">
  import { lang, setLang, type Lang } from './lang'

  let { onPick }: { onPick?: (lang: Lang) => Promise<unknown> | void } = $props()

  async function pick(next: Lang) {
    if (next === lang) return
    await onPick?.(next)
    setLang(next)
  }
</script>

<span class="seg" role="group" aria-label="Язык / Language">
  <button type="button" class="b sm" class:on={lang === 'ru'} aria-pressed={lang === 'ru'} onclick={() => pick('ru')}>Русский</button>
  <button type="button" class="b sm" class:on={lang === 'en'} aria-pressed={lang === 'en'} onclick={() => pick('en')}>English</button>
</span>
