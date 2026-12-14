<!-- Выбор портрета: галерея в духе старых RPG (занятые — с именем героя) и своя картинка. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'
  import type { Character } from './character'
  import type { Portrait } from '../protocol/Portrait'
  import type { TableLink, TableState } from '../table/state.svelte'
  import Cropper from './Cropper.svelte'
  import Medallion from './Medallion.svelte'
  import { gallery } from './srd'

  let { c, table, link, onPick }: { c: Character; table: TableState; link: TableLink; onPick: (p: Portrait | null) => void } = $props()

  let file = $state<File | null>(null)
  let picker: HTMLInputElement
  let uploading = $state(false)

  /** Кем занят портрет галереи (кроме этого героя). */
  const takenBy = $derived.by(() => {
    const m = new Map<string, string>()
    for (const h of table.heroes) {
      if (h.id !== c.id && h.portrait?.kind === 'gallery') {
        const who = h.owner ? table.playerName(h.owner) : 'мастер'
        m.set(h.portrait.id, `${h.name} · ${who}`)
      }
    }
    return m
  })
  const current = $derived(c.sheet.portrait)

  async function cropped(blob: Blob) {
    file = null
    uploading = true
    const asset = await link.uploadImage(blob, 'png')
    uploading = false
    if (asset) onPick({ kind: 'upload', asset })
  }
</script>

<input class="hidden" type="file" accept="image/png,image/jpeg,image/webp" bind:this={picker}
  onchange={(e) => {
    const input = e.currentTarget as HTMLInputElement
    file = input.files?.[0] ?? null
    input.value = ''
  }} />

<div class="row">
  <Medallion portrait={current} color={c.sheet.color} name={c.sheet.name} {link} size={86} />
  <div class="col">
    <button class="b" onclick={() => picker.click()} disabled={uploading}><Icon name="upload" size={15} />{uploading ? 'Загружаем…' : 'Загрузить свою'}</button>
    {#if current}<button class="b ghost" onclick={() => onPick(null)}>Без портрета</button>{/if}
    <span class="dim small">Своя картинка обрезается в круг медальона.</span>
  </div>
</div>

<div class="gallery">
  {#each gallery as g (g.id)}
    {@const taken = takenBy.get(g.id)}
    {@const on = current?.kind === 'gallery' && current.id === g.id}
    <button class="pt" class:on class:taken={!!taken} disabled={!!taken} onclick={() => onPick({ kind: 'gallery', id: g.id })}
      title={taken ? `Занят: ${taken}` : g.name}>
      <img src="/portraits/{g.id}.webp" alt="" draggable="false" loading="lazy" />
      <span class="cap">{taken ? `занят · ${taken}` : g.name}</span>
    </button>
  {/each}
</div>

{#if file}
  <Cropper {file} onDone={cropped} onCancel={() => (file = null)} />
{/if}

<style>
  .hidden { display: none; }
  .row { display: flex; align-items: center; gap: 22px; margin-bottom: 14px; }
  .col { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
  .gallery { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 10px; }
  .pt { position: relative; padding: 0; border: 2px solid #0006; border-radius: 4px; overflow: hidden; cursor: pointer; background: #0006; aspect-ratio: 1; box-shadow: 0 0 0 1px var(--seam2); }
  .pt img { width: 100%; height: 100%; display: block; }
  .pt .cap { position: absolute; left: 0; right: 0; bottom: 0; padding: 3px 4px; font: 11px var(--serif); color: #e8dcc0; background: linear-gradient(transparent, rgba(0, 0, 0, .85)); text-align: center; }
  .pt:hover { box-shadow: 0 0 0 1px var(--brass); }
  .pt.on { border-color: var(--brass-hi); box-shadow: 0 0 0 1px var(--brass), 0 0 16px rgba(240, 200, 120, .4); }
  .pt.taken { cursor: not-allowed; }
  .pt.taken img { filter: grayscale(1) brightness(.45); }
  .pt.taken .cap { color: #f0a8a0; }
</style>
