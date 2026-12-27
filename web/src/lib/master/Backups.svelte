<!-- Копии мира: приложение само хранит пять последних. «Вернуть» — поверх мира,
     «Открыть отдельно» — новым миром (макет first-run.html). -->
<script lang="ts">
  import { tr } from '../i18n/screen'
  import { locale } from '../i18n/lang'
  import { onMount } from 'svelte'
  import Modal from '../ui/Modal.svelte'
  import { confirmAction } from '../ui/ask.svelte'
  import { plural } from '../plural'
  import type { WorldInfo } from '../protocol/WorldInfo'
  import { worldBackups, worldFromBackup, worldRestore, type WorldBackup } from './worlds'

  let { world, onClose, onDone }: { world: WorldInfo; onClose: () => void; onDone: (text: string) => void } = $props()

  let list = $state<WorldBackup[] | null>(null)
  let busy = $state(false)
  let error = $state('')
  const load = () => worldBackups(world.id).then((l) => (list = l), (e) => (error = String(e)))
  onMount(load)

  function when(at: number) {
    const d = new Date(at)
    const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime()
    const ago = Math.round((day(new Date()) - day(d)) / 86_400_000)
    const date = ago === 0 ? 'Сегодня' : ago === 1 ? 'Вчера' : d.toLocaleDateString(locale, { day: 'numeric', month: 'long' })
    return `${date}, ${d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })}`
  }
  const inside = (b: WorldBackup) =>
    `${plural(b.heroes, 'герой', 'героя', 'героев')} · ${plural(b.scenes, 'сцена', 'сцены', 'сцен')}`

  async function run(f: () => Promise<string>) {
    busy = true
    error = ''
    try {
      onDone(await f())
    } catch (e) {
      error = String(e)
      await load()
    }
    busy = false
  }
  async function restore(b: WorldBackup) {
    if (!(await confirmAction(`Вернуть мир «${world.name}» к копии «${when(b.at)}»? Нынешний мир сохранится ещё одной копией.`, 'Вернуть'))) return
    await run(async () => {
      await worldRestore(world.id, b.file)
      return `Мир «${world.name}» возвращён: ${when(b.at)}.`
    })
  }
  const separate = (b: WorldBackup) => run(async () => {
    const w = await worldFromBackup(world.id, b.file, `${world.name} (${tr(when(b.at))})`.slice(0, 60))
    return `Копия открыта отдельным миром «${w.name}».`
  })
</script>

<Modal title={`${world.name} · копии`} width={560} {onClose}>
  <p class="note">Приложение само сохраняет мир при открытии и закрытии и хранит пять последних копий. Возвращаются герои, сцены, журнал и летопись; картинки и звуки не меняются.</p>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  <div class="list">
    {#each list ?? [] as b (b.file)}
      <div class="li">
        <div class="n">{when(b.at)}<small>{inside(b)}</small></div>
        <button class="b sm" onclick={() => separate(b)} disabled={busy}>Открыть отдельно</button>
        <button class="b sm primary" onclick={() => restore(b)} disabled={busy}>Вернуть</button>
      </div>
    {:else}
      <p class="note pad">{list ? 'Копий пока нет.' : 'Ищем копии…'}</p>
    {/each}
  </div>
</Modal>

<style>
  .note { color: var(--muted); font-size: 12.5px; margin: 0; }
  .pad { padding: 8px; }
  .err { color: var(--bad); margin: 0; }
  .list { border: 1px solid var(--line); border-radius: 6px; }
  .li { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-bottom: 1px solid #ffffff10; }
  .li:last-child { border-bottom: 0; }
  .n { flex: 1; min-width: 0; }
  small { display: block; color: var(--dim); font-size: 12px; }
</style>
