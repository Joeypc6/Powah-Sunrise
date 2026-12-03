//! What every part of Powah reads: the tiers and kinds of block (owmii.powah.block.Tier, Blcks), the config files
//! (config/powah/energy/*.toml and general_common.toml, as ForgeConfigSpec lays them out), the block entity's saved
//! keys, and Lollipop's side config (SideConfig, Transfer) and redstone mode (Redstone).

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};

pub(crate) type Pos = [i32; 3];

/// A mod block entity's fields (`nbt`, `items`, `data`), as the API's block entity derefs to them.
pub(crate) type Fields = mod_api::item::containers::ModBlockEntityFields;

pub(crate) const TIERS: [&str; 7] = ["starter", "basic", "hardened", "blazing", "niotic", "spirited", "nitro"];
pub(crate) const ORB: &str = "powah:energizing_orb";

/// The compound's key type.
pub(crate) use mod_api::JavaString;

pub(crate) fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

/// The block's kind and tier: `powah:energy_cell_basic` is ("energy_cell", Some(1)); the creative cell's tier is None.
pub(crate) fn kind_tier(block: &str) -> Option<(&str, Option<usize>)> {
    let name = block.strip_prefix("powah:")?;
    if name == "energy_cell_creative" {
        return Some(("energy_cell", None));
    }
    let (kind, tier) = name.rsplit_once('_')?;
    Some((kind, Some(TIERS.iter().position(|t| *t == tier)?)))
}

pub(crate) fn tier_of(block: &str) -> usize {
    kind_tier(block).and_then(|(_, t)| t).unwrap_or(0)
}

pub(crate) fn is_cell(block: &str) -> bool {
    kind_tier(block).is_some_and(|(k, _)| k == "energy_cell")
}
pub(crate) fn is_cable(block: &str) -> bool {
    kind_tier(block).is_some_and(|(k, _)| k == "energy_cable")
}
pub(crate) fn is_creative(block: &str) -> bool {
    block == "powah:energy_cell_creative"
}
pub(crate) fn is_rod(block: &str) -> bool {
    kind_tier(block).is_some_and(|(k, _)| k == "energizing_rod")
}
pub(crate) fn is_reactor(block: &str) -> bool {
    kind_tier(block).is_some_and(|(k, _)| k == "reactor")
}
pub(crate) fn is_battery(item: &str) -> bool {
    item.strip_prefix("powah:").is_some_and(|n| n.starts_with("battery_"))
}

/// The machines with a screen and side config (AbstractEnergyStorage with a container).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mach {
    Cell,
    Furnator,
    Magmator,
    Thermo,
    Solar,
    Discharger,
    Hopper,
    Transmitter,
    EnderCell,
    EnderGate,
    Reactor,
}

pub(crate) fn machine(block: &str) -> Option<Mach> {
    Some(match kind_tier(block)?.0 {
        "energy_cell" => Mach::Cell,
        "furnator" => Mach::Furnator,
        "magmator" => Mach::Magmator,
        "thermo_generator" => Mach::Thermo,
        "solar_panel" => Mach::Solar,
        "energy_discharger" => Mach::Discharger,
        "energy_hopper" => Mach::Hopper,
        "player_transmitter" => Mach::Transmitter,
        "ender_cell" => Mach::EnderCell,
        "ender_gate" => Mach::EnderGate,
        "reactor" => Mach::Reactor,
        _ => return None,
    })
}

impl Mach {
    /// The menu id (data/powah/sunrise/menu/*.json).
    pub(crate) fn menu(self) -> &'static str {
        match self {
            Mach::Cell => "powah:energy_cell",
            Mach::Furnator => "powah:furnator",
            Mach::Magmator => "powah:magmator",
            Mach::Thermo => "powah:thermo_generator",
            Mach::Solar => "powah:solar_panel",
            Mach::Discharger => "powah:energy_discharger",
            Mach::Hopper => "powah:energy_hopper",
            Mach::Transmitter => "powah:player_transmitter",
            Mach::EnderCell | Mach::EnderGate => "powah:ender_cell",
            Mach::Reactor => "powah:reactor",
        }
    }
    /// Its own slots, as the container places them (SlotBase(inv, i, x, y)), the item's top-left.
    pub(crate) fn slots(self) -> &'static [[f32; 2]] {
        match self {
            Mach::Cell => &[[4.0, 4.0], [4.0, 29.0]],
            // FurnatorContainer: 0 the charging slot at 4,54; 1 the fuel at 87,18.
            Mach::Furnator => &[[4.0, 54.0], [87.0, 18.0]],
            Mach::Magmator | Mach::Thermo => &[[4.0, 54.0]],
            // SolarContainer draws no slot of its own: its one charging slot is hidden.
            Mach::Solar => &[[-10000.0, -10000.0]],
            // DischargerContainer: SlotBase(inv, i, 5 + i * 25, 54) for its seven slots.
            Mach::Discharger => &[[5.0, 54.0], [30.0, 54.0], [55.0, 54.0], [80.0, 54.0], [105.0, 54.0], [130.0, 54.0], [155.0, 54.0]],
            // EnergyHopperTile has no slots; a menu needs one, hidden and closed to items.
            Mach::Hopper => &[[-10000.0, -10000.0]],
            // PlayerTransmitterContainer: SlotBase(inv, 0, 4, 29), the binding card.
            Mach::Transmitter => &[[4.0, 29.0]],
            // EnderCellContainer: SlotBase(inv, 0, 0, 1000) (the extender, off the screen), 1 at 4,4 and 2 at 4,29.
            Mach::EnderCell | Mach::EnderGate => &[[0.0, 1000.0], [4.0, 4.0], [4.0, 29.0]],
            // ReactorContainer: 0 charging at 4,54; 1 uraninite at 73,29; 2 carbon at 31,6; 3 redstone at 31,52;
            // 4 solid coolant at 120,52.
            Mach::Reactor => &[[4.0, 54.0], [73.0, 29.0], [31.0, 6.0], [31.0, 52.0], [120.0, 52.0]],
        }
    }
    /// Whether slot `i` is shown (SolarContainer's and the hopper's are hidden; the ender cell's extender slot sits
    /// at 0,1000, below the screen, as Java puts it).
    pub(crate) fn slot_shown(self, i: usize) -> bool {
        !matches!(self, Mach::Solar | Mach::Hopper) || i > 0
    }
    /// The screen's background (`Textures`): texture, size; and the player inventory's y.
    pub(crate) fn screen(self) -> (&'static str, f32, f32, f32) {
        match self {
            Mach::Cell => ("powah:gui/container/energy_cell", 176.0, 141.0, 59.0),
            Mach::Furnator => ("powah:gui/container/furnator", 176.0, 166.0, 84.0),
            Mach::Magmator => ("powah:gui/container/magmator", 176.0, 166.0, 84.0),
            Mach::Thermo => ("powah:gui/container/thermo", 176.0, 166.0, 84.0),
            Mach::Solar => ("powah:gui/container/wide_energy", 176.0, 141.0, 59.0),
            Mach::Discharger => ("powah:gui/container/discharger", 176.0, 166.0, 84.0),
            Mach::Hopper => ("powah:gui/container/wide_energy", 176.0, 141.0, 59.0),
            Mach::Transmitter => ("powah:gui/container/player_transmitter", 176.0, 141.0, 59.0),
            Mach::EnderCell | Mach::EnderGate => ("powah:gui/container/ender_cell", 176.0, 164.0, 82.0),
            Mach::Reactor => ("powah:gui/container/reactor", 176.0, 166.0, 84.0),
        }
    }
    /// The config file its numbers are in.
    pub(crate) fn file(self) -> &'static str {
        match self {
            Mach::Cell => "energy_cell",
            Mach::Furnator => "generators/furnator",
            Mach::Magmator => "generators/magmator",
            Mach::Thermo => "generators/thermo_gen",
            Mach::Solar => "generators/solar_panel",
            Mach::Discharger => "energy_discharger",
            Mach::Hopper => "energy_hopper",
            Mach::Transmitter => "player_transmitter",
            Mach::EnderCell => "ender_cell",
            Mach::EnderGate => "ender_gate",
            Mach::Reactor => "generators/reactor",
        }
    }
    pub(crate) fn generator(self) -> bool {
        matches!(self, Mach::Furnator | Mach::Magmator | Mach::Thermo | Mach::Solar | Mach::Reactor)
    }
    /// getTransferType EXTRACT: it only gives energy by its sides.
    pub(crate) fn gives_only(self) -> bool {
        !matches!(self, Mach::Cell | Mach::Hopper | Mach::Transmitter | Mach::EnderCell | Mach::EnderGate)
    }
}

// ---- Config (config/powah/energy/*.toml, ForgeConfigSpec's layout: [Energy_Capacity] starterCap = ...)

/// The defaults of each file, by key (`Section.key`), as Powah's config classes define them.
fn defaults(file: &str) -> Vec<(String, i64)> {
    let (caps, transfers, gens): (&[i64], &[i64], &[i64]) = match file {
        "energy_cell" | "items/battery" | "energy_discharger" => (
            &[100_000, 1_000_000, 4_000_000, 10_000_000, 25_000_000, 60_000_000, 140_000_000],
            &[200, 2_500, 8_000, 20_000, 50_000, 100_000, 400_000],
            &[],
        ),
        "energy_cable" => (&[0; 7], &[100, 1_400, 5_000, 18_000, 40_000, 90_000, 200_000], &[]),
        "ender_cell" => (&[0; 7], &[200, 2_500, 8_000, 20_000, 50_000, 100_000, 400_000], &[]),
        "ender_gate" => (&[0; 7], &[100, 1_400, 5_000, 18_000, 40_000, 90_000, 200_000], &[]),
        "energizing" => (
            &[10_000, 100_000, 250_000, 800_000, 1_500_000, 4_000_000, 10_000_000],
            &[10, 50, 120, 300, 700, 1_200, 3_000],
            &[],
        ),
        "energy_hopper" | "player_transmitter" => (
            &[100_000, 1_000_000, 3_000_000, 5_000_000, 10_000_000, 15_000_000, 40_000_000],
            &[500, 2_500, 8_000, 20_000, 50_000, 100_000, 400_000],
            &[],
        ),
        "generators/furnator" | "generators/magmator" => (
            &[10_000, 100_000, 500_000, 900_000, 2_000_000, 5_000_000, 10_000_000],
            &[80, 200, 700, 1_200, 5_000, 7_000, 10_000],
            &[15, 70, 180, 400, 900, 2_000, 4_800],
        ),
        "generators/reactor" => (
            &[1_000_000, 4_000_000, 10_000_000, 18_000_000, 30_000_000, 50_000_000, 80_000_000],
            &[10_000, 50_000, 160_000, 100_000, 140_000, 400_000, 800_000],
            &[100, 400, 840, 1_200, 2_700, 3_800, 5_400],
        ),
        "generators/thermo_gen" => (
            &[5_000, 25_000, 100_000, 500_000, 1_000_000, 2_500_000, 8_000_000],
            &[50, 150, 300, 700, 1_000, 2_000, 4_000],
            &[3, 8, 18, 42, 90, 200, 800],
        ),
        "generators/solar_panel" => (
            &[5_000, 25_000, 100_000, 500_000, 1_000_000, 2_500_000, 8_000_000],
            &[50, 150, 300, 700, 1_000, 2_000, 4_000],
            &[5, 12, 40, 90, 220, 500, 1_200],
        ),
        _ => (&[0; 7], &[0; 7], &[]),
    };
    let mut out = Vec::new();
    for (i, t) in TIERS.iter().enumerate() {
        out.push((format!("Energy_Capacity.{t}Cap"), caps[i]));
        out.push((format!("Energy_Transfer.{t}Transfer"), transfers[i]));
        if let Some(g) = gens.get(i) {
            out.push((format!("Energy_Generation.{t}Generation"), *g));
        }
        if file == "ender_cell" || file == "ender_gate" {
            // EnderCellConfig and EnderGateConfig: Channels.
            const CHANNELS: [i64; 7] = [1, 2, 3, 5, 7, 9, 12];
            out.push((format!("Channels.{t}Channels"), CHANNELS[i]));
        }
        if file == "energy_hopper" || file == "player_transmitter" {
            // EnergyHopperConfig's Charging_Speed.
            const SPEED: [i64; 7] = [100, 1_000, 3_000, 8_000, 12_000, 20_000, 50_000];
            out.push((format!("Charging_Speed.{t}ChargingSpeed"), SPEED[i]));
        }
    }
    if file == "energizing" {
        out.push(("General.range".to_owned(), 4));
    }
    out
}

/// The text of a config file under `<config>/powah`, or None when it is missing.
fn read_file(dir: &std::path::Path, rel: &str) -> Option<String> {
    std::fs::read(dir.join("powah").join(rel)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn write_file(dir: &std::path::Path, rel: &str, text: &str) {
    let path = dir.join("powah").join(rel);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, text.as_bytes());
}

/// A config file's numbers, read once from the game's `config/` folder (`Host::config_dir`). A missing file is
/// written with the defaults, as Forge writes one.
pub(crate) fn config(host: &dyn Host, file: &str) -> &'static HashMap<String, i64> {
    config_at(Some(host.config_dir()), file)
}

/// A config file's numbers as `register` sees them: the same file and the same read as `config` (Forge reads a
/// common config once, at startup), from `<instance>/config`, or the defaults when there is no instance folder.
pub(crate) fn registration_config(cx: &RegistrationContext, file: &str) -> &'static HashMap<String, i64> {
    let dir: Option<std::path::PathBuf> = cx.instance_dir().and_then(InstanceDirectory::to_path_buf).map(|d| d.join("config"));
    config_at(dir.as_deref(), file)
}

fn config_at(dir: Option<&std::path::Path>, file: &str) -> &'static HashMap<String, i64> {
    static FILES: OnceLock<Mutex<HashMap<String, &'static HashMap<String, i64>>>> = OnceLock::new();
    let files = FILES.get_or_init(Default::default);
    let mut files = files.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = files.get(file) {
        return c;
    }
    let mut values: HashMap<String, i64> = defaults(file).into_iter().collect();
    let rel = format!("energy/{file}.toml");
    if let Some(dir) = dir {
        match read_file(dir, &rel) {
            Some(text) => parse_config(&text, &mut values),
            None => write_file(dir, &rel, &default_text(file)),
        }
    }
    let leaked: &'static HashMap<String, i64> = Box::leak(Box::new(values));
    files.insert(file.to_owned(), leaked);
    leaked
}

/// A config file with its defaults, in Forge's TOML layout.
fn default_text(file: &str) -> String {
    let mut text = String::new();
    for section in ["General", "Energy_Capacity", "Energy_Transfer", "Energy_Generation", "Charging_Speed", "Channels"] {
        let rows: Vec<(String, i64)> = defaults(file).into_iter().filter(|(k, _)| k.starts_with(&format!("{section}."))).collect();
        if rows.is_empty() {
            continue;
        }
        text.push_str(&format!("
[{section}]
"));
        for (k, v) in rows {
            if let Some(key) = k.strip_prefix(&format!("{section}.")) {
                text.push_str(&format!("	{key} = {v}
"));
            }
        }
    }
    text.trim_start().to_owned()
}

/// A config file's `[section]` and `key = number` lines over `values` (the defaults).
fn parse_config(text: &str, values: &mut HashMap<String, i64>) {
    let mut section = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = s.trim().to_owned();
        } else if let Some((k, v)) = line.split_once('=')
            && let Ok(n) = v.trim().parse::<i64>()
        {
            values.insert(format!("{section}.{}", k.trim()), n);
        }
    }
}

fn clamp_int(v: i64) -> i32 {
    v.clamp(0, i64::from(i32::MAX)) as i32
}

/// A number from a config file, as an int.
pub(crate) fn config_int(host: &dyn Host, file: &str, key: &str, default: i64) -> i32 {
    config_int_in(&|f| config(host, f), file, key, default)
}

/// Where config numbers come from: a world's `config`, or `registration_config`.
pub(crate) type ConfigSource<'a> = &'a dyn Fn(&str) -> &'static HashMap<String, i64>;

fn config_int_in(cfg: ConfigSource<'_>, file: &str, key: &str, default: i64) -> i32 {
    clamp_int(cfg(file).get(key).copied().unwrap_or(default))
}

/// A tier's capacity and transfer from a config file, as ints (the fork's buffer is an int).
pub(crate) fn tier_values(host: &dyn Host, file: &str, tier: usize) -> (i32, i32) {
    tier_values_in(&|f| config(host, f), file, tier)
}

fn tier_values_in(cfg: ConfigSource<'_>, file: &str, tier: usize) -> (i32, i32) {
    let t = TIERS[tier];
    (config_int_in(cfg, file, &format!("Energy_Capacity.{t}Cap"), 0), config_int_in(cfg, file, &format!("Energy_Transfer.{t}Transfer"), 0))
}

/// A generator tier's generation per tick (GeneratorConfig).
pub(crate) fn generation(host: &dyn Host, file: &str, tier: usize) -> i32 {
    config_int(host, file, &format!("Energy_Generation.{}Generation", TIERS[tier]), 0)
}

pub(crate) fn generation_of(host: &dyn Host, block: &str) -> i32 {
    static CACHE: OnceLock<RwLock<HashMap<String, i32>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.read().unwrap_or_else(|e| e.into_inner()).get(block) {
        return *v;
    }
    let v = match (machine(block), kind_tier(block)) {
        (Some(m), Some((_, Some(t)))) if m.generator() => generation(host, m.file(), t),
        _ => 0,
    };
    cache.write().unwrap_or_else(|e| e.into_inner()).insert(block.to_owned(), v);
    v
}

/// getEnergyCapacity and getEnergyTransfer of a block.
pub(crate) fn energy_of(host: &dyn Host, block: &str) -> Option<(i32, i32)> {
    // The config files are read once (Forge reads common configs at startup), so each block's answer is kept: this
    // runs for every energy query and tick, and the key strings and file lookup cost more than the answer.
    static CACHE: OnceLock<RwLock<HashMap<String, Option<(i32, i32)>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.read().unwrap_or_else(|e| e.into_inner()).get(block) {
        return *v;
    }
    let v = energy_of_in(&|f| config(host, f), block);
    cache.write().unwrap_or_else(|e| e.into_inner()).insert(block.to_owned(), v);
    v
}

/// `energy_of` with the numbers from `cfg`.
pub(crate) fn energy_of_in(cfg: ConfigSource<'_>, block: &str) -> Option<(i32, i32)> {
    let (kind, tier) = kind_tier(block)?;
    match (kind, tier) {
        // Energy.MAX: always full, never drained (EnergyCellTile.extractEnergy simulates for the creative cell).
        ("energy_cell", None) => Some((i32::MAX, i32::MAX)),
        ("energy_cell", Some(t)) => Some(tier_values_in(cfg, "energy_cell", t)),
        ("energy_discharger", Some(t)) => Some(tier_values_in(cfg, "energy_discharger", t)),
        ("energy_hopper", Some(t)) => Some(tier_values_in(cfg, "energy_hopper", t)),
        ("energizing_rod", Some(t)) => Some(tier_values_in(cfg, "energizing", t)),
        ("player_transmitter", Some(t)) => Some(tier_values_in(cfg, "player_transmitter", t)),
        // The network holds the energy; the block's buffer is its window onto its channel (see `ender`).
        ("ender_cell", Some(t)) => Some((i32::MAX, tier_values_in(cfg, "ender_cell", t).1)),
        ("ender_gate", Some(t)) => Some((i32::MAX, tier_values_in(cfg, "ender_gate", t).1)),
        ("energy_cable", Some(t)) => Some(tier_values_in(cfg, "energy_cable", t)),
        (_, Some(t)) => {
            let m = machine(block)?;
            m.generator().then(|| tier_values_in(cfg, m.file(), t))
        }
        _ => None,
    }
}

/// The battery's capacity and transfer (BatteryItem: config/powah/energy/items/battery.toml).
pub(crate) fn battery_values(host: &dyn Host, item: &str) -> Option<(i32, i32)> {
    let t = item.strip_prefix("powah:battery_").and_then(|t| TIERS.iter().position(|x| *x == t))?;
    Some(tier_values(host, "items/battery", t))
}

/// A list option of "id=number" entries from a Powah config file, or its defaults.
pub(crate) fn list_config(host: &dyn Host, file: &str, key: &str, default: &[&str]) -> &'static HashMap<String, i32> {
    static LISTS: OnceLock<Mutex<HashMap<String, &'static HashMap<String, i32>>>> = OnceLock::new();
    let lists = LISTS.get_or_init(Default::default);
    let mut lists = lists.lock().unwrap_or_else(|e| e.into_inner());
    let id = format!("{file}#{key}");
    if let Some(l) = lists.get(&id) {
        return l;
    }
    let rel = if file == "general_common" { "general_common.toml".to_owned() } else { format!("energy/{file}.toml") };
    let text = read_file(host.config_dir(), &rel).unwrap_or_default();
    let entries: Vec<String> = text
        .lines()
        .find_map(|l| l.trim().strip_prefix(key).and_then(|r| r.trim().strip_prefix('=')).map(str::to_owned))
        .map(|v| v.split(['[', ']', ',', '"']).map(str::trim).filter(|s| s.contains('=')).map(str::to_owned).collect())
        .unwrap_or_else(|| default.iter().map(|s| (*s).to_owned()).collect());
    let map: HashMap<String, i32> = entries
        .iter()
        .filter_map(|e| e.split_once('='))
        .filter_map(|(id, n)| Some((id.trim().to_owned(), n.trim().parse().ok()?)))
        .collect();
    let leaked: &'static HashMap<String, i32> = Box::leak(Box::new(map));
    lists.insert(id, leaked);
    leaked
}

/// MagmatorConfig.magmaticFluids (heat per 100 mB): "minecraft:lava=10000" by default.
pub(crate) fn magmatic_heat(host: &dyn Host, fluid: &str) -> Option<i32> {
    list_config(host, "generators/magmator", "magmaticFluids", &["minecraft:lava=10000"]).get(fluid).copied()
}

/// GeneralConfig.coolantFluids (cooling per mB, -100..1): "minecraft:water=1" by default.
pub(crate) fn coolant(host: &dyn Host, fluid: &str) -> Option<i32> {
    list_config(host, "general_common", "coolantFluids", &["minecraft:water=1"]).get(fluid).copied()
}

/// GeneralConfig.heatSources: lava 1000, magma 800, a blazing crystal block 2800.
pub(crate) fn heat_source(host: &dyn Host, block: &str) -> Option<i32> {
    list_config(
        host,
        "general_common",
        "heatSources",
        &["minecraft:lava=1000", "minecraft:magma_block=800", "powah:blazing_crystal_block=2800"],
    )
    .get(block)
    .copied()
}

/// GeneralConfig's general_common.toml as Forge writes it with its defaults.
const GENERAL_DEFAULTS: &str = r#"
#
#Enable this to get Player Aerial Pearl by right clicking a Zombie or Husk with a Aerial Pearl. [default:true]
player_aerial_pearl = true
#
#Enable this to get Dimensional Binding card by right clicking an Enderman or Endermite with a Binding card. [default:true]
binding_card_dim = true
#
#Enable this to get Lens Of Ender by right clicking an Enderman or Endermite with a Photoelectric Pane. [default:true]
lens_of_ender = true

["World Gen"]
	#Enable/Disable ore generation. [default:true]
	oreGen = true
	#Poor Uraninite Ore generation chance
	#Range: 1 ~ 64
	poorUraniniteGenChance = 8
	#Uraninite Ore generation chance
	#Range: 1 ~ 64
	uraniniteGenChance = 6
	#Dense Uraninite Ore generation chance
	#Range: 1 ~ 64
	denseUraniniteGenChance = 3
	#Dry Ice Ore generation chance
	#Range: 1 ~ 64
	dryIceGenChance = 9

[Materials]
	#
	#List of heat source blocks used under Thermo Generator.
	#Block registry name = heat, eg: ["minecraft:lava=1000", "minecraft:magma_block=800"]
	#Min = 1, max = 900000000
	heatSources = ["minecraft:lava=1000", "minecraft:magma_block=800", "powah:blazing_crystal_block=2800"]
	#Enable this to allow other mods to add their heat source blocks. [default:true]
	heatBlocksAPI = true
	#
	#List of coolant fluids used in the Reactor and the Thermo Generator.
	#Fluid registry name = cooling per mb, eg: ["minecraft:water=1", "examplemod:fluid=-1"]
	#Less number more cold, min = -100, max = 1
	coolantFluids = ["minecraft:water=1"]
	#Enable this to allow other mods to add their coolant fluids. [default:true]
	coolantFluidsAPI = true
	#Energy per solid fuel tick. [default: 30]
	#Eg: Coal has 1600 fuel tick, so will generate 48000 FE.
	#Range: 1 ~ 1000000
	solidFuelEnergyBase = 30
"#;

/// general_common.toml's text in `dir` (`<instance>/config` at registration, the game's `config/` later). A missing
/// file is written with GeneralConfig's defaults first, as Forge does at startup.
fn general_text(dir: Option<&std::path::Path>) -> String {
    let Some(dir) = dir else { return GENERAL_DEFAULTS.to_owned() };
    match read_file(dir, "general_common.toml") {
        Some(text) => text,
        None => {
            write_file(dir, "general_common.toml", GENERAL_DEFAULTS.trim_start());
            GENERAL_DEFAULTS.to_owned()
        }
    }
}

/// A `key = value` line's value in a config text (sections don't matter: GeneralConfig's keys are unique).
fn value_of<'t>(text: &'t str, key: &str) -> Option<&'t str> {
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim())
}

/// A switch from general_common.toml (oreGen, lens_of_ender, ...): true unless it says `false`.
pub(crate) fn general_bool_in(text: &str, key: &str, default: bool) -> bool {
    value_of(text, key).map_or(default, |v| match v {
        "true" => true,
        "false" => false,
        _ => default,
    })
}

/// A switch from general_common.toml in the game's `config/` folder.
pub(crate) fn general_bool(host: &dyn Host, key: &str, default: bool) -> bool {
    general_bool_in(&general_text(Some(host.config_dir())), key, default)
}

/// GeneralConfig's world gen options as `register` reads them: oreGen and the four chances (each 1..=64).
pub(crate) struct WorldGen {
    pub ore_gen: bool,
    pub poor: u32,
    pub ore: u32,
    pub dense: u32,
    pub dry_ice: u32,
}

pub(crate) fn world_gen(cx: &RegistrationContext) -> WorldGen {
    let dir: Option<std::path::PathBuf> = cx.instance_dir().and_then(InstanceDirectory::to_path_buf).map(|d| d.join("config"));
    let text = general_text(dir.as_deref());
    let chance = |key: &str, default: u32| value_of(&text, key).and_then(|v| v.parse::<u32>().ok()).unwrap_or(default).clamp(1, 64);
    WorldGen {
        ore_gen: general_bool_in(&text, "oreGen", true),
        poor: chance("poorUraniniteGenChance", 8),
        ore: chance("uraniniteGenChance", 6),
        dense: chance("denseUraniniteGenChance", 3),
        dry_ice: chance("dryIceGenChance", 9),
    }
}

/// A number from general_common.toml (solidFuelEnergyBase and the like).
pub(crate) fn general_number(host: &dyn Host, key: &str, default: i64) -> i64 {
    static NUMBERS: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
    let numbers = NUMBERS.get_or_init(Default::default);
    let mut numbers = numbers.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = numbers.get(key) {
        return *v;
    }
    let text = general_text(Some(host.config_dir()));
    let v = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or(default);
    numbers.insert(key.to_owned(), v);
    v
}

/// EnergizingConfig.range: how far a rod reaches an orb (4).
pub(crate) fn energizing_range(host: &dyn Host) -> i32 {
    config_int(host, "energizing", "General.range", 4).clamp(1, 32)
}

// ---- NBT

pub(crate) fn get_i(nbt: &Compound, key: &str, default: i32) -> i32 {
    match nbt.get(&java(key)) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => i32::from(*v),
        Some(Tag::Short(v)) => i32::from(*v),
        _ => default,
    }
}

pub(crate) fn set_i(nbt: &mut Compound, key: &str, value: i32) {
    if get_i(nbt, key, value.wrapping_add(1)) != value {
        nbt.insert(java(key), Tag::Int(value));
    }
}

pub(crate) fn get_pos(nbt: &Compound, key: &str) -> Option<Pos> {
    match nbt.get(&java(key)) {
        Some(Tag::IntArray(a)) if a.len() == 3 => Some([a[0], a[1], a[2]]),
        _ => None,
    }
}

pub(crate) fn int_array(v: Vec<i32>) -> Tag {
    Tag::IntArray(v.into())
}

/// A UUID saved as Java saves one: four ints.
pub(crate) fn uuid_tag(id: u128) -> Tag {
    int_array((0..4).map(|i| (id >> (96 - 32 * i)) as u32 as i32).collect())
}

pub(crate) fn uuid_of(tag: Option<&Tag>) -> Option<u128> {
    match tag {
        Some(Tag::IntArray(a)) if a.len() == 4 => Some(a.iter().fold(0u128, |acc, v| (acc << 32) | u128::from(*v as u32))),
        _ => None,
    }
}

pub(crate) fn string_of(tag: Option<&Tag>) -> Option<String> {
    match tag {
        Some(Tag::String(s)) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }
}

pub(crate) fn energy(nbt: &Compound) -> i32 {
    get_i(nbt, "energy", 0).max(0)
}

// ---- Sides (Direction ids: down, up, north, south, west, east)

pub(crate) const FACE_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
pub(crate) const DIRS: [Direction; 6] =
    [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East];

pub(crate) fn step(pos: Pos, i: usize) -> Pos {
    let d = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]][i];
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

pub(crate) fn opposite(i: usize) -> usize {
    [1, 0, 3, 2, 5, 4][i]
}

pub(crate) fn dir_index(d: Direction) -> usize {
    DIRS.iter().position(|x| *x == d).unwrap_or(0)
}

/// Lollipop's Transfer: ALL, EXTRACT, RECEIVE, NONE (their ordinals are saved).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Transfer {
    All,
    Extract,
    Receive,
    None,
}

impl Transfer {
    pub(crate) fn from(i: i32) -> Self {
        [Self::All, Self::Extract, Self::Receive, Self::None].get(i as usize).copied().unwrap_or(Self::None)
    }
    pub(crate) fn extracts(self) -> bool {
        matches!(self, Self::All | Self::Extract)
    }
    pub(crate) fn receives(self) -> bool {
        matches!(self, Self::All | Self::Receive)
    }
    /// Transfer.next(type): the order a click steps through, by what the block allows.
    pub(crate) fn next(self, allowed: Transfer) -> Self {
        match allowed {
            Self::All => Self::from((self as i32 + 1) % 4),
            Self::Extract => {
                if self != Self::None {
                    Self::None
                } else {
                    Self::Extract
                }
            }
            Self::Receive => {
                if self != Self::None {
                    Self::None
                } else {
                    Self::Receive
                }
            }
            Self::None => Self::None,
        }
    }
    pub(crate) fn key(self) -> &'static str {
        ["all", "extract", "receive", "none"][self as usize]
    }
}

/// getTransferType: what the block's sides may be set to.
pub(crate) fn transfer_type(block: &str) -> Transfer {
    if is_creative(block) || machine(block).is_some_and(Mach::gives_only) { Transfer::Extract } else { Transfer::All }
}

/// isEnergyPresent: the sides that have energy at all (a solar panel's bottom only).
pub(crate) fn energy_present(block: &str, face: usize) -> bool {
    machine(block) != Some(Mach::Solar) || face == 0
}

/// SideConfig: `side_transfer_type`, the block's transfer type until first changed (init).
pub(crate) fn sides(block: &str, nbt: &Compound) -> [Transfer; 6] {
    match nbt.get(&java("side_transfer_type")) {
        Some(Tag::IntArray(a)) if a.len() == 6 => std::array::from_fn(|i| Transfer::from(a[i])),
        _ => std::array::from_fn(|i| {
            if is_cable(block) {
                Transfer::All
            } else if energy_present(block, i) {
                transfer_type(block)
            } else {
                Transfer::None
            }
        }),
    }
}

pub(crate) fn set_sides(nbt: &mut Compound, s: [Transfer; 6]) {
    nbt.insert(java("side_transfer_type"), int_array(s.iter().map(|t| *t as i32).collect()));
}

/// Lollipop's Redstone: IGNORE, ON, OFF (`redstone_mode`).
pub(crate) fn redstone_mode(nbt: &Compound) -> i32 {
    get_i(nbt, "redstone_mode", 0).clamp(0, 2)
}

/// AbstractTileEntity.checkRedstone.
pub(crate) fn check_redstone(host: &dyn Host, level: LevelRef, nbt: &Compound, pos: Pos) -> bool {
    let mode = redstone_mode(nbt);
    if mode == 0 {
        return true;
    }
    let power = level.has_neighbor_signal(host, pos);
    (power && mode == 1) || (!power && mode == 2)
}

// ---- Text

pub(crate) fn lang(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(key).unwrap_or_else(|| english.to_owned())
}

/// Util.numFormat: 1.2k, 4M, ...
pub(crate) fn num_format(v: i64) -> String {
    if v < 0 {
        return format!("-{}", num_format(-v));
    }
    if v < 1000 {
        return v.to_string();
    }
    let (div, suffix) = [
        (1_000_000_000_000_000_000i64, "E"),
        (1_000_000_000_000_000, "P"),
        (1_000_000_000_000, "T"),
        (1_000_000_000, "B"),
        (1_000_000, "M"),
        (1_000, "k"),
    ]
    .into_iter()
    .find(|(d, _)| v >= *d)
    .unwrap_or((1_000, "k"));
    let truncated = v / (div / 10);
    if truncated < 100 && truncated % 10 != 0 {
        format!("{}{}", truncated as f64 / 10.0, suffix)
    } else {
        format!("{}{}", truncated / 10, suffix)
    }
}

/// Util.addCommas: NumberFormat.getInstance (English grouping).
pub(crate) fn add_commas(v: i64) -> String {
    let s = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if v < 0 { format!("-{out}") } else { out }
}

// ---- Lookups

/// Item keys by id, looked up once (the API has no name-to-item lookup outside registration).
pub(crate) fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    static IDS: OnceLock<HashMap<String, ItemKey>> = OnceLock::new();
    IDS.get_or_init(|| host.item_keys().into_iter().filter_map(|k| Some((k.id(host)?.to_owned(), k))).collect()).get(id).copied()
}

pub(crate) fn stack_of(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

pub(crate) fn block_name(host: &dyn Host, level: LevelRef, pos: Pos) -> String {
    level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned)).unwrap_or_default()
}

/// `player.isSecondaryUseActive()`: the shift key as the server last heard it, or the crouching pose.
pub(crate) fn sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    let entity = player.entity();
    entity.is_shift_key_down(host).unwrap_or(false) || entity.is_crouching(host).unwrap_or(false)
}

pub(crate) fn here(host: &dyn Host) -> Option<LevelRef> {
    host.level(host.dimension())
}

/// A block state property of the block at `pos` in the host's level (`LevelRef::set_block_property`).
pub(crate) fn set_prop(host: &mut dyn ServerHost, pos: Pos, key: &str, value: &str, flags: i32) -> bool {
    let Some(level) = here(&*host) else { return false };
    matches!(level.set_block_property(host, pos, key, value, BlockUpdateFlags::from_bits_retain(flags)), Ok(true))
}

/// Sends the block entity at `pos` in the host's level to its watchers again (`BlockEntityRef::sync`).
pub(crate) fn sync_at(host: &mut dyn ServerHost, pos: Pos) {
    if let Some(level) = here(&*host)
        && let Some(entity) = host.block_entity(level, pos)
    {
        let _ = entity.sync(host);
    }
}

/// A line with Minecraft's `§` codes (colours, bold, italic, reset) as styled text.
pub(crate) fn legacy(line: &str) -> Text {
    let mut root = Text::literal("");
    let mut style = mod_api::text::TextStyle::default();
    let mut parts = line.split('§');
    if let Some(first) = parts.next()
        && !first.is_empty()
    {
        root = root.append(Text::literal(first));
    }
    for part in parts {
        let mut chars = part.chars();
        let Some(code) = chars.next() else { continue };
        let colour = match code.to_ascii_lowercase() {
            '0' => Some("black"),
            '1' => Some("dark_blue"),
            '2' => Some("dark_green"),
            '3' => Some("dark_aqua"),
            '4' => Some("dark_red"),
            '5' => Some("dark_purple"),
            '6' => Some("gold"),
            '7' => Some("gray"),
            '8' => Some("dark_gray"),
            '9' => Some("blue"),
            'a' => Some("green"),
            'b' => Some("aqua"),
            'c' => Some("red"),
            'd' => Some("light_purple"),
            'e' => Some("yellow"),
            'f' => Some("white"),
            _ => None,
        };
        match (colour, code.to_ascii_lowercase()) {
            (Some(c), _) => {
                style = mod_api::text::TextStyle::default();
                style.color = Some(c.to_owned());
            }
            (None, 'l') => style.bold = Some(true),
            (None, 'o') => style.italic = Some(true),
            (None, 'n') => style.underlined = Some(true),
            (None, 'm') => style.strikethrough = Some(true),
            (None, 'r') => style = mod_api::text::TextStyle::default(),
            _ => {}
        }
        let rest: String = chars.collect();
        if !rest.is_empty() {
            root = root.append(Text::literal(rest).with_style(style.clone()));
        }
    }
    root
}

/// A state's block id, from its full name.
pub(crate) fn state_name(host: &dyn Host, state: BlockState) -> String {
    host.block_state_string(state).map(|s| s.split('[').next().unwrap_or("").to_owned()).unwrap_or_default()
}

/// A state's property, from its full name.
pub(crate) fn state_property(host: &dyn Host, state: BlockState, key: &str) -> Option<String> {
    let s = host.block_state_string(state)?;
    let props = s.split_once('[')?.1.trim_end_matches(']');
    props.split(',').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_owned())
}

/// A server's line for a client to translate (the server has no language files): `key` with `args`, in `colour`.
pub(crate) fn tr(key: &str, args: Vec<Text>, colour: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(colour.to_owned());
    Text::translate(key, args).with_style(style)
}

pub(crate) fn coloured(text: &str, colour: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(colour.to_owned());
    Text::literal(text).with_style(style)
}

/// The slot a player's hand holds, as a place: written as it is in every game mode (a creative player's hand place
/// gives without losing, which a rewrite of the held item must not).
pub(crate) fn held_place(host: &dyn Host, player: PlayerRef, hand: Hand) -> ItemPlace {
    let slot = match hand {
        Hand::Main => player.selected_slot(host).unwrap_or(0) as i32,
        Hand::Off => -106,
    };
    ItemPlace::PlayerSlot { player: player.uuid(), slot }
}

#[allow(dead_code)]
/// A debugging line to every player (tests only; off unless config/powah/debug exists).
pub(crate) fn debug(host: &mut dyn ServerHost, line: &str) {
    static ON: OnceLock<bool> = OnceLock::new();
    let on = *ON.get_or_init(|| read_file(host.config_dir(), "debug").is_some());
    if !on {
        return;
    }
    for p in host.players().server_players() {
        let _ = p.tell(host, Text::literal(format!("powah debug: {line}")));
    }
}

/// A slot of a screen at `position` (GUI pixels from the screen's corner), with no empty-slot icon: Sunrise's screens
/// take `ScreenSlot`s since 2d81263.
pub(crate) fn slot_at(position: [f32; 2]) -> ScreenSlot {
    ScreenSlot { position, no_item_icon: None }
}

/// A block entity tick on an owned copy of its fields: the saved compound, the item slots and the menu data, as the
/// tick hook handed them before it lent the resident entity in place. `tick` runs with the host, the entity's position
/// and type id, and the copy, and says whether to keep what it changed; what it changed is then written back to the
/// entity and the chunk is marked to save (`setChanged`). A block entity gone between the two loans keeps nothing.
pub(crate) fn tick_on_fields(
    subject: &mut BlockEntityScope<'_>,
    tick: impl FnOnce(&mut dyn ServerHost, Pos, &str, &mut Fields) -> bool,
) {
    tick_on_fields_then(subject, tick, |_, _, _| {});
}

/// `tick_on_fields`, and `changed` on the copy once the tick changed something, before it is written back (what
/// depends only on the fields, such as the visuals' sync, needn't run on a tick that changed nothing).
pub(crate) fn tick_on_fields_then(
    subject: &mut BlockEntityScope<'_>,
    tick: impl FnOnce(&mut dyn ServerHost, Pos, &str, &mut Fields) -> bool,
    changed: impl FnOnce(&mut dyn ServerHost, Pos, &mut Fields),
) {
    let Some((handle, pos, id, before)) =
        subject.with_view(|view| (view.handle(), view.position(), view.id().to_owned(), fields_of(&view)))
    else {
        return;
    };
    let mut after = before.clone();
    if !tick(subject.host(), pos, &id, &mut after) || after == before {
        return;
    }
    changed(subject.host(), pos, &mut after);
    if subject.with_view(|mut view| write_fields(&mut view, &before, &after)) == Some(true) {
        let _ = handle.set_changed(subject.host());
    }
}

/// The entity's fields, copied out of the view.
fn fields_of(view: &BlockEntityView<'_>) -> Fields {
    Fields {
        nbt: view.nbt().clone(),
        items: (0..view.item_slots() as u32).map(|i| view.item_slot(i).and_then(|s| s.to_owned())).collect(),
        data: view.data_slots().to_vec(),
    }
}

/// Writes what changed from `before` to `after` into the view: true when anything was written.
fn write_fields(view: &mut BlockEntityView<'_>, before: &Fields, after: &Fields) -> bool {
    let mut wrote = false;
    for (key, value) in &after.nbt {
        if before.nbt.get(key) != Some(value) {
            wrote |= view.set_nbt(key.clone(), Some(value.clone()));
        }
    }
    for key in before.nbt.keys() {
        if !after.nbt.contains_key(key) {
            wrote |= view.set_nbt(key.clone(), None);
        }
    }
    for (slot, stack) in after.items.iter().enumerate().take(view.item_slots()) {
        if before.items.get(slot) != Some(stack) {
            wrote |= view.set_item_slot(slot as u32, stack.clone()).unwrap_or(false);
        }
    }
    if after.data != before.data {
        if after.data.len() == before.data.len() {
            for (slot, value) in after.data.iter().enumerate() {
                if before.data[slot] != *value {
                    wrote |= view.set_data_slot(slot as u32, *value);
                }
            }
        } else {
            wrote |= view.set_data_slots(&after.data);
        }
    }
    wrote
}
