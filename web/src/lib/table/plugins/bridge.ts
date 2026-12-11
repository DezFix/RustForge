// Мост между столом и клиентской частью плагина в изолированном iframe.
//
// Внутри iframe доступен объект `rf`:
//   rf.on(тип, f)       — события: init, settings, view, scene, tokens, chat, event;
//   rf.canvas()         — холст на весь iframe (размер следит за окном);
//   rf.tone({...})      — короткий звук (право «звук»);
//   rf.send(команда, данные) — команда серверной части (только у мастера);
//   rf.settings, rf.isMaster, rf.permissions — после init.
// Ошибки скрипта уходят столу и показываются мастеру.

export const PRELUDE = String.raw`(() => {
  const listeners = {}
  const pickers = {}
  let pickId = 0
  const report = (err) => parent.postMessage({ rf: 'error', message: String((err && err.message) || err) }, '*')
  const rf = {
    settings: {}, isMaster: false, permissions: [], id: '',
    on(type, cb) { (listeners[type] = listeners[type] || []).push(cb) },
    send(command, args) { parent.postMessage({ rf: 'command', command, args: args === undefined ? null : args }, '*') },
    pickImage() {
      return new Promise((resolve) => {
        const id = ++pickId
        pickers[id] = resolve
        parent.postMessage({ rf: 'pickImage', id }, '*')
      })
    },
    tone(opts) { parent.postMessage(Object.assign({}, opts, { rf: 'tone' }), '*') },
    canvas() {
      const c = document.createElement('canvas')
      c.style.cssText = 'position:fixed;inset:0;width:100%;height:100%'
      const fit = () => {
        const k = window.devicePixelRatio || 1
        c.width = Math.round(innerWidth * k)
        c.height = Math.round(innerHeight * k)
      }
      fit()
      addEventListener('resize', fit)
      document.body.appendChild(c)
      return c
    },
  }
  window.rf = rf
  addEventListener('message', (e) => {
    if (e.source !== parent) return
    const m = e.data
    if (!m || typeof m.rf !== 'string') return
    if (m.rf === 'init') Object.assign(rf, m.data)
    if (m.rf === 'settings') rf.settings = m.data
    if (m.rf === 'picked') {
      const resolve = pickers[m.id]
      delete pickers[m.id]
      resolve?.(m.file || null)
    }
    for (const cb of listeners[m.rf] || []) {
      try { cb(m.data) } catch (err) { report(err) }
    }
  })
  addEventListener('error', (e) => report(e.error || e.message))
  addEventListener('unhandledrejection', (e) => report(e.reason))
})()`

/** Документ iframe: без сети и без доступа к странице стола. */
export function srcdoc(prelude: string, code: string): string {
  const safe = (s: string) => s.replace(/<\/script/gi, '<\\/script')
  return `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:">
<style>html,body{margin:0;height:100%;background:transparent;overflow:hidden}</style>
<script>${safe(prelude)}</script></head><body><script>${safe(code)}</script></body></html>`
}
