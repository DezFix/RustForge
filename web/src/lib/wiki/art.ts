const illustrations = import.meta.glob<string>('../../../../content/images/*.webp', {
  eager: true,
  query: '?url',
  import: 'default',
})

export function wikiArtUrl(id: string): string | undefined {
  return illustrations[`../../../../content/images/${id.replace('/', '__')}.webp`]
}

export function itemArticleId(item: string | null | undefined): string | undefined {
  if (!item) return
  return item.includes('/') ? item : `item/${item}`
}
