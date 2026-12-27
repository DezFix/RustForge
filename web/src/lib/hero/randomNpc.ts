// Случайный НПЦ: имя, внешность и черта из своих списков (не из книг).
// Готовый НПЦ — уже текст мастера, поэтому складывается сразу на его языке.
// Числа для боя берутся у существа бестиария SRD, на которое он похож.
import { tr } from '../i18n/screen'
import type { NpcGood } from '../protocol/dnd5e/NpcGood'

export type Sex = 'm' | 'f'
export type Role = 'innkeeper' | 'guard' | 'trader' | 'townsfolk' | 'priest' | 'bandit'
export type Folk = 'human' | 'dwarf' | 'elf' | 'halfling' | 'gnome' | 'orc' | 'tiefling' | 'goliath' | 'dragonborn'

type Pair = readonly [string, string]

export const ROLES: { id: Role; title: string; name: Pair; stat: string; color: string }[] = [
  { id: 'innkeeper', title: 'Трактирщик', name: ['трактирщик', 'трактирщица'], stat: 'commoner', color: '#8a6a1f' },
  { id: 'guard', title: 'Стражник', name: ['стражник', 'стражница'], stat: 'guard', color: '#2c4f8a' },
  { id: 'trader', title: 'Торговец', name: ['торговец', 'торговка'], stat: 'commoner', color: '#2f6a3e' },
  { id: 'townsfolk', title: 'Горожанин', name: ['горожанин', 'горожанка'], stat: 'commoner', color: '#4a4a52' },
  { id: 'priest', title: 'Жрец', name: ['жрец', 'жрица'], stat: 'priest-acolyte', color: '#4a2a6a' },
  { id: 'bandit', title: 'Бандит', name: ['бандит', 'бандитка'], stat: 'bandit', color: '#7a2a1f' },
]

interface FolkList { id: Folk; title: string; name: Pair; faces: readonly [string[], string[]]; first: readonly [string[], string[]]; last: readonly string[]; looks: readonly string[]; male?: readonly string[] }

const list = (s: string) => s.split(', ')

/** Фамилии-прозвища не склоняются по полу: годятся любому. */
export const FOLKS: FolkList[] = [
  {
    id: 'human', title: 'Человек', name: ['человек', 'человек'],
    faces: ['human-seer human-sailor human-healer human-nomad sellsword bard druid monk'.split(' '), 'human-captain human-alchemist human-witch priestess human-duelist'.split(' ')],
    first: [list('Ивар, Томас, Бернар, Освин, Радомир, Лукан, Эмрик, Гаспар, Велимир, Йорген, Матей, Роланд'), list('Марта, Агнесса, Велена, Ильза, Росина, Бригитта, Тамила, Эдит, Ясна, Клара, Мирабель, Хедвиг')],
    last: list('Колодезь, Рябина, Три Моста, Сухарь, Перевоз, Белый Камень, Подкова, Ветрогон, Старый Брод, Овсяница'),
    looks: ['волосы, стянутые шнурком', 'обветренное лицо', 'чернильные пятна на пальцах', 'веснушки до самых плеч', 'платок, повязанный на удачу'], male: ['голос, сорванный на ветру'],
  },
  {
    id: 'dwarf', title: 'Дварф', name: ['дварф', 'дварфийка'],
    faces: ['dwarf-smith dwarf-brewer dwarf-priest dwarf-warrior'.split(' '), 'dwarf-queen dwarf-runekeeper'.split(' ')],
    first: [list('Борим, Друмлад, Ургость, Холмгар, Скальбург, Грумвольд, Торквин, Одмар, Брокмунд, Кальдур'), list('Хельга, Брунхи, Дагмара, Сигвара, Ульфа, Хильда, Торвеля, Рунхи, Альдвина, Гримма')],
    last: list('Каменный Котёл, Медный Молот, Глубокий Забой, Рудознай, Серая Наковальня, Сто Ступеней, Крепкий Засов, Железный Обруч'),
    looks: ['толстая коса до пояса', 'обожжённые ладони', 'медные кольца в волосах', 'шрам от кирки на лбу', 'плечи шире двери'], male: ['борода, заправленная за ремень', 'борода в трёх косичках'],
  },
  {
    id: 'elf', title: 'Эльф', name: ['эльф', 'эльфийка'],
    faces: ['elf-noble elf-sentinel elf-mariner'.split(' '), 'elf-moon elf-herbalist elf-dancer elf-archer'.split(' ')],
    first: [list('Аэрвин, Илланар, Саэлир, Фаэлин, Наэрвис, Тельвион, Эйланор, Ораэн, Вириссэ, Каэльмир'), list('Илирэн, Саэнвэ, Нимвея, Эйлавин, Лаэтис, Фаэрвэ, Мираэн, Аэлисса, Тиэвель, Силивэ')],
    last: list('Лунный Ручей, Тихий Лист, Поздняя Роса, Серебряная Ива, Долгая Тень, Звёздный Мох, Ясный Полдень, Дальний Берег'),
    looks: ['волосы до лопаток', 'взгляд мимо собеседника', 'тонкий шрам у виска', 'листья, вплетённые в волосы', 'руки без единой мозоли'],
  },
  {
    id: 'halfling', title: 'Полурослик', name: ['полурослик', 'полурослица'],
    faces: ['halfling-chef halfling-scout halfling-rogue'.split(' '), 'halfling-bard halfling-matriarch'.split(' ')],
    first: [list('Пимко, Тобик, Милош, Финч, Овсень, Корбик, Роллин, Дуняш, Вилькин, Бертик'), list('Пеночка, Розмарин, Тильда, Мятка, Ложечка, Дарёнка, Норочка, Первоцвет, Бетси, Корица')],
    last: list('Сдобный Холм, Тёплый Порог, Полная Кружка, Зелёная Дверь, Быстрый Котёл, Мягкая Тропа, Ячменная Горка, Сырная Корка'),
    looks: ['румянец во все щёки', 'кудри, в которых застряла соломинка', 'заплаты на каждом локте', 'босые ноги в дорожной пыли', 'карманы, набитые орехами'],
  },
  {
    id: 'gnome', title: 'Гном', name: ['гном', 'гномка'],
    faces: ['gnome-illusionist gnome-explorer gnome-tinker'.split(' '), 'gnome-apothecary gnome-stargazer'.split(' ')],
    first: [list('Фитиль, Квибус, Нимбик, Зубчик, Вернье, Жужелец, Тиктак, Орешек, Пиликан, Вертун'), list('Нитка, Триоль, Занозка, Биминка, Одёлка, Лорнетта, Пипетта, Твиля, Карамелька, Эннилин')],
    last: list('Тихая Шестерня, Семь Пружин, Искра, Кривое Стекло, Латунный Жук, Вечный Фитиль, Малый Рычаг, Чужая Отвёртка'),
    looks: ['очки с тремя стёклами', 'волосы, торчащие во все стороны', 'копоть на кончике носа', 'пояс с дюжиной мешочков', 'огромные уши'], male: ['бородка клинышком, подпалённая с краю'],
  },
  {
    id: 'orc', title: 'Орк', name: ['орк', 'орчанка'],
    faces: ['orc-chief orc-bard orc-druid'.split(' '), 'orc-mystic orc-sailor'.split(' ')],
    first: [list('Грошак, Урзул, Дренгар, Мургаш, Торбаг, Харгун, Браголь, Охзар, Рыкдан, Шарнак'), list('Орша, Гарунда, Мухрана, Ясгра, Вурзана, Шаграна, Зулмага, Дурхана, Кезра, Ургана')],
    last: list('Сломанный Клык, Два Топора, Красная Глина, Долгий Шаг, Громкий Шёпот, Костёр, Сухая Степь, Бычий Рог'),
    looks: ['обломанный клык', 'татуировка волны на плече', 'голос, от которого дрожит посуда', 'аккуратно заплетённые волосы', 'кожа в мелких шрамах'],
  },
  {
    id: 'tiefling', title: 'Тифлинг', name: ['тифлинг', 'тифлинг'],
    faces: ['tiefling-noble tiefling-monk tiefling-sage tiefling-bard'.split(' '), 'tiefling-oracle tiefling-rogue tiefling-paladin'.split(' ')],
    first: [list('Мордвин, Каллиан, Дамир, Зефирин, Арденос, Лирдан, Ксарион, Виктарий, Севрин, Малекант'), list('Незрима, Калистея, Орианта, Дамаэль, Заринея, Лериана, Вельвета, Фелиция, Актиния, Миррана')],
    last: list('Холодный Уголь, Чужая Вина, Надежда, Полночь, Тёмный Мёд, Последний Грош, Добрая Весть, Пепел'),
    looks: ['кончики рогов в серебре', 'перчатки даже в жару', 'хвост, который выдаёт волнение', 'запах дыма от плаща', 'серьги в обоих рогах'],
  },
  {
    id: 'goliath', title: 'Голиаф', name: ['голиаф', 'голиаф'],
    faces: ['goliath goliath-champion goliath-monk'.split(' '), 'goliath-shaman goliath-guard'.split(' ')],
    first: [list('Ауканур, Эглан, Кавакор, Мантур, Илоак, Тотмар, Варгун, Гаэтор, Пенавар, Ломахар'), list('Галтеа, Орилаи, Непалоа, Катомеа, Вауна, Манеоа, Телареа, Утаи, Иланеа, Кударани')],
    last: list('Верный Канат, Над Облаками, Ловец Эха, Снежный Мост, Камнепад, Первый Наст, Высокий Костёр'),
    looks: ['каменно-серая кожа с тёмными узорами', 'рост под самую притолоку', 'меховой воротник в любую погоду', 'ладони размером с миску'],
  },
  {
    id: 'dragonborn', title: 'Драконорождённый', name: ['драконорождённый', 'драконорождённая'],
    faces: ['dragonborn-gold dragonborn-bronze dragonborn-blue dragonborn-black'.split(' '), 'dragonborn-white dragonborn-green'.split(' ')],
    first: [list('Балзарр, Доннарак, Гхешар, Кривианд, Медракс, Надраар, Разданор, Торракс, Шамаруш, Хесканар'), list('Акрасса, Биррика, Дармисса, Фариззана, Харашши, Кориссана, Мишарра, Налисса, Суриккана, Торавесса')],
    last: list('Тёплый Пепел, Стальная Чешуя, Ровный Огонь, Долгая Клятва, Гребень, Янтарь, Чистая Медь'),
    looks: ['чешуя, потускневшая на локтях', 'дымок из ноздрей при смехе', 'отколотый гребень', 'начищенные до блеска когти', 'низкий рокочущий голос'],
  },
]

const ROLE_LOOKS: Record<Role, readonly string[]> = {
  innkeeper: ['передник с пятном от вина', 'полотенце через плечо', 'связка ключей на поясе'],
  guard: ['начищенный шлем под мышкой', 'стоптанные сапоги', 'плащ в цветах города'],
  trader: ['перстень на каждом пальце', 'счётная дощечка на шнурке', 'дорожный плащ с потайными карманами'],
  townsfolk: ['латаный, но чистый кафтан', 'корзина на локте', 'деревянные башмаки'],
  priest: ['простая ряса', 'священный символ, стёртый прикосновениями', 'запах ладана'],
  bandit: ['шарф, закрывающий подбородок', 'кинжал напоказ', 'кольцо с чужим гербом'],
}

const TRAITS: readonly string[] = [
  'Верит каждой байке и пересказывает её громче.', 'Торгуется даже о погоде.', 'Никогда не садится спиной к двери.', 'Записывает чужие долги в память, а свои забывает.',
  'Отвечает вопросом на вопрос.', 'Боится гусей и не скрывает этого.', 'Кормит всех бродячих кошек в округе.', 'Говорит шёпотом, когда злится.',
  'Помнит каждого, кто хоть раз нагрубил.', 'Считает себя знатоком вин, но пьёт только воду.', 'Каждую ночь видит один и тот же сон о море.', 'Насвистывает одну мелодию, не замечая этого.',
  'Ищет сбежавшего младшего брата.', 'Хранит письмо, которое боится вскрыть.', 'Не умеет врать и краснеет от каждой попытки.', 'Раздаёт советы, о которых никто не просил.',
  'Мечтает уехать и уже десять лет собирает сундук.', 'Подозревает в каждом чужаке сборщика налогов.', 'Смеётся первее всех над своими шутками.', 'Знает короткую дорогу куда угодно и всегда ошибается.',
  'Платит за сироту в соседнем приюте, но просит молчать.', 'Коллекционирует пуговицы с мест происшествий.', 'Спорит ради спора, но быстро остывает.', 'Носит амулет от сглаза и предлагает купить такой же.',
]

export type Trade = 'alchemist' | 'armorer' | 'weaponsmith' | 'herbalist' | 'bookseller' | 'grocer' | 'tailor' | 'magic'

type Wares = readonly [string, number][]
const gear = (ids: string, n: number): [string, number][] => ids.split(' ').map((id) => [`item/${id}`, n])
const magic = (ids: string, n: number): [string, number][] => ids.split(' ').map((id) => [`magic/${id}`, n])

/** Виды лавок и их запас: статьи предметов SRD. У волшебных цены в SRD нет —
    её назначает мастер, до этого товар не продаётся. */
export const TRADES: { id: Trade; title: string; name: Pair; wares: Wares }[] = [
  { id: 'alchemist', title: 'Алхимик', name: ['алхимик', 'алхимик'], wares: [
    ...gear('healers-kit', 4), ...gear('herbalism-kit component-pouch', 2), ...gear('pouch', 6),
    ...magic('potions-of-healing', 4), ...magic('potion-of-climbing', 3), ...magic('potion-of-water-breathing potion-of-resistance potion-of-growth potion-of-animal-friendship oil-of-slipperiness', 1)] },
  { id: 'armorer', title: 'Бронник', name: ['бронник', 'бронница'], wares: [
    ...gear('padded-armor leather-armor hide-armor', 3), ...gear('studded-leather-armor chain-shirt scale-mail ring-mail', 2), ...gear('chain-mail breastplate splint-armor', 1), ...gear('shield', 5)] },
  { id: 'weaponsmith', title: 'Оружейник', name: ['оружейник', 'оружейница'], wares: [
    ...gear('dagger handaxe spear javelin', 5), ...gear('mace shortsword longsword battleaxe warhammer', 3), ...gear('rapier scimitar greatsword greataxe halberd light-crossbow shortbow longbow', 2), ...gear('arrows bolts', 8), ...gear('quiver', 3)] },
  { id: 'herbalist', title: 'Травник', name: ['травник', 'травница'], wares: [
    ...gear('herbalism-kit', 2), ...gear('healers-kit', 5), ...gear('pouch', 8), ...gear('druidic-focus quarterstaff sickle', 2), ...gear('component-pouch', 2), ...magic('potions-of-healing', 2)] },
  { id: 'bookseller', title: 'Книжник', name: ['книжник', 'книжница'], wares: [
    ...gear('book', 8), ...gear('parchment', 40), ...gear('spellbook', 2), ...gear('calligraphers-supplies scholars-pack diplomats-pack', 2), ...gear('pouch', 4), ...gear('arcane-focus', 1)] },
  { id: 'grocer', title: 'Бакалейщик', name: ['бакалейщик', 'бакалейщица'], wares: [
    ...gear('explorers-pack', 4), ...gear('dungeoneers-pack burglars-pack', 2), ...gear('pouch', 10), ...gear('crowbar travelers-clothes healers-kit', 3), ...gear('dice-set playing-card-set', 3), ...gear('smiths-tools carpenters-tools quiver', 2), ...gear('arrows bolts', 4), ...gear('parchment', 10)] },
  { id: 'tailor', title: 'Портной', name: ['портной', 'портниха'], wares: [
    ...gear('travelers-clothes', 8), ...gear('robe', 5), ...gear('pouch', 6), ...gear('padded-armor', 3), ...gear('leather-armor leatherworkers-tools weavers-tools', 2), ...gear('entertainers-pack quiver', 1)] },
  { id: 'magic', title: 'Волшебные товары', name: ['торговец волшебными товарами', 'торговка волшебными товарами'], wares: [
    ...gear('arcane-focus component-pouch', 3), ...gear('spellbook', 2), ...magic('potions-of-healing spell-scroll', 3),
    ...magic('bag-of-holding cloak-of-protection goggles-of-night rope-of-climbing hat-of-disguise boots-of-elvenkind cloak-of-elvenkind wand-of-magic-missiles wand-of-secrets immovable-rod sending-stones pearl-of-power', 1)] },
]
export const tradeOf = (id: Trade | undefined) => TRADES.find((t) => t.id === id)

export interface RandomNpc {
  role: Role
  /** Вид лавки у торговца. */
  trade?: Trade
  folk: Folk
  sex: Sex
  name: string
  /** Портрет из галереи приложения. */
  face: string
  looks: string
  trait: string
}

const pick = <T,>(from: readonly T[]): T => from[Math.floor(Math.random() * from.length)]
const other = <T,>(from: readonly T[], not?: T): T => (from.length > 1 ? pick(from.filter((x) => x !== not)) : from[0])
export const folkOf = (id: Folk) => FOLKS.find((f) => f.id === id)!
export const roleOf = (id: Role) => ROLES.find((r) => r.id === id)!

export function randomName(folk: Folk, sex: Sex, not = ''): string {
  const f = folkOf(folk)
  const first = other(f.first[sex === 'm' ? 0 : 1].map(tr), not.split(' ')[0])
  return `${first} ${tr(pick(f.last))}`
}

export function randomNpc(role: Role, folk: Folk | '', sex: Sex | '', before?: RandomNpc | null, trade?: Trade): RandomNpc {
  const f = folk || pick(FOLKS).id
  const s = sex || pick(['m', 'f'] as const)
  const own = folkOf(f)
  const look = pick([...own.looks, ...(s === 'm' ? own.male ?? [] : [])])
  const looks = `${tr(look)}, ${tr(pick(ROLE_LOOKS[role]))}`
  return { role, trade: role === 'trader' ? trade ?? before?.trade ?? pick(TRADES).id : undefined, folk: f, sex: s, name: randomName(f, s, before?.name), face: other(own.faces[s === 'm' ? 0 : 1], before?.face), looks: `${looks[0].toUpperCase()}${looks.slice(1)}.`, trait: other(TRAITS.map(tr), before?.trait) }
}

/** «дварф, трактирщица», «гном, алхимик». */
export const kindOf = (n: RandomNpc) => tr(`${folkOf(n.folk).name[n.sex === 'm' ? 0 : 1]}, ${(tradeOf(n.trade) ?? roleOf(n.role)).name[n.sex === 'm' ? 0 : 1]}`)

/** Товары лавки этого вида: 6–8 разных. Цена 0 — по статье; без цены в
    статье лавка покажет «нужна цена». */
export function randomGoods(articles: { id: string; title: string }[], trade: Trade): NpcGood[] {
  const left = tradeOf(trade)!.wares.flatMap(([id, quantity]) => {
    const a = articles.find((x) => x.id === id)
    return a ? [{ article: a.id, name: a.title, quantity, price: 0 }] : []
  })
  const out: NpcGood[] = []
  const want = 6 + Math.floor(Math.random() * 3)
  while (left.length && out.length < want) out.push(...left.splice(Math.floor(Math.random() * left.length), 1))
  return out.sort((a, b) => a.name.localeCompare(b.name, 'ru'))
}

/** В SRD у волшебных предметов нет цены в монетах. */
export const needsPrice = (g: NpcGood) => g.price === 0 && g.article.startsWith('magic/')
