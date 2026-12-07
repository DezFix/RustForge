"""Галерея портретов в духе старых RPG: бюст на тёмном фоне, свет сбоку.

Генерирует web/public/portraits/<id>.svg и systems/dnd5e/content/portraits.json.
"""
import json, os, sys

ROOT = sys.argv[1]
OUT = os.path.join(ROOT, "web", "public", "portraits")
os.makedirs(OUT, exist_ok=True)

SKIN = {
    "fair": ("#f0c9a4", "#b98763"), "tan": ("#d6a077", "#8f5c3c"), "dark": ("#8a5a3c", "#4e2e1c"),
    "olive": ("#c8a07a", "#7e5a3a"), "pale": ("#e8d6c8", "#a8907c"), "orc": ("#7f9a5a", "#4a5e30"),
    "grey": ("#a3a3a0", "#5e5f60"), "tiefling": ("#b0544a", "#6a2a24"), "drow": ("#4e4a66", "#28243a"),
    "dragon-red": ("#b3442e", "#5e1e12"), "dragon-bronze": ("#a8772e", "#5a3a12"),
    "dragon-blue": ("#3e6aa8", "#1e3458"),
}

def grad(id, stops, x1=0, y1=0, x2=1, y2=1):
    s = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
    return f'<linearGradient id="{id}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{s}</linearGradient>'

def radial(id, stops, cx=.5, cy=.5, r=.6):
    s = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
    return f'<radialGradient id="{id}" cx="{cx}" cy="{cy}" r="{r}">{s}</radialGradient>'

def portrait(p):
    light, shade = SKIN[p["skin"]]
    hair = p.get("hair_color", "#3a2414")
    cloth = p.get("cloth", "#5a2a20")
    glow = p.get("glow", "#c99a45")
    defs = [
        radial("bg", [(0, glow + "66"), (.55, "#1a120c"), (1, "#070504")], .35, .3, .9),
        grad("skin", [(0, light), (.55, light), (1, shade)], 0, 0, 1, .3),
        grad("cloth", [(0, cloth), (1, "#0e0906")], 0, 0, .3, 1),
        grad("metal", [(0, "#e6d3a6"), (.4, "#9a8456"), (1, "#3a2e1e")], 0, 0, 1, 1),
        grad("steel", [(0, "#e2e6ea"), (.45, "#8a949e"), (1, "#2a3038")], 0, 0, 1, 1),
        grad("hair", [(0, hair), (1, "#0a0604")], 0, 0, 1, 1),
        radial("rim", [(.7, "#00000000"), (1, "#000000cc")], .5, .5, .75),
    ]
    g = []
    a = g.append
    a('<rect width="200" height="200" fill="url(#bg)"/>')

    # --- волосы сзади ---
    hs = p.get("hair")
    if hs in ("long", "braid"):
        a(f'<path d="M62 86 C58 140 52 170 60 196 L140 196 C148 170 142 140 138 86 C130 50 70 50 62 86z" fill="url(#hair)"/>')
    if hs == "bun":
        a('<circle cx="100" cy="44" r="15" fill="url(#hair)"/>')

    # --- плечи и одежда ---
    body = p.get("body", "tunic")
    a('<path d="M14 200 C18 168 40 150 72 144 L128 144 C160 150 182 168 186 200z" fill="url(#cloth)"/>')
    if body == "armor":
        a('<path d="M22 200 C24 172 44 154 76 148 L124 148 C156 154 176 172 178 200z" fill="url(#steel)" opacity=".92"/>')
        a('<ellipse cx="46" cy="166" rx="30" ry="20" fill="url(#steel)" stroke="#1a1e24" stroke-width="2"/>')
        a('<ellipse cx="154" cy="166" rx="30" ry="20" fill="url(#steel)" stroke="#1a1e24" stroke-width="2"/>')
        a('<path d="M84 150 L100 170 L116 150" fill="none" stroke="#1a1e24" stroke-width="2"/>')
    elif body == "gold-armor":
        a('<path d="M22 200 C24 172 44 154 76 148 L124 148 C156 154 176 172 178 200z" fill="url(#metal)"/>')
        a('<ellipse cx="46" cy="166" rx="30" ry="20" fill="url(#metal)" stroke="#2a1e10" stroke-width="2"/>')
        a('<ellipse cx="154" cy="166" rx="30" ry="20" fill="url(#metal)" stroke="#2a1e10" stroke-width="2"/>')
        a('<circle cx="100" cy="174" r="7" fill="#f4e6b8"/><path d="M100 160 v28 M86 174 h28 M90 164 l20 20 M110 164 l-20 20" stroke="#f4e6b8" stroke-width="2"/>')
    elif body == "leather":
        a('<path d="M30 200 C34 176 52 158 78 150 L122 150 C148 158 166 176 170 200z" fill="#4a3220"/>')
        a('<path d="M60 160 L140 196" stroke="#2a1a10" stroke-width="7"/>')
        a('<path d="M60 160 L140 196" stroke="#8a6a3a" stroke-width="2" stroke-dasharray="3 5"/>')
    elif body == "robe":
        a('<path d="M80 144 L100 182 L120 144" fill="#1a0f0a"/>')
        a('<path d="M76 144 L100 186 L124 144" fill="none" stroke="url(#metal)" stroke-width="3"/>')
    elif body == "fur":
        a('<path d="M18 186 C30 160 50 150 70 146 C80 154 90 148 100 152 C110 148 120 154 130 146 C150 150 170 160 182 186 C160 178 140 184 120 178 C100 186 80 178 60 184 C42 180 30 184 18 186z" fill="#7a6248"/>')
    elif body == "cloak":
        a('<path d="M10 200 C14 160 44 136 76 132 L100 170 L124 132 C156 136 186 160 190 200z" fill="url(#cloth)"/>')
        a('<circle cx="100" cy="168" r="6" fill="url(#metal)"/>')

    # --- шея ---
    a('<path d="M86 118 L86 150 C92 156 108 156 114 150 L114 118z" fill="url(#skin)"/>')
    a('<path d="M86 132 C94 140 106 140 114 132 L114 120 L86 120z" fill="#000" opacity=".22"/>')

    dragon = p["skin"].startswith("dragon")
    # --- уши ---
    ears = p.get("ears", "round")
    if ears == "pointed":
        a('<path d="M72 86 L46 62 L70 102z" fill="url(#skin)"/><path d="M128 86 L154 62 L130 102z" fill="url(#skin)"/>')
    elif ears == "long":
        a('<path d="M72 88 L36 70 L70 104z" fill="url(#skin)"/><path d="M128 88 L164 70 L130 104z" fill="url(#skin)"/>')
    elif ears == "round" and not dragon:
        a('<ellipse cx="70" cy="94" rx="6" ry="10" fill="url(#skin)"/><ellipse cx="130" cy="94" rx="6" ry="10" fill="url(#skin)"/>')

    # --- голова ---
    if dragon:
        a('<path d="M70 70 C70 44 130 44 130 70 L134 104 C134 122 122 136 100 142 C78 136 66 122 66 104z" fill="url(#skin)"/>')
        a('<path d="M80 118 C88 132 112 132 120 118 L118 140 C110 148 90 148 82 140z" fill="url(#skin)"/>')
        a('<path d="M74 60 L56 30 L82 52z M126 60 L144 30 L118 52z" fill="#e8dcc0" stroke="#5a4a30" stroke-width="1.5"/>')
        a('<path d="M70 74 L54 66 L68 86z M130 74 L146 66 L132 86z" fill="url(#skin)" opacity=".85"/>')
        for i in range(5):
            a(f'<path d="M{82+i*9} {66+(i%2)*4} q4 -5 8 0" fill="none" stroke="#000" stroke-opacity=".25" stroke-width="1.5"/>')
        a('<ellipse cx="86" cy="92" rx="7" ry="4" fill="#ffcf4a"/><ellipse cx="114" cy="92" rx="7" ry="4" fill="#ffcf4a"/>')
        a('<ellipse cx="86" cy="92" rx="1.8" ry="4" fill="#1a0a04"/><ellipse cx="114" cy="92" rx="1.8" ry="4" fill="#1a0a04"/>')
        a('<path d="M78 84 L94 88 M122 84 L106 88" stroke="#1a0a04" stroke-width="3"/>')
        a('<circle cx="94" cy="122" r="2" fill="#1a0a04"/><circle cx="106" cy="122" r="2" fill="#1a0a04"/>')
        a('<path d="M84 136 C94 140 106 140 116 136" stroke="#1a0a04" stroke-width="2" fill="none"/>')
    else:
        jaw = p.get("jaw", 0)
        a(f'<path d="M70 82 C70 52 130 52 130 82 C130 {108+jaw} {122+jaw//2} {128+jaw} 100 {132+jaw} C{78-jaw//2} {128+jaw} 70 {108+jaw} 70 82z" fill="url(#skin)"/>')
        # глаза
        eye = p.get("eye", "#3a5a6a")
        a('<path d="M80 92 C84 88 92 88 96 92 C92 95 84 95 80 92z" fill="#f4ece0"/>')
        a('<path d="M104 92 C108 88 116 88 120 92 C116 95 108 95 104 92z" fill="#f4ece0"/>')
        a(f'<circle cx="88" cy="92" r="3" fill="{eye}"/><circle cx="112" cy="92" r="3" fill="{eye}"/>')
        a('<circle cx="88" cy="92" r="1.3" fill="#0a0604"/><circle cx="112" cy="92" r="1.3" fill="#0a0604"/>')
        if p.get("glow_eyes"):
            a(f'<circle cx="88" cy="92" r="4" fill="{p["glow_eyes"]}" opacity=".85"/><circle cx="112" cy="92" r="4" fill="{p["glow_eyes"]}" opacity=".85"/>')
        brow = p.get("brow", hair)
        tilt = p.get("brow_tilt", 0)
        a(f'<path d="M78 {84+tilt} Q88 {80} 97 {85-tilt}" stroke="{brow}" stroke-width="3" fill="none" stroke-linecap="round"/>')
        a(f'<path d="M122 {84+tilt} Q112 {80} 103 {85-tilt}" stroke="{brow}" stroke-width="3" fill="none" stroke-linecap="round"/>')
        # нос, рот
        a(f'<path d="M100 94 L96 110 Q100 113 104 110" fill="none" stroke="{shade}" stroke-width="2" stroke-linecap="round"/>')
        mouth = p.get("mouth", "calm")
        if mouth == "smile":
            a('<path d="M90 119 Q100 126 110 119" stroke="#6a2a20" stroke-width="2.5" fill="none" stroke-linecap="round"/>')
        elif mouth == "stern":
            a('<path d="M90 121 L110 120" stroke="#5a2a1c" stroke-width="2.5" stroke-linecap="round"/>')
        else:
            a('<path d="M91 120 Q100 123 109 120" stroke="#7a3a2a" stroke-width="2.5" fill="none" stroke-linecap="round"/>')
        if p.get("tusks"):
            a('<path d="M89 122 L86 110 L93 121z M111 122 L114 110 L107 121z" fill="#efe6cc" stroke="#6a5a40" stroke-width="1"/>')
        # тень щеки справа
        a(f'<path d="M118 84 C128 100 124 120 104 130 C120 124 130 108 130 84z" fill="#000" opacity=".18"/>')
        if p.get("scar"):
            a('<path d="M112 80 L120 104" stroke="#8a3a2a" stroke-width="2.5" stroke-linecap="round"/>')
        if p.get("paint"):
            a(f'<path d="M76 98 L96 100 M104 100 L124 98" stroke="{p["paint"]}" stroke-width="4" stroke-linecap="round" opacity=".85"/>')
        if p.get("marks"):
            a('<path d="M74 72 l8 8 m4 -10 l2 10 M126 72 l-8 8 m-4 -10 l-2 10 M80 110 l6 2 M120 110 l-6 2" stroke="#3a3c3e" stroke-width="2.5" stroke-linecap="round"/>')

    # --- борода ---
    beard = p.get("beard")
    if beard == "short":
        a(f'<path d="M72 104 C76 128 90 140 100 140 C110 140 124 128 128 104 C122 120 112 126 100 126 C88 126 78 120 72 104z" fill="url(#hair)"/>')
    elif beard == "long":
        a(f'<path d="M70 100 C70 140 86 176 100 182 C114 176 130 140 130 100 C122 122 112 128 100 128 C88 128 78 122 70 100z" fill="url(#hair)"/>')
        a('<path d="M90 120 Q100 116 110 120" stroke="url(#hair)" stroke-width="5" fill="none"/>')
    elif beard == "braided":
        a(f'<path d="M70 100 C72 132 88 150 100 152 C112 150 128 132 130 100 C122 122 112 128 100 128 C88 128 78 122 70 100z" fill="url(#hair)"/>')
        a('<path d="M100 150 L100 180" stroke="url(#hair)" stroke-width="10" stroke-linecap="round"/><circle cx="100" cy="168" r="5" fill="url(#metal)"/>')
    if p.get("mustache"):
        a('<path d="M84 116 C92 110 98 112 100 114 C102 112 108 110 116 116 C108 116 104 118 100 118 C96 118 92 116 84 116z" fill="url(#hair)"/>')

    # --- волосы спереди ---
    if hs in ("short", "long", "braid", "bun"):
        a('<path d="M68 86 C64 54 86 42 102 44 C124 44 138 60 132 88 C128 70 118 62 102 66 C90 60 76 68 68 86z" fill="url(#hair)"/>')
    if hs == "braid":
        a('<path d="M134 90 C142 120 140 150 146 180" stroke="url(#hair)" stroke-width="9" fill="none" stroke-linecap="round"/>')
    if hs == "wild":
        a('<path d="M62 92 C52 60 70 34 100 36 C132 34 150 60 138 92 C134 70 126 72 120 60 C112 68 104 58 96 64 C88 56 82 70 74 66 C70 76 66 80 62 92z" fill="url(#hair)"/>')
    if hs == "topknot":
        a('<path d="M74 70 C80 54 120 54 126 70 C116 62 84 62 74 70z" fill="url(#hair)"/><circle cx="100" cy="46" r="9" fill="url(#hair)"/>')

    # --- головной убор ---
    hat = p.get("hat")
    if hat == "helmet":
        a('<path d="M64 92 C60 50 82 38 100 38 C118 38 140 50 136 92 L128 90 C128 68 116 58 100 58 C84 58 72 68 72 90z" fill="url(#steel)" stroke="#1a1e24" stroke-width="2"/>')
        a('<path d="M96 58 L104 58 L103 104 L97 104z" fill="url(#steel)" stroke="#1a1e24" stroke-width="1.5"/>')
        a('<path d="M66 70 C80 64 120 64 134 70" stroke="url(#metal)" stroke-width="4" fill="none"/>')
    elif hat == "horned-helmet":
        a('<path d="M64 92 C60 50 82 38 100 38 C118 38 140 50 136 92 L128 90 C128 68 116 58 100 58 C84 58 72 68 72 90z" fill="url(#steel)" stroke="#1a1e24" stroke-width="2"/>')
        a('<path d="M66 66 C46 60 36 40 40 22 C48 40 58 48 72 54z M134 66 C154 60 164 40 160 22 C152 40 142 48 128 54z" fill="#e8dcc0" stroke="#5a4a30" stroke-width="1.5"/>')
    elif hat == "hood":
        a(f'<path d="M56 140 C44 90 56 40 100 34 C144 40 156 90 144 140 C136 110 132 80 126 70 C118 58 82 58 74 70 C68 80 64 110 56 140z" fill="url(#cloth)"/>')
        a('<path d="M74 70 C82 58 118 58 126 70" stroke="#000" stroke-opacity=".4" stroke-width="3" fill="none"/>')
    elif hat == "wizard":
        a(f'<path d="M50 74 C70 64 130 64 150 74 C140 80 60 80 50 74z" fill="url(#cloth)"/>')
        a(f'<path d="M68 70 C80 40 98 20 128 6 C116 24 118 46 132 70z" fill="url(#cloth)"/>')
        a('<path d="M70 70 C90 64 110 64 130 70" stroke="url(#metal)" stroke-width="4" fill="none"/>')
        a('<path d="M96 46 l3 6 6 1 -5 4 1 6 -5 -3 -5 3 1 -6 -5 -4 6 -1z" fill="url(#metal)"/>')
    elif hat == "circlet":
        a('<path d="M70 74 C84 68 116 68 130 74" stroke="url(#metal)" stroke-width="3.5" fill="none"/>')
        a(f'<path d="M100 66 l5 6 -5 6 -5 -6z" fill="{p.get("gem", "#3aa6a6")}" stroke="#2a1e10"/>')
    elif hat == "horns":
        a('<path d="M76 66 C62 50 64 26 82 18 C74 34 78 46 88 58z M124 66 C138 50 136 26 118 18 C126 34 122 46 112 58z" fill="#3a2a2a" stroke="#120a0a" stroke-width="1.5"/>')
    elif hat == "bandana":
        a(f'<path d="M68 80 C66 60 84 50 100 50 C118 50 134 60 132 80 C120 72 80 72 68 80z" fill="{p.get("band", "#7a2a1f")}"/>')
        a(f'<path d="M130 76 L148 90 L140 96z" fill="{p.get("band", "#7a2a1f")}"/>')
    elif hat == "mask":
        a('<path d="M74 86 C84 80 116 80 126 86 L124 98 C114 102 108 98 100 98 C92 98 86 102 76 98z" fill="#1a1410"/>')
        a('<ellipse cx="88" cy="91" rx="5" ry="3" fill="#f4ece0"/><ellipse cx="112" cy="91" rx="5" ry="3" fill="#f4ece0"/>')
        a('<circle cx="88" cy="91" r="2" fill="#2a1a10"/><circle cx="112" cy="91" r="2" fill="#2a1a10"/>')
    elif hat == "goggles":
        a('<path d="M68 76 C84 70 116 70 132 76" stroke="#4a3220" stroke-width="6" fill="none"/>')
        a('<circle cx="86" cy="74" r="9" fill="url(#metal)"/><circle cx="114" cy="74" r="9" fill="url(#metal)"/>')
        a('<circle cx="86" cy="74" r="5.5" fill="#3aa6a6" opacity=".85"/><circle cx="114" cy="74" r="5.5" fill="#3aa6a6" opacity=".85"/>')
    elif hat == "leaves":
        a('<path d="M66 78 C80 64 120 64 134 78" stroke="#3a5a2a" stroke-width="5" fill="none"/>')
        for x, y, r in [(72, 72, -30), (86, 64, -10), (100, 61, 0), (114, 64, 10), (128, 72, 30)]:
            a(f'<ellipse cx="{x}" cy="{y}" rx="4" ry="9" fill="#5a8a3a" transform="rotate({r} {x} {y})"/>')

    if p.get("sigil"):
        a(f'<circle cx="100" cy="176" r="11" fill="#1a120c" stroke="url(#metal)" stroke-width="2.5"/>')
        a(f'<path d="{p["sigil"]}" transform="translate(91 167) scale(.75)" fill="none" stroke="#e6d3a6" stroke-width="2"/>')

    # мягкий боковой свет и рамка-виньетка
    a(f'<rect width="200" height="200" fill="{glow}" opacity=".06"/>')
    a('<rect width="200" height="200" fill="url(#rim)"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><defs>{"".join(defs)}</defs>{"".join(g)}</svg>\n'

SUN = "M12 4v16M4 12h16M6.5 6.5l11 11M17.5 6.5l-11 11"
STAR = "M12 3l2.6 6 6.4.6-4.8 4.3 1.4 6.3L12 17l-5.6 3.2 1.4-6.3L3 9.6l6.4-.6z"
LEAF = "M5 19C5 9 12 4 20 4c0 9-6 15-15 15zM5 19l9-9"

P = [
    dict(id="elf-archer", name="Эльфийка-лучница", skin="fair", ears="long", hair="braid", hair_color="#c9a24a", body="leather", cloth="#2f5a34", glow="#7fbf6a", eye="#3a7a4a", mouth="calm"),
    dict(id="dwarf-warrior", name="Дварф-воин", skin="tan", ears="round", beard="braided", mustache=True, hair_color="#8a3a1a", body="armor", hat="helmet", glow="#c97a3a", jaw=6, mouth="stern"),
    dict(id="human-knight", name="Рыцарь", skin="fair", hair="short", hair_color="#5a3a1c", body="armor", cloth="#2c4f8a", glow="#8fb7ef", jaw=4, mouth="stern", scar=True),
    dict(id="old-wizard", name="Старый маг", skin="pale", hair="long", hair_color="#d8d4cc", beard="long", mustache=True, body="robe", cloth="#2c3a7a", hat="wizard", glow="#6a8aef", brow="#e8e4dc", eye="#4a6aaa"),
    dict(id="tiefling-warlock", name="Тифлинг-колдун", skin="tiefling", ears="pointed", hair="long", hair_color="#1a1020", hat="horns", body="cloak", cloth="#3a1a3a", glow="#c94a6a", glow_eyes="#ffcf4a", mouth="smile"),
    dict(id="halfling-rogue", name="Полурослик-плут", skin="olive", ears="round", hair="wild", hair_color="#5a3414", body="leather", glow="#c99a45", mouth="smile", eye="#5a3a1a"),
    dict(id="orc-barbarian", name="Орк-варвар", skin="orc", ears="pointed", hair="topknot", hair_color="#141010", body="fur", tusks=True, paint="#8e1f17", glow="#c95a3a", jaw=10, mouth="stern", brow_tilt=3),
    dict(id="dragonborn-red", name="Красный драконорождённый", skin="dragon-red", body="armor", cloth="#5a1a10", glow="#ff7a3a"),
    dict(id="gnome-tinker", name="Гном-изобретатель", skin="fair", ears="pointed", hair="wild", hair_color="#c9c9c9", hat="goggles", mustache=True, body="leather", glow="#3aa6a6", mouth="smile", eye="#3a6a8a"),
    dict(id="goliath", name="Голиаф", skin="grey", ears="round", marks=True, body="fur", glow="#8ab0c9", jaw=12, mouth="stern", brow="#3a3c3e"),
    dict(id="priestess", name="Жрица", skin="tan", hair="long", hair_color="#2a1a10", hat="circlet", gem="#e6d3a6", body="robe", cloth="#e8e0cc", glow="#ffe8a0", sigil=SUN, eye="#5a3a1a", mouth="calm"),
    dict(id="druid", name="Друид", skin="olive", hair="long", hair_color="#4a3a1a", beard="short", hat="leaves", body="cloak", cloth="#3a5a2a", glow="#7fbf6a", sigil=LEAF),
    dict(id="bard", name="Бард", skin="fair", hair="short", hair_color="#b8682a", mustache=True, body="tunic", cloth="#7a2a5a", glow="#e07ab0", mouth="smile", eye="#3a6a3a"),
    dict(id="monk", name="Монах", skin="tan", ears="round", hair="none", body="robe", cloth="#c97a2a", glow="#ffb24a", mouth="calm", eye="#2a1a10", brow="#1a1008"),
    dict(id="hooded-ranger", name="Следопыт в капюшоне", skin="fair", hair="short", beard="short", hair_color="#3a2a1a", hat="hood", body="cloak", cloth="#2f4a2a", glow="#9ab06a", scar=True, mouth="stern"),
    dict(id="sorceress", name="Чародейка", skin="pale", hair="long", hair_color="#e8e0f0", body="robe", cloth="#4a2a7a", glow="#b07aef", glow_eyes="#c9a0ff", mouth="calm"),
    dict(id="paladin", name="Паладин", skin="dark", hair="short", hair_color="#141010", beard="short", body="gold-armor", cloth="#c9a23a", glow="#ffd27a", jaw=4, mouth="stern", eye="#2a1a10"),
    dict(id="masked-rogue", name="Плут в маске", skin="olive", hair="short", hair_color="#141010", hat="mask", body="cloak", cloth="#1a1a24", glow="#5a6a8a", mouth="smile"),
    dict(id="drow", name="Дроу", skin="drow", ears="long", hair="long", hair_color="#f0f0f4", body="leather", cloth="#2a2040", glow="#9a5fc9", eye="#c93a3a", mouth="calm", brow="#f0f0f4"),
    dict(id="shield-maiden", name="Воительница", skin="fair", hair="braid", hair_color="#e0b860", body="armor", cloth="#7a2a1f", glow="#c95a4a", paint="#2c4f8a", mouth="stern", eye="#3a6a8a"),
    dict(id="dwarf-priest", name="Дварф-жрец", skin="fair", ears="round", hair="none", beard="long", mustache=True, hair_color="#c9c9c9", body="gold-armor", glow="#ffe8a0", sigil=SUN, jaw=6),
    dict(id="young-mage", name="Юная волшебница", skin="fair", hair="bun", hair_color="#3a1a10", body="robe", cloth="#2a4a7a", glow="#6aa6ef", sigil=STAR, mouth="smile", eye="#3a6a3a"),
    dict(id="elf-noble", name="Эльф-аристократ", skin="pale", ears="long", hair="long", hair_color="#1a1a1a", hat="circlet", gem="#3a8a5a", body="cloak", cloth="#1a3a3a", glow="#5ab09a", mouth="calm", eye="#3a7a6a"),
    dict(id="dragonborn-bronze", name="Бронзовый драконорождённый", skin="dragon-bronze", body="robe", cloth="#3a2a10", glow="#ffcf6a"),
    dict(id="dragonborn-blue", name="Синий драконорождённый", skin="dragon-blue", body="leather", glow="#6ab0ff"),
    dict(id="half-orc-ranger", name="Орчиха-охотница", skin="orc", ears="pointed", hair="braid", hair_color="#1a1410", tusks=True, body="leather", cloth="#4a3a1a", glow="#9ab06a", mouth="calm"),
    dict(id="tiefling-bard", name="Тифлинг-бард", skin="tiefling", ears="pointed", hair="short", hair_color="#2a1040", hat="horns", body="tunic", cloth="#2a6a6a", glow="#3ac9c9", glow_eyes="#ffcf4a", mouth="smile"),
    dict(id="sellsword", name="Наёмник", skin="dark", hair="none", beard="short", hair_color="#141010", body="leather", cloth="#3a2a1a", glow="#c99a45", scar=True, jaw=8, mouth="stern", eye="#2a1a10", hat="bandana", band="#8e1f17"),
]

for p in P:
    with open(os.path.join(OUT, p["id"] + ".svg"), "w", encoding="utf-8") as f:
        f.write(portrait(p))
with open(os.path.join(ROOT, "systems", "dnd5e", "content", "portraits.json"), "w", encoding="utf-8") as f:
    json.dump([{"id": p["id"], "name": p["name"]} for p in P], f, ensure_ascii=False, indent=1)
    f.write("\n")
print(len(P), "portraits")
