//! Powah 2.3.16 (owmii, LGPL-3.0) for the arismoko/horizon fork's mod API, with the parts of Lollipop 3.2.9 (owmii,
//! LGPL-3.0) it is built on (AbstractEnergyStorage, SideConfig, Transfer, Redstone, Energy, the container screens).
//! Hooks and Parts only, no mixins and no `[[inject]]`, so it builds against the fork's prebuilt SDK.
//!
//! Where things are:
//! - `common`: tiers, kinds, config files, saved keys, side config;
//! - `energy`: the fork's ENERGY, ITEM_ENERGY, FLUIDS and ITEMS capabilities for Powah's blocks and items, and the
//!   moves between them;
//! - `machines`: each machine's tick (generators, cells, hopper, discharger, transmitter) and the level's end of tick;
//! - `ender`, `reactor`, `orb`: the ender network, the reactor multiblock, energizing;
//! - `items`: binding cards, the wrench, batteries, the photoelectric pane;
//! - `screen`: the screens and their buttons; `render`: the block entity renderers.
//!
//! GuideME reads the W guide, and Sunrise's built-in JEI discovers Powah's recipe plugin.

mod commands_menu;
mod common;
mod energy;
mod ender;
mod items;
mod viewer;
mod machines;
mod orb;
mod reactor;
mod render;
mod screen;

use common::*;
use mod_api::resource_util::move_resources;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// Every machine kind and its blocks (the block entity type `powah:<kind>`).
const KINDS: [&str; 14] = [
    "energy_cell", "ender_cell", "energy_cable", "ender_gate", "energizing_rod", "energizing_orb", "furnator", "magmator",
    "thermo_generator", "solar_panel", "reactor", "player_transmitter", "energy_hopper", "energy_discharger",
];

fn blocks_of(kind: &str) -> Vec<String> {
    match kind {
        "energizing_orb" => vec![ORB.to_owned()],
        "energy_cell" => TIERS.iter().map(|t| format!("powah:{kind}_{t}")).chain(["powah:energy_cell_creative".to_owned()]).collect(),
        "energizing_rod" | "ender_cell" | "ender_gate" | "energy_cable" | "furnator" | "magmator" | "thermo_generator"
        | "solar_panel" | "reactor" | "player_transmitter" | "energy_hopper" | "energy_discharger" => {
            TIERS.iter().map(|t| format!("powah:{kind}_{t}")).collect()
        }
        _ => Vec::new(),
    }
}

/// The items Powah gives behaviour to (Parts), besides the machines.
fn behaving_items() -> Vec<String> {
    let mut v: Vec<String> = TIERS.iter().map(|t| format!("powah:battery_{t}")).collect();
    v.extend(TIERS.iter().map(|t| format!("powah:energy_cell_{t}")));
    // The other energy blocks' items: Lollipop's EnergyBlockItem tooltip (stored, transfer, generation).
    for kind in KINDS.iter().filter(|k| !matches!(**k, "energy_cell" | "energizing_orb")) {
        v.extend(blocks_of(kind));
    }
    v.extend(["powah:binding_card", "powah:binding_card_dim", "powah:wrench", "powah:photoelectric_pane", "powah:aerial_pearl", BOOK].map(String::from));
    v
}

// ---- Item tables, for the menus' slot rules (asked on both sides for each click: built once, not per ask)

#[derive(Default)]
pub(crate) struct Tables {
    ids: HashMap<ItemKey, String>,
    fuels: HashSet<ItemKey>,
    /// Other mods' items that answer ITEM_ENERGY (probed on the server).
    energy: HashSet<ItemKey>,
}

static TABLES: RwLock<Option<Tables>> = RwLock::new(None);
/// The local player was in creative at the last client tick (read by the client's placement_context).
static CLIENT_CREATIVE: AtomicBool = AtomicBool::new(false);

fn ensure_tables(host: &dyn Host) {
    if TABLES.read().unwrap_or_else(|e| e.into_inner()).is_some() {
        return;
    }
    let mut t = Tables::default();
    for k in host.item_keys() {
        if host.item_burn_time(k).is_some_and(|b| b > 0) {
            t.fuels.insert(k);
        }
        t.ids.insert(k, k.id(host).unwrap_or_default().to_owned());
    }
    *TABLES.write().unwrap_or_else(|e| e.into_inner()) = Some(t);
}

/// The probe place: an item alone, asked for its ITEM_ENERGY (which mods' items hold energy).
pub(crate) struct Probe;
static PROBED: Mutex<Option<ItemStack>> = Mutex::new(None);
impl PlaceProvider for Probe {
    fn stack(&self, _host: &mut dyn ServerHost, _key: u64) -> Option<ItemStack> {
        PROBED.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn insert(&self, _: &mut dyn ServerHost, _: &TransactionContext, _: u64, _: &ItemResource, _: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
    fn extract(&self, _: &mut dyn ServerHost, _: &TransactionContext, _: u64, _: &ItemResource, _: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

fn probe_energy_items(host: &mut dyn ServerHost) {
    static DONE: OnceLock<()> = OnceLock::new();
    if DONE.get().is_some() {
        return;
    }
    let _ = DONE.set(());
    ensure_tables(host);
    let place = ItemPlace::Mod { provider: "powah:probe", key: 0 };
    let mut found = HashSet::new();
    for k in host.item_keys() {
        let Some(stack) = ItemStack::new(k, 1) else { continue };
        *PROBED.lock().unwrap_or_else(|e| e.into_inner()) = Some(stack);
        if place.capability(host, &ITEM_ENERGY).is_some() {
            found.insert(k);
        }
    }
    *PROBED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    if let Some(t) = TABLES.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
        t.energy = found;
    }
}

/// Another mod's item that answers ITEM_ENERGY.
pub(crate) fn holds_energy(key: ItemKey) -> bool {
    TABLES.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|t| t.energy.contains(&key))
}

/// Menu slot `slot` of `menu` takes `stack` (the machines' canInsert, for players' clicks and shift-clicks).
fn slot_takes(menu: &str, slot: usize, stack: &ItemStack) -> bool {
    let g = TABLES.read().unwrap_or_else(|e| e.into_inner());
    let Some(t) = g.as_ref() else { return true };
    let key = stack.item();
    let id = t.ids.get(&key).map(String::as_str).unwrap_or("");
    let energy_item = || is_battery(id) || (is_cell(id) && !is_creative(id)) || t.energy.contains(&key);
    match menu {
        "powah:furnator" if slot == 1 => t.fuels.contains(&key),
        "powah:energy_hopper" | "powah:solar_panel" | "powah:energy_cable" => false,
        "powah:reactor" => match slot {
            1 => id == "powah:uraninite",
            2 => t.fuels.contains(&key) && id != "minecraft:lava_bucket",
            3 => matches!(id, "minecraft:redstone" | "minecraft:redstone_block"),
            4 => machines::solid_coolant(id).is_some(),
            _ => energy_item(),
        },
        "powah:ender_cell" if slot == 0 => (is_cell(id) && !is_creative(id)) || is_battery(id),
        "powah:player_transmitter" => items::bound(stack).is_some(),
        _ => energy_item(),
    }
}

// ---- The mod

#[derive(Default)]
pub(crate) struct Mod;

/// Powah's blocks' and items' Part.
pub(crate) struct Powah;
/// Ender blocks placed this tick, by their placer: their first tick takes the owner.
static OWNERS: Mutex<Option<HashMap<(String, Pos), (u128, String)>>> = Mutex::new(None);

/// The client's side of `powah:config`: the server's lists for the JEI categories.
struct ConfigPayload;

impl IPayloadHandler for ConfigPayload {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        viewer::received(&payload.0);
        Ok(())
    }
}

/// The game's own slots, energy buffers and tanks of Powah's block entities (once the `block_entity_container`,
/// `block_entity_energy` and `block_entity_fluids` hooks).
fn declare_storage(r: &mut dyn Registrar, cx: &RegistrationContext) {
    let cfg = |file: &str| common::registration_config(cx, file);
    for kind in KINDS {
        for block in blocks_of(kind) {
            let key = r.block_key(&block);
            if let Some(c) = container_of(&block) {
                r.block_container(&key, c);
            }
            if let Some(e) = energy_buffer_of(&cfg, &block) {
                r.block_energy(&key, e);
            }
            if let Some(t) = fluid_tanks_of(&block) {
                r.block_fluids(&key, t);
            }
        }
    }
}

fn container_of(block: &str) -> Option<ModContainer> {
    if is_cable(block) {
        // A menu needs a slot: one, hidden and closed to items.
        return Some(ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| Vec::new()),
            inputs: Vec::new(),
            outputs: Vec::new(),
            insert_rules: Vec::new(),
            menu: Some("powah:energy_cable".to_owned()),
        });
    }
    if block == ORB {
        // EnergizingOrbTile: 7 slots, 0 the result (taken out), 1..6 the ingredients (put in, one each); no menu.
        return Some(ModContainer {
            slots: 7,
            faces: std::array::from_fn(|_| (0..7).collect()),
            inputs: (1..7).collect(),
            outputs: vec![0],
            insert_rules: Vec::new(),
            menu: None,
        });
    }
    let m = machine(block)?;
    let n = m.slots().len();
    let all: Vec<usize> = (0..n).collect();
    Some(ModContainer {
        slots: n,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        insert_rules: Vec::new(),
        menu: Some(m.menu().to_owned()),
    })
}

fn energy_buffer_of(cfg: common::ConfigSource<'_>, block: &str) -> Option<ModEnergyBuffer> {
    if is_cable(block) || block == ORB {
        return None;
    }
    let (capacity, transfer) = common::energy_of_in(cfg, block)?;
    // getTransferType: a generator and the creative cell only give (EXTRACT); a rod only takes; a solar panel's
    // energy is at its bottom only (isEnergyPresent: DOWN). Side config sits in front (`energy::machine_energy`).
    let m = machine(block);
    let gives_only = is_creative(block) || m.is_some_and(Mach::gives_only);
    let faces: [bool; 6] = if m == Some(Mach::Solar) { [true, false, false, false, false, false] } else { [true; 6] };
    Some(ModEnergyBuffer {
        capacity,
        // The block's own fills (no side) still go in.
        max_insert: transfer,
        max_extract: if is_rod(block) { 0 } else { transfer },
        insert_faces: if gives_only { [false; 6] } else { faces },
        extract_faces: if is_rod(block) { [false; 6] } else { faces },
    })
}

fn fluid_tanks_of(block: &str) -> Option<ModFluidTanks> {
    // MagmatorTile and ThermoTile: one 4,000 mB tank; ReactorTile: 1,000 mB.
    let size = if is_reactor(block) {
        1000
    } else if matches!(machine(block), Some(Mach::Magmator | Mach::Thermo)) {
        4000
    } else {
        return None;
    };
    let mut t = ModFluidTanks::default();
    t.tanks = vec![size];
    t.faces = std::array::from_fn(|_| vec![0]);
    t.inputs = vec![0];
    t.outputs = vec![0];
    Some(t)
}

/// Powah's manual (PowahBookItem).
const BOOK: &str = "powah:book";

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    /// ItemModelProperties' `bound` (binding cards): true once the card names a player, so the item draws its
    /// `_bound` model (`assets/powah/items/binding_card*.json`).
    fn item_model_property(&self, _host: &dyn ClientHost, event: &mut ItemModelPropertyEvent<'_>) {
        if event.property == "powah:bound" {
            event.value = items::bound(event.stack).is_some();
        }
    }

    /// ChargedSnowballEntity.onImpact: 3 damage to a blaze it hits (thrown, from its thrower; the content type deals
    /// 0 to the rest), then a lightning bolt at the bottom centre of its block. The snowball breaks as a snowball.
    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        if event.kind != "powah:charged_snowball" {
            return Flow::Continue;
        }
        if event.entity_kind == "minecraft:blaze"
            && let Some(target) = event.entity.and_then(|id| host.entity(id))
        {
            let direct = host.entity(event.projectile);
            let owner = if event.owner == 0 { None } else { host.entity(event.owner) };
            let _ = target.hurt(host, "minecraft:thrown", 3.0, direct, owner);
        }
        if let Some(level) = host.level(event.dimension) {
            let [x, y, z] = event.at.map(f64::floor);
            let _ = level.strike_lightning(host, [x + 0.5, y, z + 0.5], false);
        }
        Flow::Continue
    }

    /// `/<ns>`: the commands menu (`commands_menu.rs`), answered on the server with the player's level.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(commands_menu::command());
    }

    fn register_render_pipelines(&self, _context: &RegistrationContext, event: &mut RegisterRenderPipelinesEvent<'_>) {
        render::register_pipelines(event);
    }

    fn client_setup(&self, context: &mut dyn ClientSetupContext, _event: &mut ClientSetupEvent) {
        render::resolve_glow(&*context);
    }

    fn client_resources_reloaded(&self, context: &dyn ClientReloadHost, _event: &mut ClientResourcesReloadedEvent) {
        render::resolve_glow(context);
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        render::submit_glow(event);
        render::submit_reactor_overlay(host, event);
    }

    fn component_types(&self, _cx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.register(ComponentType::new("powah:energy"));
    }

    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        // `/<ns>` commands menu: the client's side of its channel.
        commands_menu::register_payload(r);
        // The ender network's world data (EnderNetwork's WorldSavedData), on the overworld.
        ender::register(r);
        // The Energizing Orb's recipes, read with `recipes_of_type`: Sunrise refuses a recipe file whose serializer no
        // mod registered, so the type and its serializer (the files' `type`, the same id) are declared here.
        for menu in MENUS {
            r.menu_part(menu, Menus);
            let _ = r.register_menu_screen(menu, Arc::new(screen::create));
        }
        world_gen(r, cx);
        r.register_recipe_type("powah:energizing");
        r.register_raw_recipe_serializer("powah:energizing", "powah:energizing");
        for kind in KINDS {
            let blocks = blocks_of(kind);
            let names: Vec<&str> = blocks.iter().map(String::as_str).collect();
            // Every Powah block entity ticks on both sides (Lollipop's AbstractTickableTile).
            let ty = r.block_entity_type(kind).blocks(&names).ticker_when(|_, _, _| true).build();
            r.block_entity_part(&ty, Powah).expect("powah's block entity types are native");
            match kind {
                "energy_cable" => r.block_entity_capability_before_game(&ENERGY, &ty, energy::cable_energy),
                "energizing_orb" => {}
                _ => r.block_entity_capability_before_game(&ENERGY, &ty, energy::machine_energy),
            }
            if matches!(kind, "magmator" | "thermo_generator" | "reactor") {
                r.block_entity_capability_before_game(&FLUIDS, &ty, energy::machine_fluids);
            }
            if kind != "energy_cable" {
                r.block_entity_capability_before_game(&ITEMS, &ty, energy::machine_items);
            }
        }
        for item in behaving_items() {
            let key = r.item_key(&item);
            r.item_part(key, Powah);
            if is_battery(&item) || is_cell(&item) {
                r.item_capability(&ITEM_ENERGY, &item, energy::item_energy_provider);
            }
        }
        for menu in [
            "powah:energy_cell", "powah:furnator", "powah:magmator", "powah:thermo_generator", "powah:solar_panel",
            "powah:energy_discharger", "powah:energy_hopper", "powah:player_transmitter", "powah:ender_cell", "powah:reactor",
            "powah:energy_cable",
        ] {
            r.menu_part(menu, Powah);
        }
        r.place_provider("powah:probe", Arc::new(Probe));
        // The server's fluid and heat lists, sent to each player as they log in (`player_logged_in`).
        r.payload_handlers().registrar("1").play_to_client(PayloadId(viewer::CHANNEL.into()), Some(Arc::new(ConfigPayload)));
        declare_storage(r, cx);
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        // The server's fluid and heat lists, for the client's JEI categories (the client has its own config).
        let data = viewer::config_text(host);
        if let Some(player) = host.player(event.player) {
            let _ = player.send_payload(host, &PayloadId(viewer::CHANNEL.into()), PayloadBytes(data.into_bytes()));
        }
    }

    #[cfg(feature = "jei")]
    #[subscribe]
    fn on_jei_plugins(&self, host: &mut dyn ClientHost, event: &mut jei::RegisterJeiPluginsEvent) {
        event.register(Arc::new(viewer::Plugin::new(host)));
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        viewer::clear_config();
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        probe_energy_items(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        ensure_tables(host);
        let creative = host.local_player().and_then(|p| p.is_creative(&*host)).unwrap_or(false);
        CLIENT_CREATIVE.store(creative, Ordering::Relaxed);
    }

    /// After the world's last save: the ender network is read again from the world next time it opens.
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        ender::forget();
    }

    fn level_tick_pre(&self, host: HostSide, _event: &mut LevelTickPreEvent) {
        if let HostSide::Server(host) = host {
            ender::load(host);
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            machines::level_pass(host, event.level);
            ender::flush(host);
        }
    }

    /// The end of each server tick, after every level and before that tick's saves: the ender network to the
    /// overworld's attachment if it changed.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            ender::flush(host);
            machines::SERVER_TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        if let HostSide::Server(host) = host {
            put_back(host, event.player);
            machines::player_pass(host, event.player);
        }
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(level) = here(host) else { return Flow::Continue };
        let block = state_name(host, event.state);
        if !block.starts_with("powah:") {
            // Anything placed beside a cable may take or give energy now.
            for d in 0..6 {
                let p = step(pos, d);
                if is_cable(&block_name(host, level, p)) {
                    machines::mark_dirty(host.dimension(), p);
                }
            }
            return Flow::Continue;
        }
        let player = event.placer.and_then(|e| e.uuid(host)).and_then(|u| host.player(u));
        if is_reactor(&block) {
            let Some(player) = player else { return Flow::Continue };
            let flow = reactor::placed(host, player, level, pos, &block);
            if flow == Flow::Cancel {
                give_back(host, player, &block);
            }
            return flow;
        }
        if machine(&block) == Some(Mach::Hopper) {
            // EnergyHopperBlock (Facing.ALL, isValidPosition): the nearest looking direction with an inventory
            // that holds no energy; none, and it isn't placed.
            let rot = event.placer.and_then(|e| e.rotation(host)).unwrap_or([0.0, 0.0]);
            let face = looking_order(rot[0], rot[1]).into_iter().find(|&d| {
                let there = step(pos, d);
                let side = Some(DIRS[opposite(d)]);
                level.capability(host, &ITEMS, there, side).is_some() && level.capability(host, &ENERGY, there, side).is_none()
            });
            let placed = {
                let states = host.block_states();
                event.state.property(&states, "facing").ok().flatten().and_then(|f| FACE_NAMES.iter().position(|n| *n == f))
            };
            match face {
                // `state_for_placement` already faced it, unless the inventory it chose holds energy. The block isn't
                // in the level yet: its first tick turns it then.
                Some(d) if placed == Some(d) => {}
                Some(d) => machines::face_later(host.dimension(), pos, d),
                None => {
                    if let Some(player) = player {
                        give_back(host, player, &block);
                    }
                    return Flow::Cancel;
                }
            }
        }
        if matches!(machine(&block), Some(Mach::EnderCell | Mach::EnderGate))
            && let Some(player) = player
        {
            // AbstractEnderTile.onPlaced: its placer owns it.
            let name = player.name(host).unwrap_or_default().to_owned();
            let dim = host.dimension().to_owned();
            OWNERS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert((dim, pos), (player.uuid(), name));
        }
        let dim = host.dimension().to_owned();
        for d in 0..6 {
            machines::mark_dirty(&dim, step(pos, d));
        }
        machines::mark_dirty(&dim, pos);
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(level) = here(host) else { return Flow::Continue };
        let block = state_name(host, event.state);
        if is_reactor(&block) {
            reactor::broken(host, level, event.pos, &block);
        }
        if is_cable(&block) || machine(&block).is_some() {
            let dim = host.dimension().to_owned();
            for d in 0..6 {
                machines::mark_dirty(&dim, step(event.pos, d));
            }
            machines::forget_sides(&dim, event.pos);
            energy::set_sated(&dim, event.pos, false);
        }
        Flow::Continue
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        // keepStorable: a machine's item keeps its energy and settings (the creative cell, the ender blocks and the
        // reactor keep none).
        let Some(block) = level.state_block(event.state).map(str::to_owned) else { return Flow::Continue };
        let Some(m) = machine(&block) else { return Flow::Continue };
        if is_creative(&block) || matches!(m, Mach::EnderCell | Mach::EnderGate | Mach::Reactor) {
            return Flow::Continue;
        }
        // The broken machine's own saved data: lent as it was, or read from the block entity still in the level.
        let Some(saved) = event.block_entity_data.cloned().or_else(|| event.block_entity.and_then(|e| level.block_entity_data(e))) else {
            return Flow::Continue;
        };
        let kind = kind_tier(&block).map_or("", |(k, _)| k);
        let mut data = Compound::new();
        data.insert(java("id"), Tag::String(java(&format!("powah:{kind}"))));
        for k in ["energy", "side_transfer_type", "redstone_mode"] {
            if let Some(v) = saved.get(&java(k)) {
                data.insert(java(k), v.clone());
            }
        }
        if data.len() == 1 {
            return Flow::Continue;
        }
        let tables = TABLES.read().unwrap_or_else(|e| e.into_inner());
        // Dev 7cfdf81: the prepared drops are a view; each matching stack is projected, given the data and set back.
        for i in 0..event.drops.len() {
            let Some(mut d) = event.drops.get_mut(i) else { continue };
            let Some(mut stack) = d.stack().and_then(|s| s.project()) else { continue };
            let id = tables.as_ref().and_then(|t| t.ids.get(&stack.item()).cloned());
            if id.as_deref() == Some(block.as_str()) && stack.count() == 1 {
                let _ = stack.set(&energy::BlockEntityData, data.clone());
                let _ = d.set_stack(stack);
            }
        }
        Flow::Continue
    }






}

/// Items taken out of a hand to correct the client's count, by player: (the place, what, the game time taken).
static HELD_BACK: Mutex<Option<HashMap<u128, (ItemPlace, ItemResource, i64)>>> = Mutex::new(None);

/// A refused placement leaves the item in the server's hand, but the client predicted it gone, and a slot the server
/// doesn't change is never sent again. So one is taken out now and put back at the player's next tick
/// (`put_back`): the client is sent both counts and ends on the true one.
fn give_back(host: &mut dyn ServerHost, player: PlayerRef, _item: &str) {
    // Test switch (config/powah/no-give-back): leave the hand alone, to see whether the game itself resends the
    // slot after a server-only `entity_place` cancel.
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| host.config_dir().join("powah").join("no-give-back").exists()) {
        return;
    }
    let hand = held_place(host, player, Hand::Main);
    let Some(res) = hand.resource(host) else { return };
    let now = player.level(host).and_then(|l| l.game_time(host)).unwrap_or(0);
    let took = host.transaction(|host, tx| if hand.extract(host, tx, &res, 1).unwrap_or(0) == 1 { Ok(()) } else { Err(()) });
    if took.is_ok() {
        HELD_BACK.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(player.uuid(), (hand, res, now));
    }
}

/// The item `give_back` took, back where it was (else in the inventory, else at the player's feet), a tick later.
pub(crate) fn put_back(host: &mut dyn ServerHost, player: PlayerRef) {
    let now = player.level(host).and_then(|l| l.game_time(host)).unwrap_or(0);
    let due = {
        let mut g = HELD_BACK.lock().unwrap_or_else(|e| e.into_inner());
        let Some(m) = g.as_mut() else { return };
        match m.get(&player.uuid()) {
            Some((_, _, at)) if *at < now => m.remove(&player.uuid()),
            _ => None,
        }
    };
    let Some((place, res, _)) = due else { return };
    let went = host.transaction(|host, tx| Ok::<u32, ()>(place.insert(host, tx, &res, 1).unwrap_or(0))).unwrap_or(0);
    if went == 0 {
        let hand = ItemPlace::PlayerHand { player: player.uuid(), hand: Hand::Main };
        let _ = host.transaction(|host, tx| Ok::<u32, ()>(hand.insert(host, tx, &res, 1).unwrap_or(0)));
    }
}

fn player_level(host: &dyn Host, uuid: u128) -> Option<(PlayerRef, LevelRef)> {
    let p = host.player(uuid)?;
    Some((p, p.level(host)?))
}

/// Using a Powah block, with or without an item.
fn use_block(host: &mut dyn ServerHost, click: &BlockClick<'_>, with_item: bool) -> Option<InteractionResult> {
    let (player, level) = player_level(host, click.player)?;
    let pos = click.pos;
    let block = block_name(host, level, pos);
    let held = click.stack.cloned();
    let held_id = held.as_ref().map(|s| s.item().id(host).unwrap_or_default().to_owned()).unwrap_or_default();
    if with_item && held_id == items::WRENCH && !sneaking(host, player) {
        if let Some(r) = items::wrench_on(host, click, held.as_ref()?) {
            return Some(r);
        }
    }
    if is_cable(&block) {
        // CableBlock.onBlockActivated: on an arm that reaches energy its screen opens for that side; anywhere else,
        // nothing.
        let entity = host.block_entity(level, pos)?;
        let data = entity.data(host)?;
        let joined = energy::energy_sides(&data);
        let Some(s) = items::cable_hit_side(&click.hit, pos).filter(|s| joined[*s]) else {
            return Some(InteractionResult::Fail);
        };
        let mut c = Compound::new();
        c.insert(java("hz_menu_side"), Tag::Int(s as i32));
        let _ = entity.merge_data(host, c);
        machines::mark_dirty(host.dimension(), pos);
        let _ = player.open_menu(host, entity);
        return Some(InteractionResult::Success);
    }
    if with_item && matches!(machine(&block), Some(Mach::Magmator | Mach::Thermo | Mach::Reactor)) {
        // FluidUtil.interactWithFluidHandler: a bucket in or out of the tank, through the fork's FLUIDS and
        // ITEM_FLUIDS (the hand's bucket).
        let face = DIRS.iter().position(|d| step([0, 0, 0], dir_index(*d)) == click.hit.face).map(|i| DIRS[i]);
        let hand = ItemPlace::PlayerHand { player: player.uuid(), hand: click.hand };
        if let (Some(bucket), Some(tank)) = (hand.capability(host, &ITEM_FLUIDS), level.capability(host, &FLUIDS, pos, face)) {
            let moved = host.transaction(|host, tx| move_resources(host, &bucket, &tank, |_| true, 1000, Some(tx))).unwrap_or(0);
            let moved = if moved > 0 {
                moved
            } else {
                host.transaction(|host, tx| move_resources(host, &tank, &bucket, |_| true, 1000, Some(tx))).unwrap_or(0)
            };
            if moved > 0 {
                return Some(InteractionResult::Success);
            }
        }
    }
    if block == ORB {
        return orb::use_orb(host, level, pos, player, click.hand);
    }
    if with_item {
        // Anything else in hand: the block's screen opens (useWithoutItem).
        return None;
    }
    let mut at = pos;
    if is_reactor(&block) {
        // ReactorBlock.onBlockActivated: a part opens the core's screen.
        at = reactor::core_of(host, level, pos);
    }
    if machine(&block).is_some() {
        let entity = host.block_entity(level, at)?;
        return match player.open_menu(host, entity) {
            Ok(true) => Some(InteractionResult::Success),
            _ => None,
        };
    }
    None
}

#[mod_api::sunrise_part]
impl BlockPart for Powah {
    /// Lollipop's `AbstractBlock.onBlockActivated` answers `SUCCESS` on the client too (the hand swings and nothing
    /// is placed); the server decides what happens.
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => use_block(host, event.click, true),
            _ => Some(InteractionResult::Success),
        }
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => use_block(host, event.click, false),
            _ => Some(InteractionResult::Success),
        }
    }

    fn neighbor_changed(&self, _level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        machines::mark_dirty(event.dimension.key().id(), pos);
    }

    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        // A state from the placer's look and clicked face: both sides answer it alike.
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let block = level.state_block(event.state)?.to_owned();
        let (kind, _) = kind_tier(&block).or_else(|| (block == ORB).then_some(("energizing_orb", None)))?;
        let c = event.context;
        let (yaw, pitch) = placer_look(c);
        let facing = match kind {
            // Facing.HORIZONTAL with isPlacerFacing: towards the placer.
            "furnator" | "magmator" | "energy_discharger" => {
                let y = yaw.rem_euclid(360.0);
                let looking = if !(45.0..315.0).contains(&y) {
                    3
                } else if y < 135.0 {
                    4
                } else if y < 225.0 {
                    2
                } else {
                    5
                };
                opposite(looking)
            }
            // EnergyHopperBlock (Facing.ALL, isValidPosition): the nearest looking direction with an inventory
            // there; none, and it isn't placed (on both sides, so the client keeps the item too). `entity_place`
            // then skips an inventory that holds energy (Energy.isPresent), which the level can't be asked here.
            "energy_hopper" => {
                let pos = [c.pos.x, c.pos.y, c.pos.z];
                let valid = |d: usize| level.has_item_capability(step(pos, d), Some(DIRS[opposite(d)])) == Some(true);
                match looking_order(yaw, pitch).into_iter().find(|d| valid(*d)) {
                    Some(d) => d,
                    None => return Some(None),
                }
            }
            // Facing.ALL: the nearest looking direction.
            "ender_gate" | "energizing_rod" | "energizing_orb" => nearest_looking(yaw, pitch),
            "reactor" => return Some(level.state_with_property(event.state, "core", "true")),
            _ => return None,
        };
        Some(level.state_with_property(event.state, "facing", FACE_NAMES[facing]))
    }
}

/// The placer's look (yaw, pitch): a player's own; a directional placement (DirectionalPlaceContext, no player) looks
/// along its direction, so the horizontal and nearest looking directions below answer that direction as vanilla's do.
fn placer_look(c: &PlacementContext) -> (f32, f32) {
    match c.source {
        PlacementSource::Player { yaw, pitch, .. } => (yaw, pitch),
        PlacementSource::Directional { direction } => match direction {
            Direction::South => (0.0, 0.0),
            Direction::West => (90.0, 0.0),
            Direction::East => (270.0, 0.0),
            Direction::Up => (180.0, -90.0),
            Direction::Down => (180.0, 90.0),
            _ => (180.0, 0.0),
        },
        _ => (0.0, 0.0),
    }
}

fn look_vector(yaw: f32, pitch: f32) -> [f32; 3] {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// Direction.getNearestLookingDirections: the six directions, nearest to the look first.
fn looking_order(yaw: f32, pitch: f32) -> [usize; 6] {
    let look = look_vector(yaw, pitch);
    let dirs: [[f32; 3]; 6] = [[0.0, -1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let dot = |d: usize| dirs[d][0] * look[0] + dirs[d][1] * look[1] + dirs[d][2] * look[2];
    let mut order = [0usize, 1, 2, 3, 4, 5];
    order.sort_by(|a, b| dot(*b).total_cmp(&dot(*a)));
    order
}

/// Direction.getNearestLookingDirection.
fn nearest_looking(yaw: f32, pitch: f32) -> usize {
    let look = look_vector(yaw, pitch);
    let dirs: [[f32; 3]; 6] = [[0.0, -1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let dot = |d: usize| dirs[d][0] * look[0] + dirs[d][1] * look[1] + dirs[d][2] * look[2];
    (0..6).max_by(|a, b| dot(*a).total_cmp(&dot(*b))).unwrap_or(0)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Powah {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        be_tick(event);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(render::update_tag(event.entity.nbt()))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::submit(host, event);
    }


    fn block_entity_render_bounding_box(&self, host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        render::bounds(host, event.block, event.entity.nbt(), event.bounds);
    }

}

#[mod_api::sunrise_part]
impl MenuPart for Powah {
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        // The machine's own slots only: the player's inventory slots are asked too (`MenuContainer::Player`), by
        // their own numbers, and take anything.
        if event.container != MenuContainer::Main {
            return;
        }
        if !slot_takes(event.menu, event.slot, event.stack) {
            event.may_place = false;
        }
        if event.menu == "powah:ender_cell" || event.menu == "powah:player_transmitter" {
            event.max_stack = event.max_stack.min(1);
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Powah {
    /// ReactorItem: fewer than 36 in hand (outside creative) places nothing, asked on both sides in Java, so the client
    /// never predicts the item gone. Here the client refuses it; the server's `entity_place` (`reactor::placed`) still
    /// decides, sends the "not enough blocks" message and checks the room.
    fn placement_context(&self, level: LevelSide, event: &mut PlacementContextEvent<'_>) -> Option<Option<PlacementContext>> {
        // A level host can't read item ids or game modes: the client's tables and its last tick answer them.
        let LevelSide::Client(_) = level else { return None };
        if event.stack.count() >= 36 || CLIENT_CREATIVE.load(Ordering::Relaxed) {
            return None;
        }
        let g = TABLES.read().unwrap_or_else(|e| e.into_inner());
        let id = g.as_ref()?.ids.get(&event.stack.item())?;
        is_reactor(id).then_some(None)
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            // PowahBookItem: the book opens Powah's manual on the client (the W guide here) and answers SUCCESS.
            HostSide::Server(host) if event.stack.item().id(&*host) == Some(BOOK) => Some(InteractionResult::Success),
            HostSide::Server(host) => items::use_item(host, event.stack, event.hand),
            HostSide::Client(host) if event.stack.item().id(&*host) == Some(BOOK) => {
                #[allow(unused_mut)]
                let mut opened = false;
                mod_api::if_installed!(host, guideme, {
                    opened = guideme::api::open_page("powah", None);
                });
                if !opened {
                    // GuideME's lang files aren't there without it, so the line is in English.
                    let _ = host.chat_line(Text::literal("Install GuideME to read the Powah manual."));
                }
                Some(InteractionResult::Success)
            }
            HostSide::Client(_) => None,
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        items::tooltip(host, event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push(line);
        }
    }

    fn item_bar(&self, host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        items::item_bar(host, event.stack, event.bar);
    }

    fn item_interact_mob(&self, host: HostSide, event: &mut ItemInteractMobEvent<'_>) -> Option<InteractionResult> {
        // Server-side as before: `Some(true)` owns the click and swings, `Some(false)` owns it without a swing.
        let HostSide::Server(host) = host else { return None };
        items::interact_mob(host, event.entity, event.kind, event.stack)
            .map(|swing| if swing { InteractionResult::SuccessServer } else { InteractionResult::Consume })
    }
}

/// Powah's menus' Part: the machines' buttons, on the server. Their screens are the client's, one per opening
/// (`screen::create`, registered for each of `MENUS`).
pub(crate) struct Menus;

/// Powah's menu types (`data/powah/sunrise/menu/*.json`).
pub(crate) const MENUS: [&str; 11] = [
    "powah:ender_cell",
    "powah:energy_cable",
    "powah:energy_cell",
    "powah:energy_discharger",
    "powah:energy_hopper",
    "powah:furnator",
    "powah:magmator",
    "powah:player_transmitter",
    "powah:reactor",
    "powah:solar_panel",
    "powah:thermo_generator",
];


fn be_tick(event: &mut BlockEntityTickEvent<'_>) {
    // An idle cable has nothing to do (Java's cable holds no energy; inserts pass through at once): once its joins,
    // menu data and visuals are set, only a neighbour change, its menu or the wrench (each marks it dirty) wakes it.
    // This skips the copy of its fields every tick (the performance budget: 0.1 ms a tick for the whole mod).
    let idle = event.subject.with_view(|v| {
        (v.id() == CABLE_TYPE
            && v.data_slots().len() >= machines::DATA_SLOTS
            && v.nbt().contains_key(cable_key(0))
            && matches!(v.nbt().get(cable_key(1)), Some(Tag::Long(_))))
        .then(|| v.position())
    });
    if let Some(Some(pos)) = idle
        && !machines::is_dirty(event.subject.host().dimension(), pos)
    {
        return;
    }
    let at = event.subject.with_view(|view| (view.level(), view.position()));
    // Written back only where something changed (each write is a new revision clients may redraw for).
    tick_on_fields_then(&mut event.subject, tick, |host, pos, fields| {
        if let Some(level) = here(host) {
            let block = block_name(host, level, pos);
            render::sync_visuals(host, pos, &block, fields);
        }
    });
    // Then its moves, as Lollipop's postTick, on what the tick just wrote.
    if let Some((level, pos)) = at {
        machines::run_job(event.subject.host(), level, pos);
    }
}

/// The cable's block entity type, and the two keys its idle check reads (`hz_sides`, `hz_vis`), made once.
const CABLE_TYPE: &str = "powah:energy_cable";
fn cable_key(i: usize) -> &'static JavaString {
    static KEYS: OnceLock<[JavaString; 2]> = OnceLock::new();
    &KEYS.get_or_init(|| [java("hz_sides"), java("hz_vis")])[i]
}

/// Each tick of a Powah block entity, on a copy of its fields: true to keep what it changed (`tick_on_fields`
/// writes that back), false when its level can't be read, which leaves the entity as it was.
fn tick(host: &mut dyn ServerHost, pos: Pos, id: &str, fields: &mut Fields) -> bool {
    ensure_tables(host);
    // Owners wait here only between an ender block's placement and its first tick: no key is built otherwise.
    if let Some((owner, name)) = OWNERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .filter(|m| !m.is_empty())
        .and_then(|m| m.remove(&(host.dimension().to_owned(), pos)))
        && ender::owner(&fields.nbt).is_none()
    {
        fields.nbt.insert(java("owner_id"), uuid_tag(owner));
        fields.nbt.insert(java("owner_name"), Tag::String(java(&name)));
    }
    machines::tick(host, pos, id, fields);
    // The visuals' sync runs after, only when the tick changed something (`tick_on_fields_then`).
    here(host).is_some()
}

#[mod_api::sunrise_part]
impl MenuPart for Menus {
    /// Every id of a block's menu reaches `menu_button`, which checks its own ids, as every `clickMenuButton` reached
    /// the Java menu. Main drops a button id its menu's owner doesn't accept.
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.block.is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        // Checked here, on the server: the player's level, the block still there and theirs to reach. Dev 7cfdf81: the
        // menu's block entity is a scope; its fields are worked on as a copy and written back where they changed.
        let (Some(pos), player, id) = (event.context.pos, event.context.player, event.context.id) else { return };
        common::tick_on_fields(&mut event.subject, |host, _, _, e| {
            let Some((_, level)) = player_level(host, player) else { return false };
            let block = block_name(host, level, pos);
            if !block.starts_with("powah:") {
                return false;
            }
            screen::button(host, &block, e, id);
            if is_cable(&block) {
                machines::mark_dirty(host.dimension(), pos);
            }
            true
        });
    }
}

/// WorldGen.gen / Features (Forge's BiomeLoadingEvent): with oreGen on, the three uraninite ores in every overworld
/// biome, and dry ice in the taiga, icy and extreme hills ones (1.16's categories, by their 26.3 tags and biomes).
/// Each ore is a placed feature per config chance (`powah:uraninite_ore/6` places 6 veins a chunk), so the chances in
/// general_common.toml apply as in Java.
fn world_gen(r: &mut dyn Registrar, cx: &RegistrationContext) {
    let g = common::world_gen(cx);
    if !g.ore_gen {
        return;
    }
    let ores = BiomeModifier {
        biomes: vec!["#minecraft:is_overworld".into()],
        operation: BiomeModifierOperation::AddFeatures {
            features: vec![
                format!("powah:uraninite_ore_poor/{}", g.poor),
                format!("powah:uraninite_ore/{}", g.ore),
                format!("powah:uraninite_ore_dense/{}", g.dense),
            ],
            step: "underground_ores".into(),
        },
    };
    let dry_ice = BiomeModifier {
        // One holder set: a list may hold ids or one tag, not both, so Java's biomes are the tag
        // `powah:dry_ice_biomes` (tools/sunrise_extras.py).
        biomes: vec!["#powah:dry_ice_biomes".into()],
        operation: BiomeModifierOperation::AddFeatures {
            features: vec![format!("powah:dry_ice/{}", g.dry_ice)],
            step: "underground_ores".into(),
        },
    };
    for (path, m) in [("uraninite_ores", ores), ("dry_ice", dry_ice)] {
        if let Err(e) = r.declare_biome_modifier(path, m) {
            eprintln!("powah: biome modifier {path} refused: {e:?}");
        }
    }
}
