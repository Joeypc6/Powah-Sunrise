//! The reactor (ReactorTile, ReactorBlock, ReactorPartTile, ReactorItem, Builder): a 3x4x3 of reactor blocks round
//! its core. Placing the core (36 reactors in hand, the room free) queues its 35 parts, built one every 5 ticks in a
//! shuffled order; built, it burns uraninite, carbon and redstone, cooled by its tank and solid coolants. The parts
//! answer the capabilities as the core (`energy::machine_energy`, `machine_items`, `machine_fluids`), and breaking any
//! block takes the whole of it down.

use crate::common::*;
use crate::machines::{remove_later, solid_coolant, take_fuel};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// The 3x4x3 around the core, the core left out (Builder.getPosList).
pub(crate) fn parts(core: Pos) -> Vec<Pos> {
    let mut out = Vec::new();
    for y in 0..4 {
        for x in -1..=1 {
            for z in -1..=1 {
                if (x, y, z) != (0, 0, 0) {
                    out.push([core[0] + x, core[1] + y, core[2] + z]);
                }
            }
        }
    }
    out
}

/// Reactors coming down, by (dimension, core), until their core's block is taken away.
static DEMOLISHED: Mutex<Option<HashSet<(String, Pos)>>> = Mutex::new(None);

pub(crate) fn removed(dim: &str, pos: Pos) {
    if let Some(s) = DEMOLISHED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.remove(&(dim.to_owned(), pos));
    }
}

/// Cores placed this tick and their shuffled build queue, until their first tick takes it.
static PLACED: Mutex<Option<HashMap<(String, Pos), Vec<i32>>>> = Mutex::new(None);

pub(crate) fn free(b: &str) -> bool {
    matches!(
        b,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava"
            | "minecraft:short_grass" | "minecraft:tall_grass" | "minecraft:fern" | "minecraft:large_fern"
            | "minecraft:snow" | "minecraft:vine" | "minecraft:dead_bush" | "minecraft:seagrass"
    )
}

/// ReactorItem: a living entity in `new AxisAlignedBB(pos).grow(1, 3, 1)` stops the placement.
pub(crate) fn living_near(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    let p = pos.map(f64::from);
    let (min, max) = ([p[0] - 1.0, p[1] - 3.0, p[2] - 1.0], [p[0] + 2.0, p[1] + 4.0, p[2] + 2.0]);
    let mut found = false;
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        if host.living(e).is_some() {
            found = true;
            return std::ops::ControlFlow::Break(());
        }
        std::ops::ControlFlow::Continue(())
    });
    found
}

/// ReactorItem.onItemUse and Builder.shuffle, at `entity_place`: the core needs the whole 3x4x3 free (and no living
/// entity in it) and 36 reactors
/// in hand (35 more are taken), else the placement is refused (with "not enough blocks" when only the count is
/// short). Its parts are queued in a shuffled order.
pub(crate) fn placed(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: Pos, block: &str) -> Flow {
    let room = parts(pos).into_iter().all(|p| free(&block_name(host, level, p))) && !living_near(&*host, level, pos);
    let creative = player.has_infinite_materials(host).unwrap_or(false);
    let hand = ItemPlace::PlayerHand { player: player.uuid(), hand: Hand::Main };
    let held = hand.with_stack(host, |s| s.project()).flatten().filter(|s| s.item().id(host).unwrap_or_default().to_owned() == block).map_or(0, |s| s.count());
    // `held` still counts the core being placed.
    if !room || (!creative && held < 36) {
        if room {
            let more = coloured(&(36 - held).to_string(), "yellow");
            let _ = player.action_bar(host, tr("chat.powah.not.enough.blocks", vec![more], "red"));
        }
        return Flow::Cancel;
    }
    if !creative
        && let Some(res) = hand.resource(host)
    {
        let _ = host.transaction(|host, tx| {
            let took = hand.extract(host, tx, &res, 35).unwrap_or(0);
            if took == 35 { Ok(()) } else { Err(()) }
        });
    }
    let mut list = parts(pos);
    // Collections.shuffle, seeded by the place and the time.
    let mut seed = (pos[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (pos[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (pos[2] as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ level.game_time(host).unwrap_or(0) as u64;
    for i in (1..list.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed % (i as u64 + 1)) as usize;
        list.swap(i, j);
    }
    let flat: Vec<i32> = list.iter().flat_map(|p| p.iter().copied()).collect();
    let dim = host.dimension().to_owned();
    PLACED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert((dim, pos), flat);
    Flow::Continue
}

/// Builder.isDone: one part placed every 5 ticks, then the structure is built. A part with no core, or a core whose
/// structure lost a block, comes down.
pub(crate) fn build(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, e: &mut Fields) -> bool {
    let dim = host.dimension().to_owned();
    if let Some(q) = PLACED.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|m| m.remove(&(dim.clone(), pos))) {
        e.nbt.insert(java("queue_pos"), int_array(q));
        set_i(&mut e.nbt, "built", 0);
        set_i(&mut e.nbt, "hz_delay", 5);
        set_i(&mut e.nbt, "hz_core", 1);
    }
    if get_i(&e.nbt, "hz_core", 0) == 0 {
        // A reactor block that no placement made a core of (a creative pick, a command): it stands alone.
        return false;
    }
    if get_i(&e.nbt, "built", 0) != 0 {
        if parts(pos).into_iter().any(|p| block_name(host, level, p) != block) {
            demolish(host, level, pos, block, None, Some(e));
            return false;
        }
        return true;
    }
    let mut queue: Vec<i32> = match e.nbt.get(&java("queue_pos")) {
        Some(Tag::IntArray(a)) => a.to_vec(),
        _ => Vec::new(),
    };
    let delay = get_i(&e.nbt, "hz_delay", 5) - 1;
    if queue.len() >= 3 {
        if delay <= 0 {
            let p = [queue[0], queue[1], queue[2]];
            queue.drain(0..3);
            if let Some(state) = host.block_state_id(&format!("{block}[core=false]"))
                && free(&block_name(host, level, p))
            {
                let _ = level.set_block(host, p, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                if let Some(part) = host.block_entity(level, p) {
                    let mut c = Compound::new();
                    c.insert(java("hz_part"), Tag::Int(1));
                    c.insert(java("core_pos"), int_array(pos.to_vec()));
                    let _ = part.merge_data(host, c);
                }
            }
            set_i(&mut e.nbt, "hz_delay", 5);
        } else {
            set_i(&mut e.nbt, "hz_delay", delay);
        }
        e.nbt.insert(java("queue_pos"), int_array(queue));
        return false;
    }
    set_i(&mut e.nbt, "built", 1);
    e.nbt.remove(&java("queue_pos"));
    true
}

/// A part whose core is gone comes down too (an explosion took the core).
pub(crate) fn part_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, e: &mut Fields) {
    let Some(core) = crate::energy::part_core(&e.nbt) else { return };
    let built = host.block_entity(level, core).and_then(|c| c.data(host)).is_some_and(|d| get_i(&d, "built", 0) != 0);
    set_i(&mut e.nbt, "hz_core_built", i32::from(built));
    if block_name(host, level, core) != block {
        let dim = host.dimension().to_owned();
        remove_later(&dim, pos, block);
        if let Some(s) = stack_of(host, block, 1) {
            let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5, s, 10);
        }
    }
}

/// The core of the reactor block at `pos`.
pub(crate) fn core_of(host: &dyn Host, level: LevelRef, pos: Pos) -> Pos {
    host.block_entity(level, pos).and_then(|e| e.data(host)).and_then(|d| crate::energy::part_core(&d)).unwrap_or(pos)
}

/// ReactorBlock.onReplaced and Builder.demolish: the other blocks taken away; one reactor for each block standing
/// (but `broken`, which drops itself) and each still queued, a uraninite for each 100 of fuel, and the core's slots,
/// at the core. `own` is the core's fields when it is the core's own tick (it is out of the world then).
pub(crate) fn demolish(host: &mut dyn ServerHost, level: LevelRef, core: Pos, block: &str, broken: Option<Pos>, own: Option<&mut Fields>) {
    // Once: the core's own tick sees the broken block gone before the queued removals take the rest.
    let dim = host.dimension().to_owned();
    if !DEMOLISHED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert((dim.clone(), core)) {
        return;
    }
    let mut slots: Vec<ItemStack> = Vec::new();
    let data = match own {
        Some(e) => {
            slots.extend(e.items.iter_mut().filter_map(Option::take));
            Some(e.nbt.clone())
        }
        None if Some(core) != broken => {
            let entity = host.block_entity(level, core);
            let data = entity.and_then(|e| e.data(host));
            if let Some(entity) = entity {
                for slot in 0..5u32 {
                    if let Ok(Some(s)) = entity.item_slot(host, slot) {
                        let taken = host.transaction(|host, tx| match entity.set_item_slot(host, tx, slot, None) {
                            Ok(true) => Ok(()),
                            _ => Err(()),
                        });
                        if taken.is_ok() {
                            slots.push(s);
                        }
                    }
                }
            }
            data
        }
        None => None,
    };
    let (queued, fuel) = data.as_ref().map_or((0, 0.0), |d| {
        let q = match d.get(&java("queue_pos")) {
            Some(Tag::IntArray(a)) => a.len() / 3,
            _ => 0,
        };
        (q as u32, f64::from(get_i(d, "fuel", 0)) / 100.0)
    });
    let mut count = queued;
    for p in parts(core).into_iter().chain(std::iter::once(core)) {
        if Some(p) != broken && block_name(host, level, p) == block {
            remove_later(&dim, p, block);
            count += 1;
        }
    }
    let at = [f64::from(core[0]) + 0.5, f64::from(core[1]) + 0.5, f64::from(core[2]) + 0.5];
    let mut drops = Vec::new();
    if count > 0
        && let Some(s) = stack_of(host, block, count)
    {
        drops.push(s);
    }
    let uraninite = (fuel / 100.0).floor() as u32;
    if uraninite > 0
        && let Some(s) = stack_of(host, "powah:uraninite", uraninite)
    {
        drops.push(s);
    }
    drops.extend(slots);
    for s in drops {
        let _ = level.spawn_item(host, at[0], at[1], at[2], s, 10);
    }
}

/// `break_block`: a player breaking any of it brings it all down.
pub(crate) fn broken(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str) {
    let core = core_of(host, level, pos);
    let data = host.block_entity(level, core).and_then(|e| e.data(host));
    if data.as_ref().is_some_and(|d| get_i(d, "hz_core", 0) != 0) {
        demolish(host, level, core, block, Some(pos), None);
    }
}

/// A Ticker kept as hundredths in the entity: (ticks, max).
fn ticker(nbt: &Compound, key: &str) -> (f64, f64) {
    (f64::from(get_i(nbt, key, 0)) / 100.0, f64::from(get_i(nbt, &format!("{key}_max"), 0)) / 100.0)
}

fn set_ticker(nbt: &mut Compound, key: &str, ticks: f64, max: f64) {
    set_i(nbt, key, (ticks * 100.0).round() as i32);
    set_i(nbt, &format!("{key}_max"), (max * 100.0).round() as i32);
}

fn take_one(e: &mut Fields, slot: usize) {
    if let Some(Some(s)) = e.items.get(slot).cloned() {
        e.items[slot] = s.shrink(1);
    }
}

/// ReactorTile.postTick: fuel, carbon, redstone, temperature, the energy made and the generation mode.
pub(crate) fn tick(host: &mut dyn ServerHost, _level: LevelRef, _pos: Pos, block: &str, e: &mut Fields, powered: bool) {
    let tier = tier_of(block);
    let Some((cap, _)) = energy_of(host, block) else { return };
    if e.items.len() < 5 {
        e.items.resize(5, None);
    }
    let ticks = get_i(&e.nbt, "hz_ticks", 0).wrapping_add(1);
    set_i(&mut e.nbt, "hz_ticks", ticks);
    let (mut fuel, _) = ticker(&e.nbt, "fuel");
    let (mut carbon, mut carbon_max) = ticker(&e.nbt, "carbon");
    let (mut redstone, mut redstone_max) = ticker(&e.nbt, "redstone");
    let (mut solid, mut solid_max) = ticker(&e.nbt, "solid_coolant");
    let (mut temp, _) = ticker(&e.nbt, "temperature");
    let mut base_temp = get_i(&e.nbt, "base_temp", 0);
    let mut carbon_temp = get_i(&e.nbt, "carbon_temp", 0);
    let mut redstone_temp = get_i(&e.nbt, "redstone_temp", 0);
    let mut solid_temp = get_i(&e.nbt, "solid_coolant_temp", 0);
    let generate_on = get_i(&e.nbt, "generate", 1) != 0;
    let running_before = get_i(&e.nbt, "running", 0) != 0;
    let mut running = false;
    let item = |e: &Fields, i: usize| e.items.get(i).cloned().flatten().map(|s| (s.item().id(host).unwrap_or_default().to_owned(), s));
    if powered && generate_on {
        let stored = energy(&e.nbt);
        let generating = stored < cap && fuel > 0.0;
        // processFuel: a uraninite adds 100 while there's room for it.
        if fuel <= 900.0 && item(e, 1).is_some_and(|(id, _)| id == "powah:uraninite") {
            fuel += 100.0;
            base_temp = 700;
            take_one(e, 1);
        }
        if fuel <= 0.0 {
            base_temp = 0;
        }
        // processCarbon: a fuel's burn time, 180 more heat.
        if carbon <= 0.0
            && let Some((_, s)) = item(e, 2)
        {
            let burn = f64::from(host.item_burn_time(s.item()).unwrap_or(0));
            if burn > 0.0 {
                carbon = burn;
                carbon_max = burn;
                carbon_temp = 180;
                e.items[2] = take_fuel(host, s);
            }
        }
        if carbon > 0.0 {
            if generating {
                carbon -= 1.0;
                if carbon <= 0.0 {
                    carbon = 0.0;
                    carbon_max = 0.0;
                }
            }
        } else {
            carbon_temp = 0;
        }
        // processRedstone: dust 18, a block 162; 120 more heat.
        if redstone <= 0.0 {
            match item(e, 3).map(|(id, _)| id).as_deref() {
                Some("minecraft:redstone") => {
                    redstone = 18.0;
                    redstone_max = 18.0;
                    redstone_temp = 120;
                    take_one(e, 3);
                }
                Some("minecraft:redstone_block") => {
                    redstone = 162.0;
                    redstone_max = 162.0;
                    redstone_temp = 120;
                    take_one(e, 3);
                }
                _ => {}
            }
        }
        if redstone > 0.0 {
            if generating && ticks % 40 == 0 {
                redstone -= 1.0;
                if redstone <= 0.0 {
                    redstone = 0.0;
                    redstone_max = 0.0;
                }
            }
        } else {
            redstone_temp = 0;
        }
        // processTemperature: solid coolant, then the temperature it settles at, with the tank's coolant.
        let (fluid, amount) = crate::machines::tank(&e.nbt);
        if solid <= 0.0
            && let Some((size, t)) = item(e, 4).and_then(|(id, _)| solid_coolant(&id))
            && size > 0
            && t < 2
        {
            solid = f64::from(size);
            solid_max = f64::from(size);
            solid_temp = t;
            take_one(e, 4);
        }
        if solid > 0.0 {
            if amount > 0 && generating && ticks % 40 == 0 {
                solid -= 1.0;
                if solid <= 0.0 {
                    solid = 0.0;
                    solid_max = 0.0;
                }
            }
        } else {
            solid_temp = 0;
        }
        let mut target = f64::from(base_temp + carbon_temp + redstone_temp).min(1000.0);
        if amount > 0 {
            let coldness = fluid.as_deref().and_then(|f| coolant(host, f)).unwrap_or(1) - 2;
            target /= f64::from((coldness + solid_temp).abs() + 1);
        }
        if temp < target {
            temp += 1.0;
        }
        let every = if amount == 0 {
            5
        } else if solid <= 0.0 {
            3
        } else {
            1
        };
        if ticks % every == 0 && temp > target {
            temp -= 1.0;
        }
        temp = temp.clamp(0.0, 1000.0);
        if generating {
            // calc, calcConsumption, calcProduction.
            let calc = temp / 1000.0 * 0.98 / 2.0 * if redstone <= 0.0 { 1.0 } else { 1.4 };
            let consumption = if running_before { (1.0 + tier as f64 * 0.25) * calc } else { 0.0 };
            fuel = (fuel - consumption).max(0.0);
            let production = (1.0 - calc)
                * (fuel / 100.0)
                * f64::from(generation_of(host, block))
                * if carbon <= 0.0 { 1.0 } else { 1.2 }
                * if redstone <= 0.0 { 1.0 } else { 1.4 };
            let now = (i64::from(energy(&e.nbt)) + production as i64).min(i64::from(cap)) as i32;
            set_i(&mut e.nbt, "energy", now);
            running = true;
        }
    }
    // checkGenMode: with the mode on, it stops when full and starts again at 70%.
    if get_i(&e.nbt, "gen_mode", 0) != 0 {
        let en = energy(&e.nbt);
        if en >= cap {
            set_i(&mut e.nbt, "generate", 0);
        } else if i64::from(en) * 100 / i64::from(cap.max(1)) <= 70 {
            set_i(&mut e.nbt, "generate", 1);
        }
    }
    set_ticker(&mut e.nbt, "fuel", fuel, 1000.0);
    set_ticker(&mut e.nbt, "carbon", carbon, carbon_max);
    set_ticker(&mut e.nbt, "redstone", redstone, redstone_max);
    set_ticker(&mut e.nbt, "solid_coolant", solid, solid_max);
    set_ticker(&mut e.nbt, "temperature", temp, 1000.0);
    set_i(&mut e.nbt, "base_temp", base_temp);
    set_i(&mut e.nbt, "carbon_temp", carbon_temp);
    set_i(&mut e.nbt, "redstone_temp", redstone_temp);
    set_i(&mut e.nbt, "solid_coolant_temp", solid_temp);
    set_i(&mut e.nbt, "running", i32::from(running));
    set_i(&mut e.nbt, "hz_fueled", i32::from(fuel > 0.0));
}
