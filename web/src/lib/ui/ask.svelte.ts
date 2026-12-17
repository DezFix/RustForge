// Вопрос «вы уверены?» окном приложения. Окно рисует `Confirm.svelte` (один раз, в `App`).

interface Question {
  text: string
  /** Подпись кнопки согласия: «Удалить», «Отпустить». */
  ok: string
  /** Сколько штук спросить: наибольшее число; нет — обычное «да / нет». */
  max?: number
  /** Второй вариант согласия («Оставить бой»): ответ `amount = 2`. */
  alt?: string
  answer: (yes: boolean, amount?: number) => void
}

export const pending = $state<{ question: Question | null }>({ question: null })

/** Спросить, сколько штук из `max`; `null` — передумали. Одну вещь не спрашивает. */
export function askAmount(text: string, max: number, ok = 'Передать'): Promise<number | null> {
  if (max <= 1) return Promise.resolve(1)
  pending.question?.answer(false)
  return new Promise((resolve) => {
    pending.question = {
      text,
      ok,
      max,
      answer: (yes, amount = max) => {
        pending.question = null
        resolve(yes ? Math.max(1, Math.min(max, Math.trunc(amount) || 1)) : null)
      },
    }
  })
}

/** Выбор из двух вариантов: 1 — `ok`, 2 — `alt`, `null` — отмена. */
export function askChoice(text: string, ok: string, alt: string): Promise<1 | 2 | null> {
  pending.question?.answer(false)
  return new Promise((resolve) => {
    pending.question = {
      text,
      ok,
      alt,
      answer: (yes, amount) => {
        pending.question = null
        resolve(yes ? (amount === 2 ? 2 : 1) : null)
      },
    }
  })
}

/** Спросить подтверждение. Новый вопрос отменяет прежний. */
export function confirmAction(text: string, ok = 'Удалить'): Promise<boolean> {
  pending.question?.answer(false)
  return new Promise((resolve) => {
    pending.question = {
      text,
      ok,
      answer: (yes) => {
        pending.question = null
        resolve(yes)
      },
    }
  })
}
