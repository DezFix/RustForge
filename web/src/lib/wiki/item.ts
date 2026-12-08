import type { JournalPage } from '../protocol/JournalPage'
// Шаблон предмета D&D в статье вики. Ядро присылает его как данные системы
// (`item`) на одном уровне с полями статьи; формат задаёт система D&D.
import type { ArticleUse } from '../protocol/ArticleUse'
import type { WikiDraft } from '../protocol/WikiDraft'
import type { ItemTemplate } from '../protocol/dnd5e/ItemTemplate'

/** Статья мира с шаблоном предмета, как её отправляет мастер. */
export type ItemDraft = WikiDraft & { item?: ItemTemplate }

/** Шаблон предмета в статье. */
export function itemOf(usage: ArticleUse): ItemTemplate | undefined {
  return (usage as ArticleUse & { item?: ItemTemplate | null }).item ?? undefined
}

/** Пустая страница записи журнала (id назначит сервер). */
export const blankPage = (): JournalPage => ({ id: '', title: '', body: '', secret: false })
