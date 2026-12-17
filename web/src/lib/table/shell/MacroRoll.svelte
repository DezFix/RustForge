<!-- Шаг «Бросок» в макросе: кубики кнопками и «За что бросок» из списка. -->
<script lang="ts">
  import DicePicker from '../DicePicker.svelte'
  import { emptyPool, formulaOf, poolOf, poolSize, summaryOf } from '../dicePool'

  let { text = $bindable(), onchange }: { text: string; onchange: () => void } = $props()

  const LABELS = ['Атака', 'Проверка', 'Спасбросок', 'Урон', 'Лечение']
  const DAMAGE = ['огонь', 'холод', 'электричество', 'звук', 'кислота', 'яд', 'излучение', 'некротический', 'психический', 'силовой', 'рубящий', 'колющий', 'дробящий']

  const split = (t: string): [string, string] => {
    const [formula, ...rest] = t.split('#')
    return [formula.trim(), rest.join('#').trim()]
  }
  // svelte-ignore state_referenced_locally
  let [formula, label] = split(text)
  let tag = $state(label)
  // Формулу прошлой версии, которую кнопками не собрать, оставляем как есть.
  const old = poolOf(formula)
  let odd = $state(old ? '' : formula)
  let pool = $state(old ?? emptyPool())

  function write() {
    const f = odd || formulaOf(pool)
    text = f ? (tag ? `${f} # ${tag}` : f) : ''
    onchange()
  }
  function name(t: string) {
    tag = t
    write()
  }
  const known = $derived(!tag || LABELS.includes(tag) || DAMAGE.includes(tag))
</script>

<div class="roll">
  {#if odd}
    <div class="row"><span class="sum">{odd}</span><button type="button" class="b sm" onclick={() => { odd = ''; write() }}>Собрать кнопками</button></div>
  {:else}
    <DicePicker bind:pool onchange={write} />
  {/if}
  <div class="row">
    <span class="dim">За что:</span>
    <div class="chips">
      {#each LABELS as l (l)}
        <button type="button" class="chip" class:on={tag === l || (l === 'Урон' && DAMAGE.includes(tag))} onclick={() => name(tag === l ? '' : l)}>{l}</button>
      {/each}
      {#if !known}<button type="button" class="chip on" title="Убрать подпись" onclick={() => name('')}>{tag}</button>{/if}
    </div>
    {#if tag === 'Урон' || DAMAGE.includes(tag)}
      <select class="f" aria-label="Вид урона" value={DAMAGE.includes(tag) ? tag : ''} onchange={(e) => name(e.currentTarget.value || 'Урон')}>
        <option value="">любой вид</option>
        {#each DAMAGE as d (d)}<option value={d}>{d}</option>{/each}
      </select>
    {/if}
  </div>
  {#if !odd}<div class="sum" class:empty={!poolSize(pool)}>{poolSize(pool) ? `${summaryOf(pool)}${tag ? ` · ${tag}` : ''}` : 'Щёлкните по кубикам'}</div>{/if}
</div>

<style>
  .roll { display: grid; gap: 6px; flex: 1; min-width: 0; }
  .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .dim { color: var(--dim); font-size: 12px; }
  .f { width: auto; }
  .sum { font-size: 13px; color: var(--brass-hi); }
  .sum.empty { color: var(--dim); font-style: italic; }
</style>
