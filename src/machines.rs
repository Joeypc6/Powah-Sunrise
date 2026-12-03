//! The machines' ticks (EnergyCellTile, FurnatorTile, MagmatorTile, ThermoTile, SolarTile, EnergyDischargerTile,
//! EnergyHopperTile, PlayerTransmitterTile, EnderCellTile, EnderGateTile, ReactorTile, CableTile).
//!
//! Each tick does what the machine does to itself (generation, fuel, the reactor, the cable's joins, the screen's
//! data) on a copy of its fields; once they are written back, its moves run in the same tick (`run_job`, Lollipop's
//! postTick) through the game's capabilities: giving by its sides, charging and draining items, the hopper's
//! charging. The transmitter sets energy aside for its player's tick (`player_pass`).

use crate::common::*;
use crate::energy;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

// Menu data slots: what the screen reads (16 bits each, so ints go in two).
pub(crate) const D_ENERGY: usize = 0; // and 1
pub(crate) const D_CAPACITY: usize = 2; // and 3
pub(crate) const D_TRANSFER: usize = 4; // and 5
pub(crate) const D_SIDES: usize = 6; // 6 sides
pub(crate) const D_REDSTONE: usize = 12;
pub(crate) const D_CREATIVE: usize = 13;
pub(crate) const D_GENERATION: usize = 14; // and 15: what a thermo generator makes now
pub(crate) const D_FUEL: usize = 16; // and 17: the furnator's carbon, the magmator's buffer
pub(crate) const D_FUEL_MAX: usize = 18; // and 19
pub(crate) const D_BURNING: usize = 20;
pub(crate) const D_FLUID: usize = 21; // 0 none, 1 water, 2 lava, 3 another
pub(crate) const D_FLUID_AMOUNT: usize = 22;
pub(crate) const D_SKY: usize = 23;
pub(crate) const D_CHANNEL: usize = 24; // the ender channel; the cable screen's side
pub(crate) const D_CHANNELS: usize = 25;
pub(crate) const D_R_FUEL: usize = 26; // fuel, carbon, redstone, solid coolant, temperature: value and max, wide
pub(crate) const D_R_GEN_MODE: usize = 46;
pub(crate) const D_R_PART: usize = 47;
pub(crate) const D_R_SOLID_TEMP: usize = 48; // ReactorTile.solidCoolantTemp, for the coolant gauge's tooltip
pub(crate) const D_R_RUNNING: usize = 49; // ReactorTile.running: calcConsumption is 0 while it isn't
pub(crate) const DATA_SLOTS: usize = 50;

pub(crate) fn put_wide(data: &mut [i32], at: usize, v: i32) {
    data[at] = v & 0xFFFF;
    data[at + 1] = (v >> 16) & 0xFFFF;
}

pub(crate) fn wide(data: &[i32], at: usize) -> i32 {
    (data[at] & 0xFFFF) | ((data[at + 1] & 0xFFFF) << 16)
}

// ---- What a machine does after its tick, and the level's end of tick

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Job {
    /// Charge slots `from..to`, then give by the sides; `powered` by the redstone mode.
    /// `filled`: the item slots that held something at the tick (a bit per slot), so empty ones cost nothing.
    Store { from: usize, to: usize, powered: bool, filled: u32 },
    /// Generators: charge slot 0, then give (whatever the redstone says, postTick's last line).
    Generator { filled: u32 },
    Discharger { powered: bool, filled: u32 },
    Hopper { facing: usize },
    Reactor { filled: u32 },
}

#[derive(Default)]
pub(crate) struct Pending {
    /// (dimension, pos) -> what to do there.
    jobs: HashMap<(String, Pos), Job>,
    /// Blocks whose neighbours changed, with the server tick: a cable's joins and a machine's energy sides are worked
    /// out again on its next tick. Entries older than two ticks (positions that hold no Powah block) are dropped.
    dirty: HashMap<(String, Pos), u64>,
    /// Blocks to take away at the level's end of tick (a hook amid a block's own change can't set blocks), if the
    /// named block is still there.
    removals: Vec<(String, Pos, String)>,
    /// Each transmitter's energy set aside for its player this tick: (dimension, transmitter) -> (player, FE).
    pools: HashMap<(String, Pos), (u128, i32)>,
    /// What the player's tick gave out of each pool since the transmitter's last tick.
    used: HashMap<(String, Pos), i32>,
    /// Hoppers placed this tick and the facing `entity_place` chose for them.
    facings: HashMap<(String, Pos), usize>,
    /// Each machine's sides that had an energy neighbour, and the server tick that was checked (see `energy_sides_of`).
    side_masks: HashMap<(String, Pos), (u8, u64)>,
}

/// The server's tick count, for the side masks' age.
pub(crate) static SERVER_TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A bit per item slot that holds something.
fn filled_slots(e: &Fields) -> u32 {
    e.items.iter().take(32).enumerate().fold(0, |m, (i, s)| if s.is_some() { m | 1 << i } else { m })
}

/// The sides of the machine at `pos` (out of `wanted`) with an energy neighbour, as `check(side)` answers. Asked again
/// when a neighbour changed (`mark_dirty`) or every 40 ticks (another mod's block may gain or lose its capability in
/// place); otherwise the last answer, so an idle machine doesn't resolve six capabilities a tick.
pub(crate) fn energy_sides_of(dim: &str, pos: Pos, wanted: u8, mut check: impl FnMut(usize) -> bool) -> u8 {
    let now = SERVER_TICKS.load(std::sync::atomic::Ordering::Relaxed);
    let key = (dim.to_owned(), pos);
    let cached = with(|p| {
        let dirty = !p.dirty.is_empty() && p.dirty.remove(&key).is_some();
        match p.side_masks.get(&key) {
            Some(&(m, at)) if !dirty && now.saturating_sub(at) < 40 => Some(m),
            _ => None,
        }
    });
    if let Some(m) = cached {
        return m & wanted;
    }
    let mut m = 0u8;
    for d in 0..6 {
        if wanted & (1 << d) != 0 && check(d) {
            m |= 1 << d;
        }
    }
    with(|p| p.side_masks.insert(key, (m, now)));
    m
}

/// A machine broken or replaced: its side mask goes.
pub(crate) fn forget_sides(dim: &str, pos: Pos) {
    with(|p| p.side_masks.remove(&(dim.to_owned(), pos)));
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Pending) -> T) -> T {
    let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Pending::default))
}

fn job(host: &dyn Host, pos: Pos, j: Job) {
    let dim = host.dimension().to_owned();
    with(|p| p.jobs.insert((dim, pos), j));
}

pub(crate) fn mark_dirty(dim: &str, pos: Pos) {
    let now = SERVER_TICKS.load(std::sync::atomic::Ordering::Relaxed);
    with(|p| p.dirty.insert((dim.to_owned(), pos), now));
    // A cable's joins, sides or redstone mode may change: its network's ends are worked out again.
    energy::forget_networks();
    // A side setting can change the provider answer without a block-state change.
    energy::forget_cap_cache();
    // A neighbour changed (maybe replaced by another mod's block): what is known of the blocks round it goes.
    for d in 0..6 {
        energy::set_sated(dim, step(pos, d), false);
    }
}

/// Whether the cable at `pos` waits for its joins to be worked out again (no allocation while none waits).
pub(crate) fn is_dirty(dim: &str, pos: Pos) -> bool {
    with(|p| !p.dirty.is_empty() && p.dirty.contains_key(&(dim.to_owned(), pos)))
}

pub(crate) fn face_later(dim: &str, pos: Pos, d: usize) {
    with(|p| p.facings.insert((dim.to_owned(), pos), d));
}

pub(crate) fn remove_later(dim: &str, pos: Pos, block: &str) {
    with(|p| p.removals.push((dim.to_owned(), pos, block.to_owned())));
}

/// `player_tick_post` on the server: the transmitters charging this player (PlayerTransmitterTile), then each
/// charging battery the player carries (Energy.chargeInventory). Player places are read at the player's own tick.
pub(crate) fn player_pass(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    let pools: Vec<((String, Pos), i32)> = with(|p| {
        p.pools
            .iter()
            .filter(|(_, (who, _))| *who == uuid)
            .map(|(k, (_, n))| (k.clone(), *n - p.used.get(k).copied().unwrap_or(0)))
            .collect()
    });
    for ((dim, pos), avail) in pools {
        let Some(level) = host.level(&dim) else { continue };
        let block = block_name(host, level, pos);
        let speed = charging_speed(host, "player_transmitter", &block);
        let given = energy::transmit(host, uuid, avail.max(0).unsigned_abs(), speed);
        if given > 0 {
            with(|p| *p.used.entry((dim, pos)).or_insert(0) += given as i32);
        }
    }
    for place in energy::player_places(uuid) {
        let Some(stack) = place.with_stack(host, |s| s.project()).flatten() else { continue };
        let item = stack.item().id(host).unwrap_or_default().to_owned();
        if is_battery(&item)
            && crate::items::charging(&stack)
            && let Some((_, transfer)) = battery_values(host, &item)
        {
            energy::battery_charge(host, uuid, place, transfer.max(0).unsigned_abs());
        }
    }
}

/// Lollipop's `postTick`, right after a machine's own tick: its moves (charging its slots, giving by its sides, the
/// hopper, the reactor), in the same tick as Java. Sunrise lends a ticking block entity's own capabilities to its tick.
pub(crate) fn run_job(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let dim = host.dimension().to_owned();
    let Some(j) = with(|p| p.jobs.remove(&(dim, pos))) else { return };
    let block = block_name(host, level, pos);
    let Some((_, transfer)) = energy_of(host, &block) else { return };
    let transfer = transfer.max(0).unsigned_abs();
    let Some(data) = host.block_entity(level, pos).and_then(|e| e.data(host)) else { return };
    match j {
        Job::Store { from, to, powered, filled } => {
            if powered {
                energy::charge_slots(host, level, pos, from, to, transfer, filled);
                energy::give_by_sides(host, level, pos, &block, &data, transfer);
            }
        }
        Job::Generator { filled } => {
            energy::charge_slots(host, level, pos, 0, 1, transfer, filled);
            energy::give_by_sides(host, level, pos, &block, &data, transfer);
        }
        Job::Discharger { powered, filled } => {
            if powered {
                energy::discharge_slots(host, level, pos, 7, transfer, filled);
            }
            energy::give_by_sides(host, level, pos, &block, &data, transfer);
        }
        Job::Hopper { facing } => {
            let speed = charging_speed(host, "energy_hopper", &block);
            energy::hopper_charge(host, level, pos, facing, speed);
        }
        Job::Reactor { filled } => {
            energy::charge_slots(host, level, pos, 0, 1, transfer, filled);
            energy::reactor_give(host, level, pos, &data, &block, transfer);
        }
    }
}

/// `level_tick_post` on the server: the queued removals (a hook amid a block's own change can't set blocks).
pub(crate) fn level_pass(host: &mut dyn ServerHost, level: LevelRef) {
    let now = SERVER_TICKS.load(std::sync::atomic::Ordering::Relaxed);
    with(|p| {
        if !p.dirty.is_empty() {
            p.dirty.retain(|_, at| now.saturating_sub(*at) < 2);
        }
    });
    let dim = host.dimension().to_owned();
    let removals = with(|p| {
        let (now, later): (Vec<_>, Vec<_>) = p.removals.drain(..).partition(|(d, _, _)| *d == dim);
        p.removals = later;
        now
    });
    if removals.is_empty() {
        return;
    }
    let Some(air) = host.block_state_id("minecraft:air") else { return };
    for (_, p, b) in removals {
        crate::reactor::removed(&dim, p);
        if block_name(host, level, p) == b {
            let _ = level.set_block(host, p, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
    }
}

fn charging_speed(host: &dyn Host, file: &str, block: &str) -> u32 {
    let t = TIERS[tier_of(block)];
    config_int(host, file, &format!("Charging_Speed.{t}ChargingSpeed"), 0).unsigned_abs()
}

// ---- The block entity's tick

/// What a block entity is told at its tick: its block, position and fields.
pub(crate) fn tick(host: &mut dyn ServerHost, pos: Pos, id: &str, e: &mut Fields) {
    let Some(level) = here(host) else { return };
    let block = block_name(host, level, pos);
    if block == ORB {
        crate::orb::orb_tick(host, pos, e);
        return;
    }
    if is_rod(&block) {
        crate::orb::rod_tick(host, level, pos, &block, e);
        return;
    }
    let _ = id;
    let Some((cap, _)) = energy_of(host, &block) else { return };
    if is_cable(&block) {
        cable_tick(host, level, pos, &block, e);
        return;
    }
    if is_creative(&block) {
        set_i(&mut e.nbt, "energy", cap);
    }
    // Give-only, or full: takes nothing until energy leaves it (see `energy::takes_nothing`).
    let sated = transfer_type(&block) == Transfer::Extract || (cap > 0 && energy(&e.nbt) >= cap);
    energy::set_sated(host.dimension(), pos, sated);
    let powered = check_redstone(host, level, &e.nbt, pos);
    match machine(&block) {
        Some(Mach::Cell) => {
            let filled = filled_slots(e) & 0b11;
            if powered && (filled != 0 || energy::can_push(host, level, pos, &block, &e.nbt)) {
                job(host, pos, Job::Store { from: 0, to: 2, powered, filled });
            }
        }
        Some(Mach::Hopper) => {
            if let Some(d) = with(|p| p.facings.remove(&(host.dimension().to_owned(), pos))) {
                set_prop(host, pos, "facing", FACE_NAMES[d], 3);
            }
            if powered
                && let Some(f) = level.block_property(host, pos, "facing").and_then(|f| FACE_NAMES.iter().position(|n| *n == f))
            {
                job(host, pos, Job::Hopper { facing: f });
            }
        }
        Some(Mach::Transmitter) => {
            // The energy for the player is set aside here, out of the transmitter's own buffer, and given at the
            // player's tick (in whatever dimension they are, with a dimensional card); what is left goes back.
            let key = (host.dimension().to_owned(), pos);
            let used = with(|p| p.used.remove(&key)).unwrap_or(0);
            let mut pool = (get_i(&e.nbt, "hz_pool", 0) - used).max(0);
            let mut stored = energy(&e.nbt);
            let target = transmitter_target(host, &block, e).filter(|_| powered);
            match target {
                Some(player) => {
                    let speed = charging_speed(host, "player_transmitter", &block) as i32;
                    let top = (speed.saturating_mul(4) - pool).max(0).min(stored);
                    stored -= top;
                    pool += top;
                    with(|p| p.pools.insert(key, (player, pool)));
                }
                None => {
                    stored = (stored + pool).min(cap);
                    pool = 0;
                    with(|p| p.pools.remove(&key));
                }
            }
            set_i(&mut e.nbt, "energy", stored);
            set_i(&mut e.nbt, "hz_pool", pool);
        }
        Some(m @ (Mach::EnderCell | Mach::EnderGate)) => {
            crate::ender::sync(host, &block, e);
            if m == Mach::EnderCell {
                crate::ender::extend(host, &block, e);
            }
            let filled = filled_slots(e) & 0b110;
            if powered && (filled != 0 || energy::can_push(host, level, pos, &block, &e.nbt)) {
                job(host, pos, Job::Store { from: 1, to: 3, powered, filled });
            }
        }
        Some(Mach::Discharger) => {
            let filled = filled_slots(e);
            if (powered && filled != 0) || energy::can_push(host, level, pos, &block, &e.nbt) {
                job(host, pos, Job::Discharger { powered, filled });
            }
        }
        Some(Mach::Reactor) => {
            if get_i(&e.nbt, "hz_part", 0) != 0 {
                crate::reactor::part_tick(host, level, pos, &block, e);
            } else if crate::reactor::build(host, level, pos, &block, e) {
                crate::reactor::tick(host, level, pos, &block, e, powered);
                job(host, pos, Job::Reactor { filled: filled_slots(e) });
            }
        }
        Some(m) => {
            if powered {
                generate(host, level, pos, &block, m, cap, e);
            }
            let filled = filled_slots(e) & 1;
            if filled != 0 || energy::can_push(host, level, pos, &block, &e.nbt) {
                job(host, pos, Job::Generator { filled });
            }
        }
        None => {}
    }
    fill_data(host, &block, e);
}

/// PlayerTransmitterTile: the card's player, if they're in this dimension (any, with a dimensional card).
fn transmitter_target(host: &dyn Host, _block: &str, e: &Fields) -> Option<u128> {
    let card = e.items.first().cloned().flatten()?;
    let (id, _) = crate::items::bound(&card)?;
    let player = host.player(id)?;
    let dimensional = card.item().id(host).unwrap_or_default().to_owned() == crate::items::CARD_DIM;
    let there = player.dimension(host).map(|d| d.to_string());
    (dimensional || there.as_deref() == Some(host.dimension())).then_some(id)
}

/// CableBlock: the sides that reach energy, worked out when placed and when a neighbour changes; its arms (the
/// block's six properties) show them and the cables of its tier beside it.
fn cable_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, e: &mut Fields) {
    let dim = host.dimension().to_owned();
    let dirty = with(|p| p.dirty.remove(&(dim, pos)).is_some());
    if dirty || !e.nbt.contains_key(&java("hz_sides")) {
        let mut mask = 0;
        let mut changed = false;
        for d in 0..6 {
            let there = step(pos, d);
            let cable = block_name(host, level, there) == block;
            if energy::reaches_energy(host, level, pos, d) {
                mask |= 1 << d;
            }
            let joined = if cable || mask & (1 << d) != 0 { "true" } else { "false" };
            if level.block_property(host, pos, FACE_NAMES[d]).as_deref().is_some_and(|v| v != joined) {
                set_prop(host, pos, FACE_NAMES[d], joined, 3);
                changed = true;
            }
        }
        if get_i(&e.nbt, "hz_sides", -1) != mask || changed {
            // The cached cable handler reads these joins when it routes. Block-state edits
            // already invalidate the capability cache at the changed position.
            energy::forget_networks();
        }
        set_i(&mut e.nbt, "hz_sides", mask);
    }
    fill_cable_data(e);
}

pub(crate) fn fill_cable_data(e: &mut Fields) {
    if e.data.len() < DATA_SLOTS {
        e.data.resize(DATA_SLOTS, 0);
    }
    let s = sides("powah:energy_cable_starter", &e.nbt);
    for (i, t) in s.iter().enumerate() {
        e.data[D_SIDES + i] = *t as i32;
    }
    e.data[D_REDSTONE] = redstone_mode(&e.nbt);
    e.data[D_CHANNEL] = get_i(&e.nbt, "hz_menu_side", 2).clamp(0, 5);
}

pub(crate) fn tank(nbt: &Compound) -> (Option<String>, i32) {
    let Some(Tag::List(list)) = nbt.get(&java("fluids")) else { return (None, 0) };
    let Some(Tag::Compound(map)) = list.iter().next() else { return (None, 0) };
    let fluid = string_of(map.get(&java("Fluid"))).filter(|f| f != "minecraft:empty");
    let amount = get_i(map, "Amount", 0);
    if amount > 0 { (fluid, amount) } else { (None, 0) }
}

pub(crate) fn set_tank(nbt: &mut Compound, fluid: Option<&str>, amount: i32) {
    let mut map = Compound::new();
    let fluid = if amount > 0 { fluid.unwrap_or("minecraft:empty") } else { "minecraft:empty" };
    map.insert(java("Fluid"), Tag::String(java(fluid)));
    map.insert(java("Amount"), Tag::Int(amount.max(0)));
    nbt.insert(java("fluids"), Tag::List(vec![Tag::Compound(map)].into_iter().collect()));
}

pub(crate) fn fill_data(host: &dyn Host, block: &str, e: &mut Fields) {
    let (cap, transfer) = energy_of(host, block).unwrap_or((0, 0));
    let creative = is_creative(block);
    let mut data = e.data.clone();
    if data.len() < DATA_SLOTS {
        data.resize(DATA_SLOTS, 0);
    }
    let stored = if creative { cap } else { energy(&e.nbt) };
    put_wide(&mut data, D_ENERGY, stored);
    put_wide(&mut data, D_CAPACITY, cap);
    put_wide(&mut data, D_TRANSFER, transfer);
    for (i, t) in sides(block, &e.nbt).iter().enumerate() {
        data[D_SIDES + i] = *t as i32;
    }
    data[D_REDSTONE] = redstone_mode(&e.nbt);
    data[D_CREATIVE] = i32::from(creative);
    let m = machine(block);
    let generating = if m == Some(Mach::Thermo) { get_i(&e.nbt, "generating", 0) } else { generation_of(host, block) };
    put_wide(&mut data, D_GENERATION, generating);
    put_wide(&mut data, D_FUEL, get_i(&e.nbt, "hz_fuel", 0));
    put_wide(&mut data, D_FUEL_MAX, get_i(&e.nbt, "hz_fuel_max", 0));
    data[D_BURNING] = if m == Some(Mach::Transmitter) {
        i32::from(e.items.first().cloned().flatten().is_some_and(|c| crate::items::bound(&c).is_some()))
    } else {
        get_i(&e.nbt, "burning", 0)
    };
    let (fluid, amount) = tank(&e.nbt);
    data[D_FLUID] = match fluid.as_deref() {
        None => 0,
        Some("minecraft:water") => 1,
        Some("minecraft:lava") => 2,
        Some(_) => 3,
    };
    data[D_FLUID_AMOUNT] = amount;
    data[D_SKY] = get_i(&e.nbt, "can_see_sky", 0) | get_i(&e.nbt, "has_lens_of_ender", 0);
    if m == Some(Mach::Reactor) {
        for (i, key) in ["fuel", "carbon", "redstone", "solid_coolant", "temperature"].iter().enumerate() {
            put_wide(&mut data, D_R_FUEL + i * 4, get_i(&e.nbt, key, 0));
            put_wide(&mut data, D_R_FUEL + i * 4 + 2, get_i(&e.nbt, &format!("{key}_max"), 0));
        }
        data[D_R_GEN_MODE] = get_i(&e.nbt, "gen_mode", 0);
        data[D_R_PART] = get_i(&e.nbt, "hz_part", 0);
        data[D_R_SOLID_TEMP] = get_i(&e.nbt, "solid_coolant_temp", 0);
        data[D_R_RUNNING] = get_i(&e.nbt, "running", 0);
    }
    if matches!(m, Some(Mach::EnderCell | Mach::EnderGate)) {
        data[D_CHANNEL] = crate::ender::channel(&e.nbt);
        data[D_CHANNELS] = crate::ender::max_channels(host, block);
        put_wide(&mut data, D_CAPACITY, get_i(&e.nbt, "hz_net_cap", 0));
    }
    if data != e.data {
        e.data = data;
    }
}

// ---- Generators (FurnatorTile, MagmatorTile, ThermoTile, SolarTile)

fn generate(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, m: Mach, cap: i32, e: &mut Fields) {
    let per_tick = generation_of(host, block);
    let stored = energy(&e.nbt);
    let mut burning = false;
    match m {
        Mach::Furnator => {
            // The carbon (in FE): a fuel's burn time by GeneralConfig.fuelTicks (solidFuelEnergyBase), one item at
            // a time.
            let mut carbon = i64::from(get_i(&e.nbt, "hz_fuel", 0));
            if carbon <= 0
                && let Some(stack) = e.items.get(1).cloned().flatten()
            {
                let burn = i64::from(host.item_burn_time(stack.item()).unwrap_or(0));
                if burn > 0 {
                    let base = general_number(host, "solidFuelEnergyBase", 30).clamp(1, 1_000_000);
                    carbon = (burn * base).min(i64::from(i32::MAX));
                    set_i(&mut e.nbt, "hz_fuel_max", carbon as i32);
                    e.items[1] = take_fuel(host, stack);
                }
            }
            if carbon > 0 && stored < cap {
                let make = (cap - stored).min(per_tick).min(carbon as i32);
                set_i(&mut e.nbt, "energy", stored + make);
                carbon -= i64::from(make);
                burning = true;
            }
            set_i(&mut e.nbt, "hz_fuel", carbon.max(0) as i32);
        }
        Mach::Magmator => {
            // The buffer: up to 100 mB at a time, heat per 100 mB.
            let mut buffer = get_i(&e.nbt, "hz_fuel", 0);
            if buffer <= 0 {
                let (fluid, amount) = tank(&e.nbt);
                if let Some(heat) = fluid.as_deref().and_then(|f| magmatic_heat(host, f)) {
                    let take = amount.min(100);
                    buffer = ((i64::from(take) * i64::from(heat)) / 100) as i32;
                    set_i(&mut e.nbt, "hz_fuel_max", buffer);
                    set_tank(&mut e.nbt, fluid.as_deref(), amount - take);
                }
            }
            let make = per_tick.min(buffer);
            if make > 0 && cap - stored >= make {
                set_i(&mut e.nbt, "energy", stored + make);
                buffer -= make;
                burning = true;
            }
            set_i(&mut e.nbt, "hz_fuel", buffer.max(0));
        }
        Mach::Thermo => {
            let mut generating = 0;
            let (fluid, amount) = tank(&e.nbt);
            if let Some(cooling) = fluid.as_deref().and_then(|f| coolant(host, f))
                && stored < cap
            {
                let below = [pos[0], pos[1] - 1, pos[2]];
                let under = block_name(host, level, below);
                if let Some(mut heat) = heat_source(host, &under) {
                    // A flowing fluid's heat falls off with its level.
                    if under == "minecraft:lava" || under == "minecraft:water" {
                        let lv: i32 = level.block_property(host, below, "level").and_then(|l| l.parse().ok()).unwrap_or(0);
                        if lv != 0 {
                            heat = (heat as f32 / (lv as f32 + 1.0)) as i32;
                        }
                    }
                    let factor = if cooling == 1 { 1.0 } else { (1.1f64).max((0.1 + f64::from(cooling.abs())) * 1.1152) };
                    generating = (f64::from(heat) * factor * f64::from(per_tick) / 1000.0) as i32;
                    set_i(&mut e.nbt, "energy", (stored + generating).min(cap));
                    let n = get_i(&e.nbt, "hz_ticks", 0).wrapping_add(1);
                    set_i(&mut e.nbt, "hz_ticks", n);
                    if n % 40 == 0 {
                        set_tank(&mut e.nbt, fluid.as_deref(), amount - 1);
                    }
                }
            }
            set_i(&mut e.nbt, "generating", generating);
        }
        Mach::Solar => {
            let lens = get_i(&e.nbt, "has_lens_of_ender", 0) != 0;
            let ticks = get_i(&e.nbt, "hz_ticks", 0).wrapping_add(1);
            set_i(&mut e.nbt, "hz_ticks", ticks);
            if !lens && ticks % 40 == 1 {
                // Misc.canBlockSeeSky over the panel.
                let sky = level.can_see_sky(host, [pos[0], pos[1] + 1, pos[2]]).unwrap_or(false);
                set_i(&mut e.nbt, "can_see_sky", i32::from(sky));
            }
            let sees = lens || get_i(&e.nbt, "can_see_sky", 0) != 0;
            // World.isDaytime: the sky darkened by less than 4 of 15 (vanilla's own day test).
            let day = level.get_sky_darken(host).is_some_and(|d| d < 4) && host.dimension() == "minecraft:overworld";
            if stored < cap && sees && day {
                set_i(&mut e.nbt, "energy", (stored + per_tick).min(cap));
                burning = true;
            }
        }
        _ => {}
    }
    set_i(&mut e.nbt, "burning", i32::from(burning));
    // The magmator's and thermo generator's `lit` (their block states light the front).
    let lit = if burning { "true" } else { "false" };
    if level.block_property(host, pos, "lit").is_some_and(|v| v != lit) {
        set_prop(host, pos, "lit", lit, 3);
    }
}

/// One fuel used: the stack one smaller, or what the fuel leaves behind (a lava bucket's bucket).
pub(crate) fn take_fuel(host: &dyn Host, stack: ItemStack) -> Option<ItemStack> {
    if stack.item().id(host).unwrap_or_default().to_owned() == "minecraft:lava_bucket" {
        return stack_of(host, "minecraft:bucket", 1);
    }
    stack.shrink(1)
}

/// PowahAPI's solid coolants (Powah.registerSolidCoolant): item -> (size, temperature).
pub(crate) fn solid_coolant(item: &str) -> Option<(i32, i32)> {
    Some(match item {
        "minecraft:snow_block" => (48, -3),
        "minecraft:snowball" => (12, -3),
        "minecraft:ice" => (48, -5),
        "minecraft:packed_ice" => (192, -8),
        "minecraft:blue_ice" => (568, -17),
        "powah:dry_ice" => (712, -32),
        _ => return None,
    })
}
