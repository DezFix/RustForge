import assert from 'node:assert/strict'
import { test } from 'node:test'
import { renderMarkdown } from '../src/lib/wiki/markdown.ts'

test('цитата в одну строку — просто цитата', () => {
  assert.equal(renderMarkdown('> Помни *об этом*.\n\nДальше.'), '<blockquote>Помни <i>об этом</i>.</blockquote>\n<p>Дальше.</p>')
})
test('блок характеристик внутри заклинания: заголовки, абзацы и таблица', () => {
  const html = renderMarkdown('Текст.\n\n> #### Дух\n>\n> *Большой Дракон*\n>\n> **КД** 14\n>\n> | Хар. | Мод. |\n> |---|---|\n> | Сил | +4 |\n>\n> ##### Действия\n>\n> **_Разрыв._** Удар.')
  assert.equal((html.match(/<blockquote>/g) ?? []).length, 1)
  assert.doesNotMatch(html, /&gt;|#|\||_/)
  assert.match(html, /<h4>Дух<\/h4>\n<p><i>Большой Дракон<\/i><\/p>\n<p><b>КД<\/b> 14<\/p>/)
  assert.match(html, /<th>Хар\.<\/th>.*<td>\+4<\/td>/)
  assert.match(html, /<h4>Действия<\/h4>\n<p><b>Разрыв\.<\/b> Удар\.<\/p>/)
})
test('HTML из статьи не исполняется и внутри цитаты', () => {
  assert.doesNotMatch(renderMarkdown('> <img src=x onerror=alert(1)>\n>\n> <b>'), /<img|<b>/)
})
