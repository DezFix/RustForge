<!-- Справка по горячим клавишам: открывается по «?» или F1. -->
<script lang="ts">
  import Icon from '../ui/Icon.svelte'

  type Row = [keys: string, what: string]
  type Group = { title: string; rows: Row[] }

  let { tools, isMaster, editing, onClose }: {
    tools: { key: string; title: string }[]
    isMaster: boolean
    editing: boolean
    onClose: () => void
  } = $props()

  const groups = $derived.by(() => {
    const g: Group[] = [
      { title: 'Инструменты', rows: tools.map((t) => [t.key, t.title] as Row) },
      {
        title: 'Карта',
        rows: [
          ['Стрелки', 'Сдвинуть выбранный токен на клетку'],
          ['Home', 'Показать всю сцену'],
          ['+ / −', 'Приблизить / отдалить'],
          ['Esc', 'Снять выделение, закрыть окно'],
        ],
      },
      {
        title: 'Окна',
        rows: [
          ['K', 'Вики'],
          ['? или F1', 'Эта справка'],
          ...(!isMaster && !editing ? [['1–9', 'Действия героя (Shift — с преимуществом)'] as Row] : []),
        ],
      },
    ]
    if (isMaster) {
      const rows: Row[] = [
        ['Ctrl+E', 'Игра ⇄ Редактирование'],
        ['Пробел', 'Пауза игры / продолжить'],
        ['H', 'Скрыть / показать выбранный токен'],
        ['Alt + тянуть токен', 'Переставить молча: зоны не сработают'],
        ['Delete', 'Удалить выбранное'],
        ['Ctrl+Z', 'Отменить'],
        ['Ctrl+Y', 'Повторить'],
      ]
      if (editing) rows.push(['Enter', 'Закончить стену'])
      g.push({ title: 'Мастер', rows })
    }
    return g
  })
</script>

<div class="back" role="presentation" onclick={onClose}>
  <div class="box glass" role="dialog" aria-modal="true" aria-label="Горячие клавиши" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
    <div class="head">
      <span class="tt">Горячие клавиши</span>
      <button class="b ghost sq" onclick={onClose} title="Закрыть (Esc)"><Icon name="close" size={16} /></button>
    </div>
    <div class="cols">
      {#each groups as g (g.title)}
        <section>
          <h4>{g.title}</h4>
          {#each g.rows as [k, w] (k + w)}
            <div class="row"><kbd>{k}</kbd><span>{w}</span></div>
          {/each}
        </section>
      {/each}
    </div>
  </div>
</div>

<style>
  .back { position: absolute; inset: 0; z-index: 25; background: rgba(0, 0, 0, .55); display: grid; place-items: center; padding: 30px; }
  .box { width: min(720px, 100%); max-height: 100%; overflow-y: auto; padding: 14px 18px 18px; }
  .head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; }
  .tt { font: 20px var(--serif); letter-spacing: .08em; color: var(--accent); }
  .cols { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 6px 22px; }
  h4 { margin: 10px 0 6px; font: 13px var(--sans); color: var(--muted); font-weight: normal; border-bottom: 1px solid var(--seam); padding-bottom: 3px; }
  .row { display: flex; align-items: baseline; gap: 10px; padding: 3px 0; font-size: 13px; color: var(--text); }
  kbd {
    flex: none; min-width: 26px; text-align: center; padding: 1px 6px; border-radius: 3px; font: 12px var(--sans); color: var(--accent);
    background: #0006; box-shadow: inset 0 -1px 0 #000, 0 0 0 1px var(--seam);
  }
</style>
