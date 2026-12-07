const byId = (id) => document.getElementById(id)
const portrait = '../../web/public/portraits/'
const art = '../../systems/dnd5e/content/images/'
const tokens = {
  hero: { name: 'Искра', image: portrait + 'young-mage.svg', info: 'Волшебница · 3 уровень', hp: 18, max: 24, ac: 13 },
  goblin: { name: 'Гоблин', image: art + 'monster__goblin-warrior.webp', info: 'Противник', hp: 12, max: 12, ac: 15 },
  ally: { name: 'Мира', image: portrait + 'shield-maiden.svg', info: 'Воительница · 3 уровень', hp: 26, max: 31, ac: 17 },
}
const items = [
  { name: 'Длинный меч', group: 'Снаряжение', image: 'item__longsword.webp', info: '1d8 рубящего · 3 фнт', equipped: true, count: 1 },
  { name: 'Зелье лечения', group: 'Расходники', image: 'magic__potions-of-healing.webp', info: 'Восстанавливает 2d4 + 2 хита', count: 2 },
  { name: 'Свиток заклинания', group: 'Расходники', image: 'magic__spell-scroll.webp', info: 'Один заряд', count: 1 },
  { name: 'Кинжал', group: 'Снаряжение', image: 'item__dagger.webp', info: '1d4 колющего · 1 фнт', equipped: false, count: 1 },
]
const current = {
  role: 'master', panel: 'actions', token: 'hero', turn: 0, round: 2, active: true,
  pendingAttack: false, manual: false, zoom: 1, request: null, slots: 2, hitDice: 3, status: '',
}
const shortcuts = {
  next: 'Следующий ход', request: 'Запросить бросок', hp: 'Хиты', condition: 'Состояния',
  attack: 'Атака', check: 'Проверка', save: 'Спасбросок', spells: 'Заклинания',
  inventory: 'Инвентарь', dice: 'Кубики', rest: 'Отдых', sheet: 'Лист героя',
}
const defaults = {
  master: { side: 'right', width: 312, dense: true, closed: false, initiative: true, recent: false, dock: ['next', 'request', 'hp', 'dice'] },
  player: { side: 'right', width: 292, dense: true, closed: true, initiative: true, recent: false, dock: ['attack', 'spells', 'inventory', 'dice'] },
}
const layouts = structuredClone(defaults)
for (const role of Object.keys(layouts)) {
  try {
    const saved = JSON.parse(localStorage.getItem(`rustforge-mockup-layout-${role}`))
    if (!saved) continue
    for (const key of ['dense', 'closed', 'initiative', 'recent']) {
      if (typeof saved[key] === 'boolean') layouts[role][key] = saved[key]
    }
    if (saved.side === 'left') layouts[role].side = 'left'
    if (Number.isFinite(saved.width)) layouts[role].width = Math.max(260, Math.min(420, saved.width))
    if (Array.isArray(saved.dock)) layouts[role].dock = defaults[role].dock.map((fallback, i) => availableShortcuts(role).includes(saved.dock[i]) ? saved.dock[i] : fallback)
  } catch {
    // Макет работает и при запрещённом локальном хранилище.
  }
}
function availableShortcuts(role) {
  return Object.keys(shortcuts).filter((command) => role === 'master' || !['next', 'request', 'hp', 'condition'].includes(command))
}
function persistLayout() {
  try { localStorage.setItem(`rustforge-mockup-layout-${current.role}`, JSON.stringify(layouts[current.role])) } catch {}
}

let tool = 'select'
let rulerStart = null
let measurement = ''
let pingTimer
let sideMarkup = ''
const turns = ['hero', 'goblin', 'ally']
const events = [
  ['21:14', 'Мира вошла в склеп.'],
  ['21:16', 'Мастер начал бой. Ход Искры.'],
]
const dialog = byId('dialog')
const dialogBody = byId('dialog-body')
const die = (sides) => Math.floor(Math.random() * sides) + 1
const button = (label, command, style = '') => `<button class="${style}" data-do="${command}">${label}</button>`
const stat = (name, value, extra = '', type = '') => `<div class="stat ${type}"><span>${name}</span><b>${value}</b>${extra}</div>`
const bar = (percent) => `<div class="bar"><i style="width:${percent}%"></i></div>`
const effect = () => current.status ? `<small>${current.status}</small>` : ''
const lastEvents = (list) => list.map(([time, note]) => `<li><span>${time}</span>${note}</li>`).join('')

function log(note) {
  const time = new Intl.DateTimeFormat('ru', { hour: '2-digit', minute: '2-digit' }).format(new Date())
  events.unshift([time, note])
  byId('recent').innerHTML = lastEvents(events.slice(0, 2))
}

function card(token) {
  const isHero = token === tokens.hero
  return `<section class="side-card">
    <div class="identity"><img class="avatar" src="${token.image}" alt="">
      <div><h3>${token.name}</h3><small>${token.info}</small></div>
      ${isHero && current.turn === 0 && current.active ? '<span class="tag">Ход</span>' : ''}
    </div>
    <div class="stats">
      ${stat('Хиты', `${token.hp} / ${token.max}`, bar(100 * token.hp / token.max), 'hp')}
      ${stat('КЗ', token.ac)}
      ${stat(isHero ? 'Ячейки I' : 'Скорость', isHero ? `${current.slots} / 4` : '30 фт')}
    </div>
    ${isHero ? effect() : ''}
  </section>`
}

function render() {
  const player = current.role === 'player'
  const layout = layouts[current.role]
  document.body.classList.toggle('panel-left', layout.side === 'left')
  document.body.classList.toggle('panel-closed', layout.closed)
  document.body.classList.toggle('dense', layout.dense)
  document.body.classList.toggle('tool-ruler', tool === 'ruler')
  document.body.classList.toggle('tool-ping', tool === 'ping')
  document.body.style.setProperty('--panel-width', `${layout.width}px`)
  document.querySelector('.initiative').hidden = !layout.initiative
  byId('recent-section').hidden = !layout.recent || current.panel === 'journal'
  document.querySelector('.masthead [data-toggle-panel]').setAttribute('aria-label', layout.closed ? 'Открыть панель' : 'Свернуть панель')
  document.querySelectorAll('[data-tool]').forEach((element) => element.setAttribute('aria-pressed', String(element.dataset.tool === tool)))
  const dock = layout.dock.map((action, i) => button(`<kbd>${i + 1}</kbd>${shortcuts[action]}`, action)).join('')
  if (byId('dock').innerHTML !== dock) byId('dock').innerHTML = dock
  document.body.classList.toggle('player', player)
  document.querySelectorAll('[data-role]').forEach((element) => element.setAttribute('aria-pressed', String(element.dataset.role === current.role)))
  document.querySelectorAll('[data-panel]').forEach((element) => element.setAttribute('aria-pressed', String(element.dataset.panel === current.panel)))
  document.querySelectorAll('.token').forEach((element) => element.classList.toggle('selected', element.dataset.token === current.token))
  document.querySelectorAll('.turn').forEach((element) => {
    const active = current.active && element.dataset.token === turns[current.turn]
    element.classList.toggle('active', active)
    element.querySelector('small').textContent = active ? 'Текущий ход' : 'В очереди'
  })
  byId('map').classList.toggle('targeting', current.pendingAttack)
  byId('round').textContent = current.active ? current.round : '—'
  byId('mode-label').textContent = current.manual ? 'Ручной бой' : 'Упрощённый'
  byId('mode-label').hidden = player
  byId('map-status').textContent = current.pendingAttack ? 'Огненный снаряд · выберите цель на карте'
    : tool === 'ruler' ? measurement || 'Линейка · укажите две точки'
    : tool === 'ping' ? 'Пинг · укажите точку' : ''
  const prompt = byId('map-request')
  const request = player && current.request && (layout.closed || current.panel !== 'actions') ? current.request : null
  prompt.hidden = !request
  if (request) prompt.innerHTML = `<span>${request.label} · СЛ ${request.dc}</span>${button('Бросить', 'answer', 'primary')}`
  const heroPanel = current.panel === 'hero'
  byId('side-title').textContent = current.panel === 'journal' ? 'Журнал стола' : heroPanel || player ? 'Карточка героя' : 'Управление боем'
  let content = card(heroPanel || player ? tokens.hero : tokens[current.token])
  if (heroPanel) {
    content += `<section class="side-card"><h3>Опыт и восстановление</h3>
      <div class="xp"><small>Опыт · 1 450 / 2 700</small>${bar(54)}</div>
      <small>Кости хитов · ${current.hitDice} из 3</small>
      <div class="quick">${button('Полный лист', 'sheet')}${button('Отдых', 'rest')}</div>
    </section>`
  } else if (player) {
    if (current.request) content += `<section class="side-card request"><h3>Мастер запросил бросок</h3>
      <small>${current.request.label} · СЛ ${current.request.dc}</small>
      ${button('Бросить спасбросок', 'answer', 'primary')}</section>`
    content += `<section class="side-card"><h3>Атаки и проверки</h3>
      ${button('Огненный снаряд <span>+5 к атаке</span>', 'attack', 'action')}
      <div class="quick">${button('Заклинания', 'spells')}${button('Проверка', 'check')}${button('Спасбросок', 'save')}${button('Отдых', 'rest')}</div>
    </section>`
    if (current.turn === 0 && current.active) content += button('Закончить ход', 'next', 'primary wide')
  } else {
    const action = current.active ? button('Следующий ход →', 'next', 'primary wide') : button('Начать бой', 'start', 'primary wide')
    content += `<section class="side-card"><h3>Бой и проверки</h3>${action}
      <div class="quick">
        ${button('Запросить бросок', 'request')}${button('Хиты', 'hp')}
        ${button('Состояния', 'condition')}${button('Отдых', 'rest')}
      </div>
      <div class="row">${button(current.manual ? 'Включить упрощённый бой' : 'Ручной бой', 'mode', 'link')}
        ${current.active ? button('Завершить бой', 'end', 'link') : ''}</div>
    </section>`
  }
  if (current.panel === 'journal') content = `<ol class="journal">${lastEvents(events)}</ol>`
  if (content !== sideMarkup) {
    byId('side-body').innerHTML = content
    sideMarkup = content
  }
}

function open(name, context, content, wide = false) {
  byId('dialog-title').textContent = name
  byId('dialog-context').textContent = context
  dialog.classList.toggle('inventory', wide)
  dialogBody.innerHTML = content
  if (!dialog.open) dialog.showModal()
}

function showDice() {
  open('Бросок кубиков', 'Летопись', `
    <div class="segments" aria-label="Кость">${[4, 6, 8, 10, 12, 20, 100].map((n) => `<button data-die="${n}" aria-pressed="${n === 20}">d${n}</button>`).join('')}</div>
    <div class="row"><label class="field">Количество<input id="count" type="number" value="1" min="1" max="20"></label>
      <label class="field">Модификатор<input id="modifier" type="number" value="0" min="-30" max="30"></label></div>
    <label class="field">Режим<select id="edge"><option value="">Обычный</option><option value="high">Преимущество</option><option value="low">Помеха</option></select></label>
    ${button('Бросить', 'roll', 'primary')}<div class="result" id="roll-result" aria-live="polite"></div>
    <details><summary>Ввести формулу</summary><label class="field">Формула<input id="formula" placeholder="2d6+3"></label></details>`)
}

function showLayout() {
  const layout = layouts[current.role]
  open('Настроить стол', current.role === 'master' ? 'Вид мастера' : 'Вид игрока', `
    <div class="settings-presets">${button('Только карта', 'preset-map')}${button('Ведение боя', 'preset-fight')}${button('С журналом', 'preset-log')}</div>
    <label class="setting">Расположение панели<select data-layout="side"><option value="right">Справа</option><option value="left"${layout.side === 'left' ? ' selected' : ''}>Слева</option></select></label>
    <label class="setting"><span>Ширина панели · <output id="panel-width-value">${layout.width} px</output></span><input data-layout="width" type="range" min="260" max="420" value="${layout.width}"></label>
    ${[['dense', 'Компактные строки'], ['closed', 'Свернуть панель'], ['initiative', 'Показывать инициативу'], ['recent', 'Последние события в панели']].map(([key, title]) => `<label class="setting">${title}<input type="checkbox" data-layout="${key}"${layout[key] ? ' checked' : ''}></label>`).join('')}
    <div class="settings-actions"><h3>Кнопки над картой</h3>
    ${layout.dock.map((action, i) => `<label class="setting">Клавиша ${i + 1}<select data-slot="${i}">${availableShortcuts(current.role).map((key) => `<option value="${key}"${action === key ? ' selected' : ''}>${shortcuts[key]}</option>`).join('')}</select></label>`).join('')}
    </div>
    <div class="row">${button('Готово', 'layout-done', 'primary')}${button('Сбросить настройки', 'preset-reset', 'plain')}</div>`)
}

function applyPreset(preset) {
  const layout = layouts[current.role]
  if (preset === 'reset') layouts[current.role] = structuredClone(defaults[current.role])
  else {
    layout.closed = preset === 'map'
    layout.initiative = preset !== 'map'
    layout.recent = preset === 'log'
    current.panel = 'actions'
  }
  persistLayout()
  showLayout()
}

function setTool(value) {
  tool = value
  rulerStart = null
  measurement = ''
  current.pendingAttack = false
  byId('ruler-line').setAttribute('hidden', '')
}

function markMap(event) {
  if (tool === 'select' || event.target.closest('button')) return
  const box = byId('map').getBoundingClientRect()
  const x = (event.clientX - box.left) / box.width * 1000
  const y = (event.clientY - box.top) / box.height * 700
  if (tool === 'ping') {
    const dot = byId('map-ping')
    dot.setAttribute('cx', x)
    dot.setAttribute('cy', y)
    dot.hidden = false
    dot.removeAttribute('hidden')
    clearTimeout(pingTimer)
    pingTimer = setTimeout(() => dot.setAttribute('hidden', ''), 1800)
  } else {
    const line = byId('ruler-line')
    const [fromX, fromY] = rulerStart ?? [x, y]
    line.setAttribute('x1', fromX)
    line.setAttribute('y1', fromY)
    line.setAttribute('x2', x)
    line.setAttribute('y2', y)
    line.toggleAttribute('hidden', !rulerStart)
    measurement = rulerStart ? `Расстояние · ${Math.round(Math.hypot(x - fromX, y - fromY) / 10)} фт` : 'Линейка · укажите вторую точку'
    rulerStart = rulerStart ? null : [x, y]
  }
  render()
}

const bag = { selected: 1, filter: 'Все', query: '' }
function showBag() {
  open('Инвентарь', 'Искра', `
    <div class="bag-summary"><span><b>23</b> зм</span><span><b>34 / 120</b> фнт</span><span>Снаряжение и расходники</span></div>
    <label class="field"><span class="subtle">Поиск предметов</span><input id="bag-search" type="search" placeholder="Название предмета"></label>
    <div class="segments" id="bag-filters">${['Все', 'Снаряжение', 'Расходники'].map((filter) => `<button data-filter="${filter}" aria-pressed="${filter === bag.filter}">${filter}</button>`).join('')}</div>
    <div class="bag-layout"><div id="bag-items" class="bag-grid"></div><div id="bag-item" class="item-detail"></div></div>`, true)
  byId('bag-search').value = bag.query
  renderBag()
}

function renderBag() {
  const available = items.filter((item) => item.count && (bag.filter === 'Все' || bag.filter === item.group) && item.name.toLowerCase().includes(bag.query.toLowerCase()))
  if (!available.includes(items[bag.selected])) bag.selected = items.indexOf(available[0])
  const selected = items[bag.selected]
  byId('bag-items').innerHTML = available.map((item) => `
    <button class="item" data-item="${items.indexOf(item)}" aria-pressed="${item === selected}">
      <img src="${art + item.image}" alt=""><span>${item.name}<small>${item.equipped ? 'Надето' : item.group}</small></span><strong>×${item.count}</strong>
    </button>`).join('') || '<p class="subtle">Предметы не найдены.</p>'
  byId('bag-item').innerHTML = selected ? `<img src="${art + selected.image}" alt=""><h3>${selected.name}</h3><p class="subtle">${selected.info}</p>
    <div class="row">${selected.group === 'Расходники' ? button('Использовать', 'use-item', 'primary') : button(selected.equipped ? 'Снять' : 'Надеть', 'equip', 'primary')}${button('Передать', 'transfer')}</div>` : '<p class="subtle">Выберите предмет.</p>'
}

function changeHp(token, change) {
  const old = token.hp
  token.hp = Math.min(token.max, Math.max(0, token.hp + change))
  return token.hp - old
}

function performAttack(id) {
  if (id === 'hero') return
  current.pendingAttack = false
  const target = tokens[id]
  const result = die(20)
  const hit = result === 20 || (result !== 1 && result + 5 >= target.ac)
  const damage = hit ? die(10) + (result === 20 ? die(10) : 0) : 0
  if (hit && !current.manual) changeHp(target, -damage)
  const outcome = hit ? `попадание · ${damage} урона` : 'промах'
  log(`Искра → ${target.name}. ${result} + 5 = ${result + 5} · ${outcome}.`)
  const impact = byId('impact')
  const marker = document.querySelector(`.token[data-token="${id}"]`)
  impact.style.left = marker.style.getPropertyValue('--x')
  impact.style.top = marker.style.getPropertyValue('--y')
  impact.textContent = hit ? `Попадание −${damage}` : 'Промах'
  impact.hidden = true
  requestAnimationFrame(() => { impact.hidden = false })
  render()
}

function respondToRequest() {
  const { label, dc } = current.request
  const face = die(20)
  const total = face + 2
  log(`Искра · ${label.toLowerCase()} · ${face} + 2 = ${total} против СЛ ${dc}. ${total >= dc ? 'Успех.' : 'Провал.'}`)
  current.request = null
}

const commands = {
  dice: showDice,
  inventory: showBag,
  'preset-map'() { applyPreset('map') },
  'preset-fight'() { applyPreset('fight') },
  'preset-log'() { applyPreset('log') },
  'preset-reset'() { applyPreset('reset') },
  'layout-done'() { dialog.close() },
  next() {
    current.turn = (current.turn + 1) % turns.length
    if (current.turn === 0) current.round++
    log(`Ход · ${tokens[turns[current.turn]].name}.`)
  },
  start() { current.active = true; current.turn = 0; current.round = 1; log('Бой начался.') },
  end() { current.active = false; log('Бой завершён.') },
  mode() { current.manual = !current.manual; log(current.manual ? 'Включён ручной бой.' : 'Включён упрощённый бой.') },
  attack() { const pending = !current.pendingAttack; setTool('select'); current.pendingAttack = pending; if (dialog.open) dialog.close() },
  spells() { open('Заклинания', 'Искра', `${button('Огненный снаряд · заговор', 'attack', 'action')}${button('Щит · 1 ячейка', 'shield', 'action')}`) },
  shield() {
    if (current.slots === 0) { log('У Искры закончились ячейки I круга.'); return }
    current.slots--
    current.status = 'Щит · +5 к КЗ до следующего хода'
    log('Искра сотворила «Щит».'); dialog.close()
  },
  check() { open('Проверка навыка', 'Искра', `${button('Внимательность <span>+2</span>', 'perception', 'action')}${button('Магия <span>+5</span>', 'arcana', 'action')}`) },
  save() { open('Спасбросок', 'Искра', `${button('Ловкость <span>+2</span>', 'dex', 'action')}${button('Мудрость <span>+3</span>', 'wis', 'action')}`) },
  perception() { heroRoll('Внимательность', 2) },
  arcana() { heroRoll('Магия', 5) },
  dex() { heroRoll('Спасбросок Ловкости', 2) },
  wis() { heroRoll('Спасбросок Мудрости', 3) },
  request() {
    open('Запросить бросок', 'Панель мастера', `
      <label class="field">Проверка<select id="request-kind"><option>Спасбросок Ловкости</option><option>Спасбросок Мудрости</option><option>Внимательность</option></select></label>
      <label class="field">Сложность<input id="dc" type="number" value="13" min="1" max="30"></label>
      <div class="row">Кому <label><input type="checkbox" id="request-hero" checked> Искра</label><label><input type="checkbox" id="request-ally"> Мира</label></div>
      ${button('Отправить запрос', 'send-request', 'primary')}<div class="result" id="request-result" aria-live="polite"></div>`)
  },
  'send-request'() {
    const recipients = [byId('request-hero').checked && 'Искра', byId('request-ally').checked && 'Мира'].filter(Boolean)
    if (!recipients.length) { byId('request-result').textContent = 'Выберите хотя бы одного героя.'; return }
    const label = byId('request-kind').value
    const dc = Math.min(30, Math.max(1, Number(byId('dc').value) || 13))
    if (recipients.includes('Искра')) current.request = { label, dc }
    log(`Запрос · ${label} · СЛ ${dc} · ${recipients.join(', ')}.`)
    dialog.close()
  },
  answer: respondToRequest,
  hp() {
    const target = tokens[current.token]
    open('Изменить хиты', target.name, `<label class="field">Количество<input id="hp-value" type="number" min="1" max="99" value="5"></label>
      <div class="quick">${button('Нанести урон', 'damage')}${button('Вылечить', 'heal', 'primary')}</div>`)
  },
  damage() { manualHp(-1) },
  heal() { manualHp(1) },
  condition() {
    open('Состояния', tokens[current.token].name, `<label class="field">Состояние<select id="condition"><option>Без состояний</option><option>Отравлена</option><option>Опутана</option><option>Испугана</option></select></label>${button('Применить', 'set-condition', 'primary')}`)
  },
  'set-condition'() {
    const status = byId('condition').value
    if (current.token === 'hero') current.status = status === 'Без состояний' ? '' : status
    log(`${tokens[current.token].name} · ${status}.`); dialog.close()
  },
  rest() { open('Отдых', 'Искра', `<small>Кости хитов · ${current.hitDice} из 3</small>${button('Короткий отдых · бросить 1d6 + 2', 'short', 'action')}${button('Долгий отдых', 'long', 'action')}`) },
  short() {
    if (current.hitDice === 0) { log('У Искры закончились кости хитов.'); return }
    current.hitDice--
    const recovered = changeHp(tokens.hero, die(6) + 2)
    log(`Короткий отдых · Искра восстановила ${recovered} хитов.`)
    dialog.close()
  },
  long() {
    changeHp(tokens.hero, tokens.hero.max)
    current.hitDice = 3
    current.slots = 4
    current.status = ''
    log('Долгий отдых · хиты, кости хитов и ячейки восстановлены.')
    dialog.close()
  },
  sheet() {
    open('Искра', 'Лист героя', `${card(tokens.hero)}<div class="stats">${stat('Сила', 8)}${stat('Ловкость', 14)}${stat('Телосложение', 14)}${stat('Интеллект', 16)}${stat('Мудрость', 12)}${stat('Харизма', 10)}</div>`)
  },
  roll: rollDice,
  'use-item'() {
    const item = items[bag.selected]
    item.count--
    const restored = item.name === 'Зелье лечения' ? changeHp(tokens.hero, die(4) + die(4) + 2) : null
    log(restored === null ? `Искра использовала предмет «${item.name}».` : `Зелье лечения · Искра восстановила ${restored} хитов.`)
    renderBag()
  },
  equip() { items[bag.selected].equipped = !items[bag.selected].equipped; renderBag() },
  transfer() {
    const item = items[bag.selected]
    open('Передать предмет', item.name, '<p>Кому передать один предмет?</p>' + button('Передать Мире', 'transfer-confirm', 'primary'))
  },
  'transfer-confirm'() {
    const item = items[bag.selected]
    item.count--
    log(`Искра передала Мире «${item.name}».`)
    showBag()
  },
}

function manualHp(sign) {
  const delta = Math.max(1, Math.min(99, Number(byId('hp-value').value) || 1)) * sign
  const token = tokens[current.token]
  const change = changeHp(token, delta)
  log(`${token.name} · ${change > 0 ? '+' : ''}${change} хитов.`)
  dialog.close()
}

function heroRoll(label, bonus) {
  const face = die(20)
  log(`Искра · ${label} · ${face} + ${bonus} = ${face + bonus}.`)
  dialog.close()
}

function rollDice() {
  const output = byId('roll-result')
  const formula = byId('formula').value.trim().toLowerCase().replaceAll(' ', '')
  const match = /^(\d*)d(4|6|8|10|12|20|100)([+-]\d+)?$/.exec(formula)
  if (formula && !match) { output.textContent = 'Пример формулы · 2d6+3'; return }
  const sides = match ? Number(match[2]) : Number(dialogBody.querySelector('[data-die][aria-pressed="true"]').dataset.die)
  const count = Math.max(1, Math.min(20, Number(match ? match[1] : byId('count').value) || 1))
  const bonus = Math.max(-30, Math.min(30, Number(match ? match[3] : byId('modifier').value) || 0))
  const edge = count === 1 && sides === 20 && !formula ? byId('edge').value : ''
  const faces = Array.from({ length: edge ? 2 : count }, () => die(sides))
  const value = edge === 'high' ? Math.max(...faces) : edge === 'low' ? Math.min(...faces) : faces.reduce((sum, n) => sum + n, 0)
  const label = `${count}d${sides}${bonus > 0 ? '+' : ''}${bonus || ''} · ${faces.join(', ')} · итог ${value + bonus}`
  output.textContent = label
  log(label)
}

document.addEventListener('click', (event) => {
  const control = event.target.closest('button')
  if (!control) return
  const data = control.dataset
  if (data.role) {
    current.role = data.role
    current.token = 'hero'
    current.panel = 'actions'
    setTool('select')
  }
  if (data.panel) {
    current.panel = data.panel
    layouts[current.role].closed = false
    persistLayout()
  }
  if ('togglePanel' in data) {
    layouts[current.role].closed = !layouts[current.role].closed
    persistLayout()
  }
  if (data.tool) setTool(data.tool)
  if (data.token) {
    if (current.pendingAttack && control.classList.contains('token')) performAttack(data.token)
    else if (current.role === 'master' || data.token === 'hero') current.token = data.token
  }
  if (data.dialog === 'inventory') showBag()
  if (data.dialog === 'dice') showDice()
  if (data.dialog === 'layout') showLayout()
  if (data.dialog === 'journal') open('Летопись', 'Затопленный склеп', `<ol class="journal">${lastEvents(events)}</ol>`)
  if (data.dialog === 'scenes') open('Сцены', 'Тени Серого Предела', '<p>Затопленный склеп <span class="tag">Активная сцена</span></p><p class="subtle">Группа находится на тактической карте.</p>')
  if ('close' in data) dialog.close()
  if (data.die) dialogBody.querySelectorAll('[data-die]').forEach((option) => option.setAttribute('aria-pressed', String(option === control)))
  if (data.filter) {
    bag.filter = data.filter
    byId('bag-filters').querySelectorAll('button').forEach((option) => option.setAttribute('aria-pressed', String(option === control)))
    renderBag()
  }
  if (data.item) { bag.selected = Number(data.item); renderBag() }
  if (data.do) commands[data.do]()
  if (control.id.startsWith('zoom-')) {
    current.zoom = control.id === 'zoom-reset' ? 1 : Math.min(1.65, Math.max(.85, current.zoom + (control.id === 'zoom-in' ? .15 : -.15)))
    byId('map').style.setProperty('--zoom', current.zoom)
  }
  render()
})
document.addEventListener('input', (event) => {
  const input = event.target
  if (input.id === 'bag-search') { bag.query = input.value; renderBag() }
  if (input.dataset.layout) {
    const key = input.dataset.layout
    layouts[current.role][key] = input.type === 'checkbox' ? input.checked : input.type === 'range' ? Number(input.value) : input.value
    if (key === 'width') byId('panel-width-value').textContent = `${input.value} px`
    persistLayout()
    render()
  }
  if (input.dataset.slot) {
    layouts[current.role].dock[Number(input.dataset.slot)] = input.value
    persistLayout()
    render()
  }
})
document.addEventListener('keydown', (event) => {
  if (dialog.open || event.ctrlKey || event.altKey || event.metaKey || event.target.matches('input,select,textarea')) return
  if (event.key === 'Escape') setTool('select')
  else if (/^[1-4]$/.test(event.key)) commands[layouts[current.role].dock[Number(event.key) - 1]]()
  else if (['v', 'r', 'p'].includes(event.key.toLowerCase())) setTool({ v: 'select', r: 'ruler', p: 'ping' }[event.key.toLowerCase()])
  else return
  render()
})
byId('map').addEventListener('click', markMap)
byId('map').addEventListener('contextmenu', (event) => {
  const token = event.target.closest('.token')
  if (!token || (current.role === 'player' && token.dataset.token !== 'hero')) return
  event.preventDefault()
  current.token = token.dataset.token
  current.panel = 'actions'
  layouts[current.role].closed = false
  render()
})
byId('recent').innerHTML = lastEvents(events)
render()
