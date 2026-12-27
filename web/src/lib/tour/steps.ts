// Шаги обучения. Шаг засчитывается, когда человек сам сделал действие: стол
// сравнивается с тем, каким он был в начале шага.
import type { TableState } from '../table/state.svelte'

/** Стол в начале шага. */
export interface Before {
  tokens: string[]
  /** Ход: чей и в каком раунде. */
  turn: string
  /** Где стоял токен героя. */
  at: string
  chat: number
}

export interface TourCtx {
  table: TableState
  heroId: string | null
  /** Врата открыты (только у мастера). */
  gateOpen: boolean
}

export interface TourStep {
  text: (c: TourCtx) => string
  /** Подробность под шагом, пока он идёт. */
  hint: (c: TourCtx) => string
  /** Кнопка, у которой стоит подсказка: первая видимая из `data-tour`. */
  at: string[]
  done: (c: TourCtx, before: Before) => boolean
}

const turnOf = (t: TableState) => (t.combat ? `${t.combat.id}/${t.combat.round}/${t.combat.turn}` : '')
const fightOf = (turn: string) => turn.split('/')[0]
const heroToken = ({ table, heroId }: TourCtx) => table.tokens.find((t) => heroId && t.character === heroId)
const place = (c: TourCtx) => {
  const t = heroToken(c)
  return t ? `${t.col}:${t.row}` : ''
}

export function look(c: TourCtx): Before {
  return {
    tokens: c.table.tokens.map((t) => t.id),
    turn: turnOf(c.table),
    at: place(c),
    chat: c.table.chat.at(-1)?.id ?? 0,
  }
}

/** Бой начался или герой появился на карте уже во время шага: сравнивать с этого. */
export function catchUp(b: Before, now: Before): Before | null {
  const turn = now.turn && fightOf(now.turn) !== fightOf(b.turn) ? now.turn : b.turn
  const at = b.at || now.at
  return turn === b.turn && at === b.at ? null : { ...b, turn, at }
}

const later = (c: TourCtx, b: Before) => c.table.chat.filter((e) => e.id > b.chat)
const mine = (c: TourCtx, b: Before) => later(c, b).filter((e) => e.author.id === c.table.me?.id)

export const MASTER_STEPS: TourStep[] = [
  {
    text: () => 'Поставьте токен: перетащите героя на карту',
    hint: () => 'Вкладка «Персонажи» справа: возьмите строку героя мышью и отпустите над клеткой. Так же ставятся и существа бестиария.',
    at: ['tab-actors'],
    done: (c, b) => c.table.tokens.some((t) => !b.tokens.includes(t.id)),
  },
  {
    text: () => 'Откройте стол игрокам: «Врата»',
    hint: () => 'Вкладка «Настройки» справа, строка «Врата»: впустите игроков и отдайте им ссылку. Закрыть вход можно в любой момент.',
    at: ['gate-toggle', 'gate', 'tab-settings'],
    done: (c) => c.gateOpen,
  },
  {
    text: () => 'Начните бой и сделайте один ход',
    hint: (c) => c.table.combat
      ? 'Походите за того, чья сейчас очередь, и нажмите «Следующий ход».'
      : 'Вкладка «Бой»: «Начать бой». Инициатива бросится сама.',
    at: ['next-turn', 'start-combat', 'tab-combat'],
    done: (c, b) => {
      const now = turnOf(c.table)
      return !!b.turn && fightOf(now) === fightOf(b.turn) && now !== b.turn
    },
  },
  {
    text: () => 'Дайте группе короткий отдых',
    hint: (c) => c.table.combat
      ? 'Сначала завершите бой: вкладка «Бой», «Завершить».'
      : 'Вкладка «Настройки», «Отдых группы»: выберите короткий отдых. Хиты и умения вернутся по правилам.',
    at: ['rest-short', 'rest', 'tab-settings'],
    done: (c, b) => later(c, b).some((e) => e.body.kind === 'text' && e.body.text.includes('короткий отдых')),
  },
]

const dummy = (c: TourCtx) => c.table.tokens.some((t) => /^(Манекен|Training Dummy)/.test(t.name))

export const PLAYER_STEPS: TourStep[] = [
  {
    text: () => 'Выберите своего героя',
    hint: () => 'Вкладка «Настройки», «Выбрать героя»: возьмите свободного или создайте своего.',
    at: ['pick-hero', 'tab-settings'],
    done: (c) => !!c.heroId,
  },
  {
    text: () => 'Подвиньте токен',
    hint: (c) => heroToken(c)
      ? c.table.combat ? 'Идёт бой: потяните своего героя по карте, когда придёт ваш ход. Точки покажут путь и сколько движения осталось.' : 'Потяните своего героя по карте. Точки покажут путь, а в бою — и сколько движения осталось.'
      : 'Вашего героя пока нет на карте: его ставит мастер.',
    at: [],
    done: (c, b) => {
      const now = place(c)
      return !!now && !!b.at && now !== b.at
    },
  },
  {
    text: () => 'Бросьте проверку Восприятия с листа',
    hint: () => 'Откройте лист: вкладка «Персонажи», ваш герой. Щёлкните по строке «Восприятие» — бонус добавится сам.',
    at: ['skill-perception', 'my-hero', 'tab-actors'],
    done: (c, b) => mine(c, b).some((e) => (e.body.kind === 'roll' || e.body.kind === 'secretRoll') && !!e.body.label?.includes('Восприятие')),
  },
  {
    text: (c) => (dummy(c) ? 'Атакуйте манекен' : 'Атакуйте противника'),
    hint: () => 'Щёлкните по своему токену и нажмите молнию, «Действия». Выберите атаку и щёлкните по цели рядом: попадание и урон посчитает стол. Частые действия можно перетащить на панель внизу.',
    at: ['hud-actions'],
    done: (c, b) => mine(c, b).some((e) => e.body.kind === 'strike'),
  },
]
