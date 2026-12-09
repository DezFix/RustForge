# Встроенный эмбиент: что сгенерировать

Готовые файлы кладутся в `web/public/ambient/` под точными именами из таблицы. Приложение само предлагает их мастеру: «Атмосфера → Звук → Встроенный фон». Дорожка играет по кругу у всех игроков. Если файла нет, у мастера будет «Ошибка воспроизведения».

## Общие требования ко всем дорожкам

- **Формат:** Ogg Vorbis (`.ogg`), стерео, 44,1 кГц, качество около 128–160 кбит/с. Если генератор отдаёт MP3 или WAV, конвертировать так: `ffmpeg -i in.wav -c:a libvorbis -q:a 5 tavern.ogg`.
- **Длина:** 2–3 минуты (бой — 1,5–2 минуты). Короче надоедает, длиннее раздувает установщик: 10 дорожек дадут примерно 25–35 МБ.
- **Петля:** конец должен переходить в начало без паузы, щелчка и скачка громкости. Без вступления и без финала: нет нарастания в начале, затухания и финального аккорда в конце. В конце та же тональность, темп и плотность, что в начале.
- **Без вокала и слов.** Это фон под голоса игроков в Discord: середина (голосовой диапазон 300–3000 Гц) не перегружена, нет резких ударов и соло на переднем плане.
- **Громкость:** ровная, около −18 LUFS. Тихий фон, а не песня.
- **Стиль:** фэнтези, «живые» инструменты, без электроники (кроме «Тайны», там можно немного дарк-эмбиента).

В конец каждого запроса для ИИ добавлять фразу:

> instrumental, no vocals, seamless loop, no intro, no outro, no fade in, no fade out, steady dynamics, background ambience for tabletop RPG, sits under conversation

## Дорожки

| Файл | Название в приложении | Длина | Запрос (англ., для генератора) |
|---|---|---|---|
| `tavern.ogg` | Таверна | 2–3 мин | Cozy medieval fantasy tavern, lute and fiddle folk tune, soft frame drum, gentle crowd murmur and clinking mugs far in background, warm and friendly, 100 BPM |
| `town.ogg` | Город и рынок | 2–3 мин | Bustling medieval fantasy market town, light hurdy-gurdy and recorder melody, distant crowd and cart wheels, cheerful but calm, 95 BPM |
| `travel.ogg` | Дорога и путешествие | 2–3 мин | Fantasy overland journey, open fields, soft strings and wooden flute, light hand percussion like walking pace, hopeful and adventurous, 85 BPM |
| `forest.ogg` | Лес днём | 2–3 мин | Peaceful enchanted forest by day, birdsong, rustling leaves, soft harp arpeggios and airy flute, calm and magical, slow, 70 BPM |
| `night-camp.ogg` | Ночной привал | 2–3 мин | Night campfire in the wilderness, crackling fire, crickets, distant owl, slow solo nylon guitar and low cello drone, quiet and restful, 60 BPM |
| `dungeon.ogg` | Подземелье | 2–3 мин | Dark underground dungeon ambience, dripping water, low wind through stone corridors, deep sustained drones, sparse distant metallic echoes, tense but slow, no melody hook |
| `mystery.ogg` | Тайна и напряжение | 2–3 мин | Mysterious suspenseful fantasy ambience, soft dark ambient pads, sparse celesta notes, low pulsing heartbeat-like bass, uneasy and curious, 70 BPM |
| `storm.ogg` | Дождь и гроза | 2–3 мин | Heavy rain and distant rolling thunder, wind against wooden shutters, very soft low strings underneath, moody, no sudden loud thunder cracks |
| `battle.ogg` | Бой | 1,5–2 мин | Epic fantasy combat music, driving taiko and orchestral drums, staccato strings, brass stabs, energetic but not overwhelming, steady intensity, 140 BPM |
| `boss.ogg` | Бой с главарём | 1,5–2 мин | Climactic dark fantasy boss battle, choir-like pads without words, heavy orchestral percussion, low brass, ominous and powerful, steady intensity, 150 BPM |

## Как проверить петлю

1. Открыть файл в Audacity, выделить последние 5 секунд, вырезать и вставить в начало. На стыке не должно быть щелчка или паузы.
2. Если щелчок есть, подрезать конец до пересечения нуля или сделать кроссфейд 50–100 мс между концом и началом: «Эффекты → Кроссфейд клипов».
3. Если генератор упрямо делает финал, отрезать последние 10–15 секунд и склеить с кроссфейдом.

После того как файлы лягут в `web/public/ambient/`, нужна пересборка установщика (`npm --prefix web run app:installer`): дорожки встраиваются в приложение.
