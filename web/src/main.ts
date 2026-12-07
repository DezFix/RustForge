import { mount } from 'svelte'
import './app.css'
import App from './App.svelte'

// Приложение, а не веб-страница: своё меню правой кнопки не показываем.
// В полях ввода системное меню оставляем — там нужны вставка и отмена.
window.addEventListener('contextmenu', (e) => {
  const el = e.target as HTMLElement | null
  if (el?.closest('input, textarea, [contenteditable="true"]')) return
  e.preventDefault()
})

export default mount(App, { target: document.getElementById('app')! })
