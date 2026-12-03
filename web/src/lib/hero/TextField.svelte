<!-- Поле текста листа: пока пользователь печатает, ответы сервера его не перебивают;
     изменения уходят с задержкой и при потере фокуса. -->
<script lang="ts">
  let {
    value,
    onCommit,
    multiline = false,
    placeholder = '',
    maxlength = 2000,
    rows = 3,
    cls = 'f',
  }: {
    value: string
    onCommit: (v: string) => void
    multiline?: boolean
    placeholder?: string
    maxlength?: number
    rows?: number
    cls?: string
  } = $props()

  let local = $state('')
  let focused = false
  let timer: ReturnType<typeof setTimeout> | null = null

  $effect(() => {
    const v = value
    if (!focused) local = v
  })

  function input() {
    if (timer) clearTimeout(timer)
    timer = setTimeout(commit, 500)
  }
  function commit() {
    if (timer) clearTimeout(timer)
    timer = null
    if (local !== value) onCommit(local)
  }
</script>

{#if multiline}
  <textarea class={cls} {rows} {placeholder} {maxlength} bind:value={local} oninput={input}
    onfocus={() => (focused = true)} onblur={() => ((focused = false), commit())}></textarea>
{:else}
  <input class={cls} {placeholder} {maxlength} bind:value={local} oninput={input}
    onfocus={() => (focused = true)} onblur={() => ((focused = false), commit())}
    onkeydown={(e) => e.key === 'Enter' && commit()} />
{/if}

<style>
  textarea { height: auto; padding: 8px 10px; resize: vertical; line-height: 1.45; }
</style>
