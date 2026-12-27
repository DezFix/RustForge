// Все русские надписи, которые может увидеть человек: из компонентов, кода
// интерфейса, сервера и системы D&D. Вставки (`${…}`, `{…}`, `{}` в format!)
// заменены на `{}`.
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parse } from 'svelte/compiler'
import ts from 'typescript'

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), '../..')
const CYR = /[А-Яа-яЁё]/

export const norm = (s) => s.replace(/\s+/g, ' ').trim()

function* files(dir, ext, skip = () => false) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name)
    if (skip(name, path)) continue
    if (statSync(path).isDirectory()) yield* files(path, ext, skip)
    else if (ext.some((e) => name.endsWith(e))) yield path
  }
}

/** Литералы TypeScript: строки и шаблоны. */
function fromTs(code, add) {
  const src = ts.createSourceFile('x.ts', code, ts.ScriptTarget.Latest, true)
  const visit = (n) => {
    if (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) add(n.text)
    else if (ts.isTemplateExpression(n)) add([n.head, ...n.templateSpans.map((s) => s.literal)].map((p) => p.text).join('{}'))
    ts.forEachChild(n, visit)
  }
  visit(src)
}

/** Разметка Svelte: текст, склеенный с соседними вставками, и атрибуты. */
function fromSvelte(code, add) {
  const ast = parse(code, { modern: true })
  const seen = new Set()
  const run = (nodes) => {
    let line = ''
    const flush = () => { add(line); line = '' }
    for (const n of nodes) {
      if (n.type === 'Text') line += n.data
      else if (n.type === 'ExpressionTag') line += '{}'
      else flush()
    }
    flush()
  }
  const visit = (n) => {
    if (!n || typeof n !== 'object' || seen.has(n)) return
    seen.add(n)
    if (Array.isArray(n)) return n.forEach(visit)
    if (n.type === 'Comment' || n.type === 'StyleSheet') return
    if (n.type === 'Fragment') run(n.nodes)
    if (n.type === 'Attribute' && Array.isArray(n.value)) run(n.value)
    if (n.type === 'Literal' && typeof n.value === 'string') add(n.value)
    if (n.type === 'TemplateLiteral') add(n.quasis.map((q) => q.value.cooked).join('{}'))
    for (const key in n) if (key !== 'parent' && key !== 'css' && key !== 'loc') visit(n[key])
  }
  visit(ast)
}

/** Строки Rust вне тестов, комментариев и сообщений для разработчика. */
function fromRust(code, add) {
  const cut = code.search(/#\[cfg\(test\)\]\s*mod \w+ \{/)
  const text = cut < 0 ? code : code.slice(0, cut)
  const token = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|r#"([\s\S]*?)"#|"((?:\\[\s\S]|[^"\\])*)"|'(?:\\.|[^'\\])'/g
  for (let m; (m = token.exec(text)); ) {
    const raw = m[1] ?? m[2]
    if (raw === undefined) continue
    const before = text.slice(Math.max(0, m.index - 24), m.index)
    if (/(expect|panic!|unreachable!|assert\w*!|warn!|info!|error!|debug!|context)\(\s*$/.test(before)) continue
    const s = m[1] ?? raw.replace(/\\\r?\n\s*/g, '').replace(/\\n/g, '\n').replace(/\\"/g, '"').replace(/\\\\/g, '\\').replace(/\\u\{(\w+)\}/g, (_, h) => String.fromCodePoint(parseInt(h, 16)))
    add(s.replace(/\{\{|\}\}/g, '').replace(/\{[^{}\s]*\}/g, '{}'))
  }
}

/** Описания листов и списки системы: все русские строки, вставки `{поле}` — `{}`. */
function fromJson(code, add) {
  const visit = (v) => {
    if (typeof v === 'string') add(v.replace(/\{[^{}]*\}/g, '{}'))
    else if (v && typeof v === 'object') Object.values(v).forEach(visit)
  }
  visit(JSON.parse(code))
}

/** Надпись → где встречается. Многострочное делится: на экране это абзацы. */
export function extract() {
  const found = new Map()
  const adder = (where) => (s) => {
    for (const line of s.split('\n')) {
      const key = norm(line)
      if (CYR.test(key)) found.set(key, (found.get(key) ?? new Set()).add(where))
    }
  }
  const web = join(ROOT, 'web/src')
  for (const f of files(web, ['.ts', '.svelte'], (n) => n === 'protocol' || n === 'i18n' || n.endsWith('.test.ts'))) {
    const add = adder(relative(ROOT, f).replaceAll('\\', '/'))
    const code = readFileSync(f, 'utf8')
    if (f.endsWith('.svelte')) fromSvelte(code, add)
    else fromTs(code, add)
  }
  const tests = (n) => n === 'tests' || n === 'target' || n === 'examples' || n === 'gen' || /tests?\.rs$/.test(n) || n === 'bin'
  for (const dir of ['crates/core', 'crates/protocol', 'crates/server', 'crates/storage', 'crates/systems', 'crates/system-api', 'crates/wiki', 'crates/dungeon', 'app/src-tauri', 'systems/dnd5e'])
    for (const f of files(join(ROOT, dir, 'src'), ['.rs'], tests)) fromRust(readFileSync(f, 'utf8'), adder(relative(ROOT, f).replaceAll('\\', '/')))
  // Справочник (content/srd) переводит tools/build_wiki_en.mjs.
  for (const f of files(join(ROOT, 'systems/dnd5e'), ['.json'], (n) => !['sheets', 'content'].includes(n) && !n.endsWith('.json')))
    fromJson(readFileSync(f, 'utf8'), adder(relative(ROOT, f).replaceAll('\\', '/')))
  return found
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const all = extract()
  const by = {}
  let chars = 0
  for (const [k, w] of all) {
    const g = [...w][0].split('/').slice(0, 3).join('/')
    by[g] = (by[g] ?? 0) + 1
    chars += k.length
  }
  console.log(all.size, 'надписей,', chars, 'знаков')
  console.table(by)
}
