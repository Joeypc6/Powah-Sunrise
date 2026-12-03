"""The files make_fork_content.py doesn't write, written into ../assets and ../data after it (it starts both trees afresh).

- Worldgen (WorldGen / Features): the uraninite ores' and dry ice's configured features, and one placed feature per
  config chance (`powah:uraninite_ore/6` places 6 veins a chunk); `lib.rs` adds them by biome modifiers read from
  general_common.toml.
- The charged snowball as a content thrown type (ChargedSnowballEntity); `lib.rs` strikes the lightning.
- The binding cards' item definitions with the `powah:bound` condition (ItemModelProperties' `bound`).
- The W guide in Powah's other languages (`_<lang>/<page>.md`, GuideME's layout): each line that is one of Java's
  `wiki.powah.*` texts (the PowahBook manual) in English is that text in the language; other lines stay English.

Usage: python sunrise_extras.py   (idempotent)
"""

import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ID = "powah"


def write(rel, text):
    path = os.path.join(ROOT, *rel.split("/"))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def dump(rel, doc):
    write(rel, json.dumps(doc, indent=1, ensure_ascii=False) + "\n")


def worldgen():
    # Features: OreFeatureConfig(NATURAL_STONE, block, size).range(top).square().count(chance).
    feats = {
        "uraninite_ore_poor": ("powah:uraninite_ore_poor", 5, 64),
        "uraninite_ore": ("powah:uraninite_ore", 4, 32),
        "uraninite_ore_dense": ("powah:uraninite_ore_dense", 3, 16),
        "dry_ice": ("powah:dry_ice", 17, 64),
    }
    for name, (block, size, top) in feats.items():
        # 26.3's folder for configured features is worldgen/feature (26.2's configured_feature isn't read), and
        # its fields sit beside "type" (no "config" object): Sunrise's ore_feature.rs reads them there.
        dump(f"data/{ID}/worldgen/feature/{name}.json", {
            "type": "minecraft:ore",
            "size": size,
            "discard_chance_on_air_exposure": 0.0,
            "targets": [{
                "target": {"predicate_type": "minecraft:tag_match", "tag": "minecraft:stone_ore_replaceables"},
                "state": block,  # 26.3's vanilla ores write a plain id for a block with no properties
            }],
        })
        for n in range(1, 65):  # GeneralConfig's range for each chance
            dump(f"data/{ID}/worldgen/placed_feature/{name}/{n}.json", {
                "feature": f"{ID}:{name}",
                "placement": [
                    {"type": "minecraft:count", "count": n},
                    {"type": "minecraft:in_square"},
                    {"type": "minecraft:height_range", "height": {
                        "type": "minecraft:uniform",
                        "min_inclusive": {"absolute": 0},
                        "max_inclusive": {"absolute": top - 1},
                    }},
                    {"type": "minecraft:biome"},
                ],
            })


def dry_ice_biomes():
    # Java's dry ice biomes (taiga and hill biomes, and the snowy and icy ones), as one tag: a biome modifier's
    # holder set is a tag or a list of ids, never both.
    dump(f"data/{ID}/tags/worldgen/biome/dry_ice_biomes.json", {"values": [
        "#minecraft:is_taiga", "#minecraft:is_hill", "minecraft:snowy_plains", "minecraft:ice_spikes",
        "minecraft:snowy_slopes", "minecraft:frozen_river"]})
    old = os.path.join(ROOT, "data", ID, "worldgen", "configured_feature")
    if os.path.isdir(old):
        import shutil
        shutil.rmtree(old)


def curio_tag():
    # Not run: Sunrise packages refuse files in another mod's namespace (data/curios/ included), so this waits
    # for a Curios on Sunrise (sunrise#1033) that takes it. Powah's CurioTagsProvider: the batteries are curios (any curio slot), so a Curios port picks them up; the
    # tag is plain data and does nothing without one. 26.3's tag folder is tags/item (1.16's tags/items).
    dump("data/curios/tags/item/curio.json", {"replace": False, "values": [
        f"{ID}:battery_{t}" for t in ("starter", "basic", "hardened", "blazing", "niotic", "spirited", "nitro")]})


def snowball():
    dump(f"data/{ID}/sunrise/entity_type/charged_snowball.json",
         {"template": "minecraft:snowball", "item": f"{ID}:charged_snowball", "damage": 0.0})


def rarities():
    # PowahBookItem: Rarity.UNCOMMON. EnergyCellItem: the creative cell is EPIC and always glints.
    def edit(rel, change):
        path = os.path.join(ROOT, *rel.split("/"))
        doc = json.load(open(path, encoding="utf-8"))
        change(doc)
        dump(rel, doc)
    edit(f"data/{ID}/sunrise/item/book.json", lambda d: d.update({"rarity": "uncommon"}))
    edit(f"data/{ID}/sunrise/block/energy_cell_creative.json", lambda d: d.setdefault("components", {}).update(
        {"minecraft:rarity": "epic", "minecraft:enchantment_glint_override": True}))


def reactor_overlay():
    # ReactorItem's placement mark: a render pipeline samples atlas sprites only, so misc/reactor_ov goes in as a
    # block texture too (the blocks atlas takes in every textures/block/ file).
    src = os.path.join(ROOT, "assets", ID, "textures", "misc", "reactor_ov.png")
    dst = os.path.join(ROOT, "assets", ID, "textures", "block", "reactor_ov.png")
    with open(src, "rb") as f, open(dst, "wb") as g:
        g.write(f.read())


def binding_cards():
    for card in ("binding_card", "binding_card_dim"):
        dump(f"assets/{ID}/items/{card}.json", {"model": {
            "type": "minecraft:condition",
            "property": f"{ID}:bound",
            "on_true": {"type": "minecraft:model", "model": f"{ID}:item/{card}_bound"},
            "on_false": {"type": "minecraft:model", "model": f"{ID}:item/{card}"},
        }})


# Item models in Java's jar that no item uses (parents of the tiered models, the bound cards' looks, a stray
# copy): Itms/Blcks register none of them, so the port declares no item for them either.
MODEL_ONLY = ["solar_panel", "solar_panel_", "player_transmitter", "binding_card_bound", "binding_card_dim_bound"]


def reactor_items():
    """ReactorBlock.renderByItem draws the reactor item as Lollipop's 16-pixel cube in
    `model/tile/reactor_block_<tier>` (a 64x32 box texture, every face the same 16x16 tile). Java's item model is
    `builtin/entity`, which draws nothing here: a cube model on the side tile (pixels 16..32, 16..32) instead."""
    for tier in ("starter", "basic", "hardened", "blazing", "niotic", "spirited", "nitro"):
        tex = f"{ID}:block/tile/reactor_block_{tier}"
        face = {"uv": [4, 8, 8, 16], "texture": "#all"}
        dump(f"assets/{ID}/models/item/reactor_{tier}.json", {
            "parent": "minecraft:block/block",
            "textures": {"all": tex, "particle": tex},
            "elements": [{"from": [0, 0, 0], "to": [16, 16, 16],
                          "faces": {d: dict(face)
                                    for d in ("down", "up", "north", "south", "west", "east")}}],
        })


def model_only_items():
    for name in MODEL_ONLY:
        for rel in (f"data/{ID}/sunrise/item/{name}.json", f"assets/{ID}/items/{name}.json"):
            path = os.path.join(ROOT, *rel.split("/"))
            if os.path.exists(path):
                os.remove(path)
    rel = f"data/{ID}/sunrise/creative_tab/main.json"
    tab = json.load(open(os.path.join(ROOT, *rel.split("/")), encoding="utf-8"))
    tab["items"] = [i for i in tab["items"] if i.split(":", 1)[1] not in MODEL_ONLY]
    dump(rel, tab)


# The guide page of each item the upstream index leaves out, so every Powah item opens a page from JEI and its
# name links there (GuideME reads index.json's `items` as front matter `item_ids`).
ENERGIZED = ["crystal_blazing", "crystal_niotic", "crystal_spirited", "crystal_nitro", "steel_energized",
             "blazing_crystal_block", "niotic_crystal_block", "spirited_crystal_block", "nitro_crystal_block",
             "energized_steel_block"]
PARTS = ["capacitor_basic_tiny", "capacitor_basic", "capacitor_basic_large", "capacitor_hardened",
         "capacitor_blazing", "capacitor_niotic", "capacitor_spirited", "capacitor_nitro", "dielectric_paste",
         "dielectric_rod", "dielectric_rod_horizontal", "dielectric_casing", "ender_core", "photoelectric_pane",
         "thermoelectric_plate"]


def guide_items(index):
    pages = {"aerial_pearl": "player_aerial_pearl.md", "blank_card": "binding_card.md"}
    pages.update({i: "energizing.md" for i in ENERGIZED})
    pages.update({i: "materials.md" for i in PARTS})
    items = index.setdefault("items", {})
    for name in MODEL_ONLY:
        items.pop(f"{ID}:{name}", None)
    for name, page in pages.items():
        items.setdefault(f"{ID}:{name}", page)
    return index


ITEM_LINK = re.compile(r'<ItemLink id="([a-z0-9_:/]+)" />')
JAVA_LINK = re.compile(r"<([a-z0-9_]+:[a-z0-9_/]+)>")


def is_text(line):
    """A guide line a reader reads: not blank, not a tag (<RecipeFor>, <GameScene>) or front matter."""
    return bool(re.search(r"[A-Za-z]{3}", line)) and not line.startswith(("<", "---", "{")) \
        and not re.match(r"^[a-z_]+:( |$)", line)


def guide_translations():
    lang_dir = os.path.join(ROOT, "assets", ID, "lang")
    guide = os.path.join(ROOT, "assets", ID, "ae2guide")
    load = lambda lang: json.load(open(os.path.join(lang_dir, f"{lang}.json"), encoding="utf-8-sig"))
    en = load("en_us")
    # English text -> key, for the manual's texts and the item and block names (page titles).
    keys = {}
    for k, v in en.items():
        if k.startswith(("wiki.powah.", "item.powah.", "block.powah.")):
            keys.setdefault(v.strip(), k)
    patterns = [(k, re.compile("^" + re.escape(v.strip()).replace("%s", "(.+?)") + "$"))
                for v, k in keys.items() if "%s" in v]
    pages = sorted(f for f in os.listdir(guide) if f.endswith(".md"))
    titles = {}
    # English lines no Java text covers and some language's guide_lines file lacks: written to
    # tools/guide_lines/untranslated.json (English line -> its page), to translate into each <lang>.json.
    untranslated = {}
    texts = {page: open(os.path.join(guide, page), encoding="utf-8").read().split("\n") for page in pages}
    link = re.compile(r"^\[(.+)\]\(([a-z0-9_/]+\.md)\)$")
    for lang in sorted(f[:-5] for f in os.listdir(lang_dir) if f.endswith(".json") and f != "en_us.json"):
        tr = load(lang)
        extra_path = os.path.join(ROOT, "tools", "guide_lines", f"{lang}.json")
        extra = json.load(open(extra_path, encoding="utf-8")) if os.path.exists(extra_path) else {}

        def translate(java):
            """The line in `lang`, or None: Java's own text first (with %s values carried over), then the port's."""
            key, args = keys.get(java), []
            if not key:
                # A Java text with %s filled in (the energizing range): match it, carry the values over.
                for k, pattern in patterns:
                    m = pattern.match(java)
                    if m:
                        key, args = k, list(m.groups())
                        break
            if key and tr.get(key) and tr[key] != en[key]:
                text = tr[key]
                for i, a in enumerate(args, 1):
                    text = text.replace(f"%{i}$s", a)
                for a in args:
                    text = text.replace("%s", a, 1)
                return text
            # The port's own lines (Sunrise, the other mods), from tools/guide_lines/<lang>.json.
            return extra.get(java) or None

        # Each page's title in `lang`: a link's label is its target page's title, as in English.
        lang_titles = {}
        for page, lines in texts.items():
            heading = next((l[2:].strip() for l in lines if l.startswith("# ")), None)
            t = heading and translate(ITEM_LINK.sub(r"<\1>", heading))
            if t:
                lang_titles[page] = t
        done = 0
        for page in pages:
            out, changed = [], False
            for line in texts[page]:
                head, body = re.match(r"^(#+ |- |)(.*)$", line).groups()
                java = ITEM_LINK.sub(r"<\1>", body).strip()
                m = link.match(java)
                text = translate(java)
                if text is None and m and m.group(2) in lang_titles:
                    text = f"[{lang_titles[m.group(2)]}]({m.group(2)})"
                if text is not None:
                    body = JAVA_LINK.sub(r'<ItemLink id="\1" />', text)
                    changed = True
                elif is_text(java):
                    untranslated.setdefault(java, page)
                out.append(head + body)
            if changed:
                write(f"assets/{ID}/ae2guide/_{lang}/{page}", "\n".join(out))
                done += 1
                if page in lang_titles:
                    titles.setdefault(f"titles_{lang}", {})[page] = lang_titles[page]
        # GuideME picks a page's language by the `guideme.lang_code` text of the game's language, and ships it for
        # en_us, es_es and de_de only; lang keys are shared by every mod, so Powah's own files carry it for theirs.
        tr["guideme.lang_code"] = lang
        dump(f"assets/{ID}/lang/{lang}.json", tr)
        print(f"guide _{lang}: {done} of {len(pages)} pages")
    dump("tools/guide_lines/untranslated.json", untranslated)
    index_path = os.path.join(guide, "index.json")
    index = json.load(open(index_path, encoding="utf-8"))
    index = {k: v for k, v in index.items() if not k.startswith("titles_")}
    index.update(titles)
    guide_items(index)
    write(f"assets/{ID}/ae2guide/index.json", json.dumps(index, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    worldgen()
    dry_ice_biomes()
    snowball()
    binding_cards()
    model_only_items()
    reactor_items()
    reactor_overlay()
    rarities()
    guide_translations()
