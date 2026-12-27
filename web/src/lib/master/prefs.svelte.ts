// Настройки мастера на этом компьютере: имя за столом, язык, приветствие.
import { setLang, type Lang } from '../i18n/lang'
import { backend } from './backend'

type Saved = { masterName: string; lang: string | null; welcome: boolean }

class Prefs {
  masterName = $state('')
  lang = $state<string | null>(null)
  /** Показать приветствие (первый запуск или кнопка в «Настройках»). */
  welcome = $state(false)
  ready = $state(false)

  async load() {
    const saved = await backend.invoke<Saved>('prefs_get')
    this.masterName = saved.masterName
    this.lang = saved.lang
    this.welcome = saved.welcome
    if (saved.lang) setLang(saved.lang as Lang)
    this.ready = true
  }

  async setName(name: string) {
    this.masterName = name.trim()
    await backend.invoke('prefs_set', { masterName: this.masterName })
  }
  async setLang(lang: string) {
    this.lang = lang
    await backend.invoke('prefs_set', { lang })
  }
  /** Приветствие пройдено или пропущено. */
  async welcomed() {
    this.welcome = false
    await backend.invoke('prefs_set', { welcome: false })
  }
}

export const prefs = new Prefs()
