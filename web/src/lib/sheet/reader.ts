// Открыть статью вики из листа и окна «Действия»: стол подставляет свою функцию.
export const reader: { open: ((articleId: string) => void) | null } = { open: null }

/** Статья действия: у заклинаний — «spell/<id>», у заклинаний мира — свой id. */
export function articleOf(actionId: string): string | null {
  if (!actionId.startsWith('spell:')) return null
  const id = actionId.slice(6).split('|')[0]
  return id.includes('/') ? id : `spell/${id}`
}
