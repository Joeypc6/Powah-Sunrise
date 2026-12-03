"""Writes Powah's assets/ and data/ for the fork build (powah-fork/), and src/guide_pages.rs.

It reuses powah-horizon/tools/make_content.py (the upstream content mod, which reads the Powah jar and Lollipop's
source zip) and changes what the fork reads differently:

- no `horizon-mod.toml` inside (the fork mod's own manifest is the only one) and no `.cache`;
- the machines: an iron block template with `occludes: false` (Properties.metalNoSolid) instead of the beacon, whose
  light and beam a machine must not have; their block entity types are declared in code (`lib.rs`);
- the cables: no chorus_plant template (whose `connects_to` joins only listed blocks): six boolean properties of their
  own, set by the mod from the fork's ENERGY capability of each neighbour (CableBlock.canConnectEnergy), and the
  same shapes table;
- the W guide's pages under assets/ for the shared GuideME mod (GuideME reads `<IfMods>` and the index's `requires`), and the JEI categories as
  the shared JEI mod's files (assets/powah/jei/), with their lines in each language Powah ships.

Usage: python make_fork_content.py [jar]   (writes ../assets and ../data)
"""

import json
import os
import shutil
import sys
import tempfile
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
UPSTREAM_TOOLS = os.path.join(ROOT, "..", "powah-horizon", "tools")
sys.path.insert(0, UPSTREAM_TOOLS)
import make_content  # noqa: E402

JAR = os.path.join(ROOT, "..", "Powah-1.16.5-2.3.16.jar")
ID = make_content.ID
SIDES = ["down", "east", "north", "south", "up", "west"]

HINTS = {  # the languages Powah ships (the values are no longer used)
    "en_us": ("Press W for the guide", "W or Esc closes", "Recipe"),
    "fr_fr": ("Appuyez sur W pour le guide", "W ou Échap pour fermer", "Recette"),
    "pt_br": ("Pressione W para o guia", "W ou Esc fecha", "Receita"),
    "ru_ru": ("Нажмите W, чтобы открыть руководство", "W или Esc — закрыть", "Рецепт"),
    "zh_cn": ("按 W 打开指南", "按 W 或 Esc 关闭", "配方"),
    "zh_tw": ("按 W 開啟指南", "按 W 或 Esc 關閉", "配方"),
}


def fork_block(name, decl):
    if decl.get("template") == "minecraft:beacon":
        decl["template"] = "minecraft:iron_block"
        decl["properties"]["occludes"] = False
    if decl.get("template") == "minecraft:chorus_plant":
        decl["template"] = "minecraft:iron_block"
        decl.pop("connects_to", None)
        decl["properties"]["occludes"] = False
        decl["state_properties"] = {s: {"type": "boolean"} for s in SIDES}
        decl["default_state"] = {s: "false" for s in SIDES}
    shapes = decl.get("shapes")
    if isinstance(shapes, dict) and "property" in shapes:
        # The fork's shape table names its properties as a list.
        shapes["properties"] = [shapes.pop("property")]
    return decl


def main(jar):
    with tempfile.TemporaryDirectory() as tmp:
        out = os.path.join(tmp, "content.hmod")
        cwd = os.getcwd()
        os.chdir(UPSTREAM_TOOLS)  # make_content imports powah_guide and guide_index from beside it
        try:
            make_content.main(jar, out)
        finally:
            os.chdir(cwd)
        files = {}
        with zipfile.ZipFile(out) as z:
            for name in z.namelist():
                files[name] = z.read(name)
    files.pop("horizon-mod.toml", None)
    for name in [n for n in files if n.startswith(".cache")]:
        files.pop(name)
    files.pop(f"data/{ID}/tags/block/energy_cable_connects.json", None)
    for name in list(files):
        if name.startswith(f"data/{ID}/horizon/block/"):
            block = name.rsplit("/", 1)[1][:-5]
            decl = fork_block(block, json.loads(files[name]))
            files[name] = json.dumps(decl, indent=1).encode()
    # The W guide is the shared GuideME mod's: its pages go to assets (a client reads no data files).
    for name in [n for n in files if n.startswith(f"data/{ID}/ae2guide/")]:
        data = files.pop(name)
        files[name.replace(f"data/{ID}/ae2guide/", f"assets/{ID}/ae2guide/")] = data
    files[f"assets/{ID}/ae2guide/guide.json"] = json.dumps(
        {"title": f"{ID}.guide.title", "start": "powah.md", "recipe_types": [f"{ID}:energizing"]}, indent=1).encode()
    # Live recipe boxes on the item pages (../../tools/guide_recipes.py) and how guide-fork draws the mod's own types.
    sys.path.insert(0, os.path.join(ROOT, "..", "tools"))
    import guide_recipes
    g = f"assets/{ID}/ae2guide/guide.json"
    files[g] = guide_recipes.merge_types(files[g], guide_recipes.add(files, ID))
    guide = json.loads(files[g])
    guide["recipe_layouts"] = {"powah:energizing": {"machine": "powah:energizing_orb", "inputs": ["ingredients"], "outputs": ["result"]}}
    files[g] = json.dumps(guide, indent=1).encode()
    files.update(jei_files())
    # OrbModel's texture again as a block sprite: the orb glow's render pipeline samples atlas sprites only
    # (src/render.rs), and the blocks atlas takes in every textures/block/ file.
    files[f"assets/{ID}/textures/block/energy_charge.png"] = files[f"assets/{ID}/textures/model/tile/energy_charge.png"]
    # Lollipop's Properties.metal/rock: setRequiresTool on Material.IRON / ROCK, a pickaxe's blocks in 1.16. 26.3
    # needs the tag for the tool to count, or a block that requires one drops nothing.
    blocks = sorted(n.rsplit("/", 1)[1][:-5] for n in files if n.startswith(f"data/{ID}/horizon/block/"))
    files["data/minecraft/tags/block/mineable/pickaxe.json"] = json.dumps(
        {"replace": False, "values": [f"{ID}:{b}" for b in blocks]}, indent=1).encode()
    for lang in HINTS:
        key = f"assets/{ID}/lang/{lang}.json"
        if key not in files:
            continue
        doc = json.loads(files[key].decode("utf-8-sig"))
        doc[f"{ID}.guide.title"] = "Powah"
        doc.update(JEI_LANG.get(lang, {}))
        files[key] = json.dumps(doc, ensure_ascii=False, indent=1).encode()
    for tree in ("assets", "data"):
        shutil.rmtree(os.path.join(ROOT, tree), ignore_errors=True)
    for name, data in files.items():
        # Sunrise reads a content mod's blocks, items, menus and tabs from data/<id>/sunrise/ (Horizon's was horizon/).
        name = name.replace(f"data/{ID}/horizon/", f"data/{ID}/sunrise/", 1)
        path = os.path.join(ROOT, *name.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
    print(len(files), "files written under", ROOT)


TIER_IDS = ["starter", "basic", "hardened", "blazing", "niotic", "spirited", "nitro"]


def tiers(kind):
    return [f"{ID}:{kind}_{t}" for t in TIER_IDS]


def jei_files():
    """The JEI categories (PowahJEIPlugin) as the shared JEI mod's files: Energizing from the data's recipe type and the
    information pages. The Magmatic Fluids, Coolants, Solid Coolants and Heat Sources come from the server's config, so
    they are made in code (src/viewer.rs).
    Places are on Powah's own backgrounds (gui/jei/energizing 160x38, gui/jei/misc 160x24), as the upstream port
    measured them."""
    grey = 0xFF444444
    cats = {
        "energizing": {
            "title": "gui.powah.jei.category.energizing", "icon": f"{ID}:energizing_orb",
            "catalysts": [f"{ID}:energizing_orb"] + tiers("energizing_rod"), "recipe_type": f"{ID}:energizing",
            "size": [160, 38], "shapeless": True,
            "background": {"sprite": f"{ID}:gui/jei/energizing", "uv": [0, 0, 160, 38]},
            "slots": [{"x": 4, "y": 4, "role": "input", "path": "ingredients", "columns": 6, "step": 20, "max": 6},
                      {"x": 137, "y": 4, "role": "output", "path": "result"}],
            "texts": [{"x": 2, "y": 28, "text": "info.lollipop.fe", "args": ["energy"], "color": grey}],
        },
    }
    out = {}
    for name, c in cats.items():
        c = {"id": f"{ID}:{name}", **c}
        out[f"assets/{ID}/jei/categories/{name}.json"] = json.dumps(c, indent=1).encode()
    for item in ["player_aerial_pearl", "binding_card_dim", "lens_of_ender"]:
        out[f"assets/{ID}/jei/info/{item}.json"] = json.dumps(
            {"items": [f"{ID}:{item}"], "text": [f"jei.powah.{item}"]}, indent=1).encode()
    return out


JEI_LANG = {
    "en_us": {"jei.powah.heat_per_100mb": "%s FE/100 mb", "jei.powah.temperature": "Temp: %s C", "jei.powah.amount": "Amount: %s mb"},
    "fr_fr": {"jei.powah.heat_per_100mb": "%s FE/100 mB", "jei.powah.temperature": "Temp. : %s C", "jei.powah.amount": "Quantité : %s mB"},
    "pt_br": {"jei.powah.heat_per_100mb": "%s FE/100 mB", "jei.powah.temperature": "Temp.: %s C", "jei.powah.amount": "Quantidade: %s mB"},
    "ru_ru": {"jei.powah.heat_per_100mb": "%s FE/100 мВ", "jei.powah.temperature": "Темп.: %s C", "jei.powah.amount": "Количество: %s мВ"},
    "zh_cn": {"jei.powah.heat_per_100mb": "%s FE/100 mB", "jei.powah.temperature": "温度：%s C", "jei.powah.amount": "数量：%s mB"},
    "zh_tw": {"jei.powah.heat_per_100mb": "%s FE/100 mB", "jei.powah.temperature": "溫度：%s C", "jei.powah.amount": "數量：%s mB"},
}


def commands_menu():
    """The `/powah` commands menu's pages (`../../tools/commands-menu/powah.json`), written into assets/ after the wipe."""
    import importlib.util
    path = os.path.join(ROOT, "..", "tools", "commands-menu", "pages.py")
    spec = importlib.util.spec_from_file_location("commands_menu_pages", path)
    pages = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(pages)
    pages.install(ROOT, "powah")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else JAR)
    commands_menu()
    # What this script doesn't write (worldgen, the snowball's type, the cards' item models, the guide's languages).
    import sunrise_extras
    sunrise_extras.worldgen()
    sunrise_extras.dry_ice_biomes()
    sunrise_extras.snowball()
    sunrise_extras.binding_cards()
    sunrise_extras.reactor_overlay()
    sunrise_extras.rarities()
    sunrise_extras.guide_translations()
