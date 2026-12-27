<!-- «Оружейное мастерство»: выбор видов оружия, свойства которых герой освоил.
     Подсказка у каждого — что делает свойство в бою. -->
<script lang="ts">
  import { masteryWeapons } from '../srd'

  let { classes, max, value, onChange }: { classes: string[]; max: number; value: string[]; onChange: (v: string[]) => void } = $props()
  const weapons = $derived(masteryWeapons(classes))
  const TIPS: Record<string, string> = {
    'Задевание': 'промах всё равно наносит урон, равный модификатору характеристики',
    'Замедление': 'попадание с уроном: скорость цели −10 фт до вашего следующего хода',
    'Изматывание': 'попадание с уроном: следующая ваша атака по цели — с преимуществом',
    'Надрез': 'дополнительная атака лёгким оружием входит в действие «Атака»',
    'Опрокидывание': 'попадание: цель проходит спасбросок Телосложения или падает (Лежащий)',
    'Ослабление': 'попадание: помеха цели на её следующий бросок атаки',
    'Рассечение': 'раз в ход — атака второго существа рядом с целью',
    'Толчок': 'попадание: цель размером до Большого отлетает на 10 фт',
  }
  function toggle(id: string) {
    if (value.includes(id)) onChange(value.filter((x) => x !== id))
    else if (value.length < max) onChange([...value, id])
  }
</script>

<div class="sect">Оружейное мастерство · {value.length} из {max}</div>
<div class="chips">
  {#each weapons as w (w.id)}
    {@const on = value.includes(w.id)}
    <button class="chip" class:on disabled={!on && value.length >= max} aria-pressed={on}
      title="{w.weapon?.mastery}: {TIPS[w.weapon?.mastery ?? ''] ?? ''}" onclick={() => toggle(w.id)}>{w.name} <span class="dim">· {w.weapon?.mastery?.toLowerCase()}</span></button>
  {/each}
</div>
<p class="hint">Свойство мастерства срабатывает само при атаке выбранным оружием. Наведите на оружие, чтобы увидеть, что делает свойство.</p>
