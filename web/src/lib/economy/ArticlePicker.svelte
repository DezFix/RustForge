<script lang="ts">
  import type { ArticleMeta } from '../protocol/ArticleMeta'
  import Icon from '../ui/Icon.svelte'

  let { articles, value = $bindable(''), label }: { articles: ArticleMeta[]; value?: string; label: string } = $props()
  let query = $state('')
  const normalize = (text: string) => text.toLocaleLowerCase('ru').replaceAll('ё', 'е')
  const options = $derived(articles.filter((a) => a.id === value || normalize(a.title).includes(normalize(query.trim()))))
</script>

<div class="picker">
  <label class="find"><Icon name="search" size={14} />
    <input class="f" placeholder="Найти по названию" aria-label={`Поиск · ${label}`} bind:value={query} />
  </label>
  <select class="f" aria-label={label} bind:value>
    <option value="">{label}</option>
    {#each options as article (article.id)}<option value={article.id}>{article.title}</option>{/each}
  </select>
</div>

<style>
  .picker { display: grid; gap: 5px; }
  .find { display: flex; gap: 5px; align-items: center; }
  .find input, select { width: 100%; min-width: 0; }
</style>
