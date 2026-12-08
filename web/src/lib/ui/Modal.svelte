<!-- Окно поверх экрана вне стола (главная, вход): заголовок как у окон стола,
     Esc и щелчок по фону закрывают. -->
<script lang="ts" module>
  /** Открытые окна по порядку: Esc закрывает только верхнее. */
  const stack: symbol[] = []
</script>

<script lang="ts">
  import { onDestroy, type Snippet } from 'svelte'
  import Icon from './Icon.svelte'

  let { title, width = 460, onClose, children, foot }: {
    title: string; width?: number; onClose: () => void; children: Snippet; foot?: Snippet
  } = $props()

  const me = Symbol()
  stack.push(me)
  onDestroy(() => stack.splice(stack.indexOf(me), 1))

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && stack.at(-1) === me) onClose()
  }
</script>

<svelte:window onkeydown={key} />

<div class="modal-back" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onClose()}>
  <div class="win" role="dialog" aria-modal="true" aria-label={title} style:width="min({width}px, calc(100vw - 24px))">
    <div class="hdr">
      <h2>{title}</h2>
      <button onclick={onClose} title="Закрыть" aria-label="Закрыть"><Icon name="close" size={14} />Закрыть</button>
    </div>
    <div class="body">{@render children()}</div>
    {#if foot}<div class="foot">{@render foot()}</div>{/if}
  </div>
</div>

<style>
  .win {
    max-height: calc(100vh - 40px); display: flex; flex-direction: column; background: var(--panel-solid);
    border: 1px solid var(--brass); border-radius: 6px; box-shadow: 0 6px 30px #000c; overflow: hidden; color: var(--text);
  }
  .hdr { display: flex; align-items: center; gap: 6px; padding: 4px 6px 4px 10px; background: #000a; border-bottom: 1px solid var(--line); min-height: 32px; flex: none; }
  .hdr h2 { flex: 1; margin: 0; font: 600 14px var(--sans); }
  .hdr button { background: none; border: 0; color: var(--muted); padding: 2px 4px; font-size: 12px; display: inline-flex; gap: 3px; align-items: center; cursor: pointer; }
  .hdr button:hover { color: #fff; }
  .body { flex: 1; overflow: auto; min-height: 0; padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .foot { display: flex; gap: 6px; padding: 8px 10px; border-top: 1px solid var(--line); justify-content: flex-end; background: #0005; flex: none; }
  .body :global(.lbl) { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .body :global(.grid2) { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .body :global(.note) { color: var(--muted); font-size: 12px; margin: 0; }
</style>
