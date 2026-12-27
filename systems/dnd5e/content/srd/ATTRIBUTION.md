# Источники контента SRD

Тексты правил, заклинаний, бестиария и чудесных предметов — из **System Reference
Document 5.2.1** © Wizards of the Coast LLC, лицензия
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode).

Русский перевод — **OmnisGM Rules**, https://rules.omnisgm.com
(https://github.com/OmnisGM-App/OmnisGM-Rules), © 2026 Petr Radilov (OmnisGM),
лицензия CC BY 4.0.

Английские тексты заклинаний, чудесных предметов и существ — SRD 5.2.1 в Markdown
из того же репозитория (`src/dnd/srd-5.2/en`), CC BY 4.0. Английскую вику собирают
`tools/build_wiki_en.mjs` и `tools/srd_en.mjs`: убраны служебные метки, добавлены
ссылки между статьями. «Парирование» четырёх существ и блок драконьего духа
дописаны по русскому справочнику.

Импорт и приведение к формату RustForge — `tools/import_srd_ru.py`.
Официальный текст: https://www.dndbeyond.com/srd

Состав встроенного справочника сверен с [английским SRD 5.2.1](https://media.dndbeyond.com/compendium-images/srd/5.2/SRD_CC_v5.2.1.pdf).
Виды и предыстории взяты из Character Origins, классы и подклассы из Classes,
черты из Feats. Обычные предметы описаны в Equipment, книга заклинаний — в
описании волшебника. Заклинания, волшебные предметы и существа сверены с
разделами Spells, Magic Items, Monsters A–Z и Animals. При повторном импорте
перевода скрипт сверяет идентификаторы с текущим каталогом до записи файлов.

Иллюстрации Wizards of the Coast в SRD не входят и здесь не используются.
Картинки RustForge — собственные, сгенерированные для проекта или с лицензией CC0.

---

This work includes material from the System Reference Document 5.2.1 ("SRD
5.2.1") by Wizards of the Coast LLC, available at https://www.dndbeyond.com/srd.
The SRD 5.2.1 is licensed under the Creative Commons Attribution 4.0
International License, available at
https://creativecommons.org/licenses/by/4.0/legalcode.

Russian translation © 2026 Petr Radilov (OmnisGM), https://rules.omnisgm.com,
licensed under CC BY 4.0.

## Иллюстрации вики

32 оригинальные иллюстрации в `content/images/` созданы встроенным
ImageGen. Оформление обоих атласов задано промптом «Original
realistic painted medieval fantasy field guide, tactile oil and gouache
illustration on dark vellum, antique bronze, umber, olive and russet with
controlled accents, deep near-black backgrounds, consistent framing
legible as small round tabletop tokens. No text, letters, numbers,
watermarks, logos or franchise-specific designs.»

Идентификаторы статей и порядок ячеек двух атласов перечислены в
[`tools/pack_wiki_art.py`](../../tools/pack_wiki_art.py). Скрипт нарезает
атласы 4 × 4 и сохраняет отдельные WebP.

## Ремесло

Рецепты зелья лечения и немагического снаряжения основаны на разделах
«Equipment», «Tools» и «Crafting Nonmagical Items» SRD 5.2.1.
Цена сырья и длительность заданы в медных монетах и минутах работы.
[SRD 5.2.1, раздел Equipment](https://media.dndbeyond.com/compendium-images/srd/5.2/SRD_CC_v5.2.1.pdf#page=103)
