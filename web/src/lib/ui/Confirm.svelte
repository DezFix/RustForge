<!-- Окно подтверждения: вопрос задаёт `confirmAction`, количество — `askAmount`. -->
<script lang="ts">
  import Modal from './Modal.svelte'
  import { pending } from './ask.svelte'

  let amount = $state<number>(1)
  $effect(() => {
    amount = pending.question?.max ?? 1
  })
  const focus = (el: HTMLInputElement) => { el.focus(); el.select() }
</script>

{#if pending.question}
  {@const q = pending.question}
  <Modal title={q.max ? 'Сколько?' : 'Подтвердите'} width={q.max ? 320 : 460} onClose={() => q.answer(false)}>
    <p>{q.text}</p>
    {#if q.max}
      <label class="lbl">Количество, не больше {q.max}
        <input class="f" type="number" min="1" max={q.max} bind:value={amount} use:focus
          onkeydown={(e) => e.key === 'Enter' && q.answer(true, amount)} />
      </label>
    {/if}
    {#snippet foot()}
      <button class="b" onclick={() => q.answer(false)}>Отмена</button>
      {#if q.alt}<button class="b" onclick={() => q.answer(true, 2)}>{q.alt}</button>{/if}
      <button class="b" class:ember={!q.max} class:primary={!!q.max} onclick={() => q.answer(true, q.alt ? 1 : amount)}>{q.ok}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  p { margin: 0; }
</style>
