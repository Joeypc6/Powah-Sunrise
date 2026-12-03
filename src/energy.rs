//! Energy, fluids and items through the fork's capabilities, so Powah works with every other energy mod:
//!
//! - each machine's energy is the game's own buffer (`block_entity_energy`, NeoForge's `SimpleEnergyHandler`), its
//!   amount the block entity's `energy`; Lollipop's side config sits in front of it as a provider asked before the
//!   game's (`machine_energy`): a side set to NONE takes and gives nothing, EXTRACT only gives, RECEIVE only takes;
//! - a cable holds nothing (CableTile): its ENERGY handler hands what it is given straight on to the machines along
//!   its network (`CableEnergy`), inside the caller's transaction;
//! - energy items (batteries, energy cells) answer `ITEM_ENERGY`: a battery keeps its energy in the `powah:energy`
//!   component, a cell in its `minecraft:block_entity_data` (so placing it puts the energy back, as vanilla places a
//!   block entity from an item);
//! - every move is `move_energy` between two capabilities in a transaction: giving by the sides, charging the
//!   items in a machine's slots (through the game's ITEMS handler), the hopper's target, the transmitter's player;
//! - the magmator's, the thermo generator's and the reactor's tanks are the game's (`block_entity_fluids`), with
//!   Powah's fluid rules in front (`machine_fluids`); the reactor's parts answer as its core (ReactorPartTile).

use crate::common::*;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

// ---- Item energy: the `powah:energy` component and the cell's block entity data

pub(crate) struct EnergyComponent;
impl Component for EnergyComponent {
    type Value = i32;
    fn id(&self) -> &str {
        "powah:energy"
    }
    fn decode(&self, value: &Tag) -> Option<i32> {
        match value {
            Tag::Int(v) => Some(*v),
            Tag::Long(v) => Some((*v).clamp(0, i64::from(i32::MAX)) as i32),
            _ => None,
        }
    }
    fn encode(&self, value: i32) -> Tag {
        Tag::Int(value)
    }
}

/// `minecraft:block_entity_data`: the saved compound a block item places its block entity with.
pub(crate) struct BlockEntityData;
impl Component for BlockEntityData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:block_entity_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// `minecraft:custom_data`: what Java kept in an item's tag (a card's bound player, the wrench's mode).
pub(crate) struct CustomData;
impl Component for CustomData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:custom_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// `minecraft:enchantment_glint_override`: a charging battery's glint (BatteryItem.hasEffect).
pub(crate) struct Glint;
impl Component for Glint {
    type Value = bool;
    fn id(&self) -> &str {
        "minecraft:enchantment_glint_override"
    }
    fn decode(&self, value: &Tag) -> Option<bool> {
        match value {
            Tag::Byte(v) => Some(*v != 0),
            _ => None,
        }
    }
    fn encode(&self, value: bool) -> Tag {
        Tag::Byte(i8::from(value))
    }
}

pub(crate) fn custom(stack: &ItemStack) -> Compound {
    stack.get(&CustomData).unwrap_or_default()
}

pub(crate) fn set_custom(stack: &mut ItemStack, c: Compound) {
    if c.is_empty() {
        stack.remove(&CustomData);
    } else {
        let _ = stack.set(&CustomData, c);
    }
}

/// The block entity type a cell item's data names (`id` in `minecraft:block_entity_data`).
pub(crate) const CELL_TYPE: &str = "powah:energy_cell";

/// An energy item's capacity and transfer: a battery (BatteryItem) or an energy cell (EnergyCellItem, keepEnergy).
/// The creative cell holds no energy of its own in an item.
pub(crate) fn item_buffer(host: &dyn Host, item: &str) -> Option<(i32, i32)> {
    if is_battery(item) {
        return battery_values(host, item);
    }
    if is_cell(item) && !is_creative(item) {
        return energy_of(host, item);
    }
    None
}

/// What an energy item holds.
pub(crate) fn item_energy(item: &str, stack: &ItemStack) -> i32 {
    if is_battery(item) {
        stack.get(&EnergyComponent).unwrap_or(0).max(0)
    } else {
        stack.get(&BlockEntityData).map_or(0, |c| energy(&c))
    }
}

/// `stack` holding `amount`.
pub(crate) fn with_item_energy(item: &str, stack: &ItemStack, amount: i32) -> ItemStack {
    let mut out = stack.clone();
    if is_battery(item) {
        let _ = out.set(&EnergyComponent, amount);
    } else {
        let mut data = out.get(&BlockEntityData).unwrap_or_default();
        data.insert(java("id"), Tag::String(java(CELL_TYPE)));
        data.insert(java("energy"), Tag::Int(amount));
        let _ = out.set(&BlockEntityData, data);
    }
    out
}

/// `ITEM_ENERGY` for a Powah energy item where it lies: its energy is rewritten by an exchange of one, so from a
/// stack of more the changed one splits off.
pub(crate) struct ItemEnergy {
    pub place: ItemPlace,
    pub item: String,
    pub capacity: i32,
    pub transfer: i32,
}

impl ItemEnergy {
    fn rewrite(&self, host: &mut dyn ServerHost, tx: &TransactionContext, stack: &ItemStack, amount: i32, moved: u32) -> u32 {
        let mut one = with_item_energy(&self.item, stack, amount);
        if one.set_count(1).is_err() {
            return 0;
        }
        match self.place.exchange(host, tx, &ItemResource::of(&one), 1).unwrap_or(0) {
            1 => moved,
            _ => 0,
        }
    }
}

impl EnergyHandler for ItemEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.place.with_stack(host, |s| s.project()).flatten().map_or(0, |s| item_energy(&self.item, &s).unsigned_abs())
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        self.capacity.max(0).unsigned_abs()
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(stack) = self.place.with_stack(host, |s| s.project()).flatten() else { return Ok(0) };
        let held = item_energy(&self.item, &stack);
        let went = (self.capacity - held).max(0).min(self.transfer).min(i32::try_from(amount).unwrap_or(i32::MAX));
        if went <= 0 {
            return Ok(0);
        }
        Ok(self.rewrite(host, tx, &stack, held + went, went.unsigned_abs()))
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(stack) = self.place.with_stack(host, |s| s.project()).flatten() else { return Ok(0) };
        let held = item_energy(&self.item, &stack);
        let came = held.min(self.transfer).min(i32::try_from(amount).unwrap_or(i32::MAX));
        if came <= 0 {
            return Ok(0);
        }
        Ok(self.rewrite(host, tx, &stack, held - came, came.unsigned_abs()))
    }
}

pub(crate) fn item_energy_provider(host: &mut dyn ServerHost, place: &ItemPlace) -> Option<Box<dyn EnergyHandler>> {
    let stack = place.with_stack(host, |s| s.project()).flatten()?;
    let item = stack.item().id(host).unwrap_or_default().to_owned();
    let (capacity, transfer) = item_buffer(host, &item)?;
    Some(Box::new(ItemEnergy { place: place.clone(), item, capacity, transfer }))
}

// ---- Machines: Lollipop's side config in front of the game's buffer

/// A handler that passes on to the game's buffer at `pos` (its unsided ENERGY) only what the side's config allows.
/// A provider only reads the level, so the buffer is taken at each call.
pub(crate) struct Gated {
    level: LevelRef,
    pos: Pos,
    insert: bool,
    extract: bool,
}

impl Gated {
    fn inner(&self, host: &mut dyn ServerHost) -> Option<Capability<dyn EnergyHandler>> {
        energy_cap(host, self.level, self.pos, None)
    }
}

impl EnergyHandler for Gated {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.inner(host).map_or(0, |inner| inner.amount(host))
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.inner(host).map_or(0, |inner| inner.capacity(host))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !self.insert {
            return Ok(0);
        }
        self.inner(host).map_or(Ok(0), |inner| inner.insert(host, tx, amount).map(|n| n.min(amount)))
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !self.extract {
            return Ok(0);
        }
        let r = self.inner(host).map_or(Ok(0), |inner| inner.extract(host, tx, amount).map(|n| n.min(amount)));
        if r.as_ref().is_ok_and(|n| *n > 0) {
            set_sated(host.dimension(), self.pos, false);
        }
        r
    }
}

/// The block at `pos` as a capability provider's read-only view of the level sees it.
fn block_in(level: &dyn LevelHost, pos: Pos) -> &str {
    level.block_state(pos).and_then(|s| level.state_block(s)).unwrap_or_default()
}

/// The 5 parts of a built reactor that give energy (Builder.isDone's extractors): beside the core on each side, and
/// the top's middle.
pub(crate) fn reactor_extractors(core: Pos) -> [Pos; 5] {
    [
        [core[0], core[1], core[2] - 1],
        [core[0], core[1], core[2] + 1],
        [core[0] - 1, core[1], core[2]],
        [core[0] + 1, core[1], core[2]],
        [core[0], core[1] + 3, core[2]],
    ]
}

/// A built reactor part's core, from its saved data.
pub(crate) fn part_core(data: &Compound) -> Option<Pos> {
    (get_i(data, "hz_part", 0) != 0).then(|| get_pos(data, "core_pos")).flatten()
}

/// ENERGY for a machine, asked before the game's own buffer. No side (the block's own moves) is the game's.
pub(crate) fn machine_energy(
    level: &dyn LevelHost,
    at: BlockSide,
    state: BlockState,
    entity: BlockEntityRef,
    offer: &mut BlockCapabilityOffer<'_, dyn EnergyHandler>,
) {
    let Some(side) = at.side else { return };
    let Some(data) = level.block_entity_data(entity) else { return };
    let block = level.state_block(state).unwrap_or_default();
    if is_reactor(block)
        && let Some(core) = part_core(&data)
    {
        // ReactorPartTile.getCapability: a built part is its core to the outside; only the extractors give energy.
        // The core's buffer is there while a reactor stands at the core.
        if !is_reactor(block_in(level, core)) {
            return;
        }
        let gives = reactor_extractors(core).contains(&at.pos);
        offer.offer(|| Box::new(Gated { level: at.level, pos: core, insert: false, extract: gives }));
        return;
    }
    let t = sides(block, &data)[dir_index(side)];
    if t == Transfer::All {
        return;
    }
    offer.offer(|| Box::new(Gated { level: at.level, pos: at.pos, insert: t.receives(), extract: t.extracts() }));
}

// ---- Cables (CableTile, EnergyProxy): no buffer, each insert handed on along the network

/// Each cable's network, by level and position, until a cable is placed, broken, its neighbours change or its menu,
/// wrench or joins change (`forget_networks`).
static NETWORKS: Mutex<Option<HashMap<(String, Pos), Arc<Net>>>> = Mutex::new(None);

/// A network: its cables, and the ends where it hands energy on (a cable's side that is joined to a machine and set
/// to give), with that cable's redstone mode. Worked out once per network instead of reading every cable's data at
/// every insert (the performance budget).
pub(crate) struct Net {
    ends: Vec<NetEnd>,
}

struct NetEnd {
    cable: Pos,
    side: usize,
    redstone: i32,
}

pub(crate) fn forget_networks() {
    *NETWORKS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The cables of `block`'s tier reached from `pos` through cables of that tier, `pos` first, and their ends.
fn network(host: &dyn Host, level: LevelRef, dim: &str, pos: Pos, block: &str) -> Arc<Net> {
    {
        let guard = NETWORKS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = guard.as_ref()
            && !m.is_empty()
            && let Some(n) = m.get(&(dim.to_owned(), pos))
        {
            return n.clone();
        }
    }
    let mut seen = HashSet::from([pos]);
    let mut order = vec![pos];
    let mut i = 0;
    // A bound keeps a runaway search from stalling a tick.
    while i < order.len() && order.len() < 4096 {
        let at = order[i];
        i += 1;
        for d in 0..6 {
            let next = step(at, d);
            if !seen.contains(&next) && block_name(host, level, next) == block {
                seen.insert(next);
                order.push(next);
            }
        }
    }
    let mut ends = Vec::new();
    for &p in &order {
        let data = host.block_entity(level, p).and_then(|e| e.data(host));
        let Some(data) = data else { continue };
        let s = sides(block, &data);
        let joined = energy_sides(&data);
        let redstone = redstone_mode(&data);
        for d in 0..6 {
            if joined[d] && s[d].extracts() {
                ends.push(NetEnd { cable: p, side: d, redstone });
            }
        }
    }
    let n = Arc::new(Net { ends });
    let mut guard = NETWORKS.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    for p in &order {
        map.insert((dim.to_owned(), *p), n.clone());
    }
    n
}

/// The sides of a cable that reach energy (its `energySides`), saved as a bit mask `hz_sides`.
pub(crate) fn energy_sides(nbt: &Compound) -> [bool; 6] {
    let m = get_i(nbt, "hz_sides", 0);
    std::array::from_fn(|i| m & (1 << i) != 0)
}

pub(crate) struct CableEnergy {
    level: LevelRef,
    pos: Pos,
    from: Option<usize>,
}

impl EnergyHandler for CableEnergy {
    fn amount(&self, _host: &mut dyn ServerHost) -> u32 {
        0
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        let block = block_name(host, self.level, self.pos);
        energy_of(host, &block).map_or(0, |(_, t)| t.max(0).unsigned_abs())
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(cable_insert(host, tx, self.level, self.pos, self.from, amount))
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

pub(crate) fn cable_energy(
    _level: &dyn LevelHost,
    at: BlockSide,
    _state: BlockState,
    _entity: BlockEntityRef,
    offer: &mut BlockCapabilityOffer<'_, dyn EnergyHandler>,
) {
    offer.offer(|| Box::new(CableEnergy { level: at.level, pos: at.pos, from: at.side.map(dir_index) }));
}

/// Re-entry guard: a cable handing energy to a machine that hands it to a cable again stops there.
static ROUTING: Mutex<u32> = Mutex::new(0);

/// CableTile.receiveEnergy: up to `amount` into the network at `cable` through side `from`, handed straight to
/// the machines along it by their sides set to give (pushEnergy), each up to the cable's transfer.
fn cable_insert(host: &mut dyn ServerHost, tx: &TransactionContext, level: LevelRef, cable: Pos, from: Option<usize>, amount: u32) -> u32 {
    {
        let mut depth = ROUTING.lock().unwrap_or_else(|e| e.into_inner());
        if *depth > 0 {
            return 0;
        }
        *depth += 1;
    }
    let moved = route(host, tx, level, cable, from, amount);
    *ROUTING.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    moved
}

fn route(host: &mut dyn ServerHost, tx: &TransactionContext, level: LevelRef, cable: Pos, from: Option<usize>, amount: u32) -> u32 {
    let block = block_name(host, level, cable);
    if !is_cable(&block) || amount == 0 {
        return 0;
    }
    let dim = host.dimension().to_owned();
    let transfer = energy_of(host, &block).map_or(0, |(_, t)| t.max(0).unsigned_abs());
    let source = from.map(|d| step(cable, d));
    let net = network(host, level, &dim, cable, &block);
    let mut received = 0u32;
    // The redstone check of each cable, once per insert (CableTile's own checkRedstone before it pushes).
    let mut checked: Option<(Pos, bool)> = None;
    for end in &net.ends {
        let left = amount.saturating_sub(received).min(transfer);
        if left == 0 {
            return received;
        }
        let there = step(end.cable, end.side);
        if Some(there) == source || takes_nothing(&dim, end.cable, there) {
            continue;
        }
        if end.redstone != 0 {
            let ok = match checked {
                Some((p, ok)) if p == end.cable => ok,
                _ => {
                    let power = level.has_neighbor_signal(host, end.cable);
                    let ok = (power && end.redstone == 1) || (!power && end.redstone == 2);
                    checked = Some((end.cable, ok));
                    ok
                }
            };
            if !ok {
                continue;
            }
        }
        received += with_cap(host, level, &dim, there, Some(DIRS[opposite(end.side)]), |host, target| {
            let Some(target) = target else { return 0 };
            let n = target.insert(host, tx, left).unwrap_or(0).min(left);
            n
        });
    }
    received
}

/// CableBlock.canConnectEnergy: a neighbour that takes or gives energy through that side, and isn't a cable.
pub(crate) fn reaches_energy(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, d: usize) -> bool {
    let there = step(pos, d);
    if is_cable(&block_name(host, level, there)) {
        return false;
    }
    energy_cap(host, level, there, Some(DIRS[opposite(d)])).is_some()
}


thread_local! {
    /// ENERGY at each (dimension, position, side) a push asks, kept between ticks (NeoForge's BlockCapabilityCache:
    /// the game invalidates handlers when their blocks change). Server thread only.
    static CAP_CACHE: std::cell::RefCell<HashMap<(String, Pos, u8), BlockCapabilityCache<dyn EnergyHandler>>> =
        std::cell::RefCell::new(HashMap::new());
}

/// `f` with ENERGY at `pos` through `side`, from the kept cache (taken out while `f` runs: a handler's insert may ask
/// another position's capability).
fn with_cap<R>(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: Pos,
    side: Option<Direction>,
    f: impl FnOnce(&mut dyn ServerHost, Option<&Capability<dyn EnergyHandler>>) -> R,
) -> R {
    let key = (dim.to_owned(), pos, side.map_or(6, |d| dir_index(d) as u8));
    let mut cache = CAP_CACHE
        .with(|c| c.borrow_mut().remove(&key))
        .unwrap_or_else(|| BlockCapabilityCache::new(&ENERGY, level, pos, side));
    let cap = cache.get(host);
    let r = f(host, cap);
    CAP_CACHE.with(|c| c.borrow_mut().insert(key, cache));
    r
}

pub(crate) fn forget_cap_cache() {
    CAP_CACHE.with(|c| c.borrow_mut().clear());
}

/// ENERGY at `pos` through `side`, looked up now.
fn energy_cap(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: Option<Direction>) -> Option<Capability<dyn EnergyHandler>> {
    level.capability(host, &ENERGY, pos, side)
}

// ---- Pushes that can't move anything

/// Powah machines that take no energy right now: give-only ones (creative cell, generators) and those full at their
/// last tick. Energy leaving one (its own push, or an extract through its sides) takes it off at once. A push whose
/// every reachable end is here would move 0 FE, so it is skipped before any capability lookup or transaction (each
/// costs microseconds in the host); the amounts moved are the same as Java's.
static SATED: Mutex<Option<HashSet<(String, Pos)>>> = Mutex::new(None);

pub(crate) fn set_sated(dim: &str, pos: Pos, sated: bool) {
    let mut g = SATED.lock().unwrap_or_else(|e| e.into_inner());
    let set = g.get_or_insert_with(HashSet::new);
    let key = (dim.to_owned(), pos);
    if sated {
        set.insert(key);
    } else {
        set.remove(&key);
    }
}

/// Whether energy pushed from `from` into `there` surely moves nothing: `there` is a sated machine, or a cable whose
/// network's every end (other than back into `from`) is one. Unknown blocks (other mods') never are.
pub(crate) fn takes_nothing(dim: &str, from: Pos, there: Pos) -> bool {
    let sated = SATED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(set) = sated.as_ref().filter(|s| !s.is_empty()) else { return false };
    let key = (dim.to_owned(), there);
    if set.contains(&key) {
        return true;
    }
    let nets = NETWORKS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(net) = nets.as_ref().and_then(|m| m.get(&key)) else { return false };
    net.ends.iter().all(|end| {
        let t = step(end.cable, end.side);
        t == from || set.contains(&(dim.to_owned(), t))
    })
}

// ---- Moves, each in a transaction of its own

fn moved(host: &mut dyn ServerHost, from: &Capability<dyn EnergyHandler>, to: &Capability<dyn EnergyHandler>, max: u32) -> u32 {
    if max == 0 {
        return 0;
    }
    let r = host.transaction(|host, tx| move_energy(host, from, to, max, tx)).unwrap_or(0);
    r
}

/// AbstractEnergyStorage.extractFromSides: up to `transfer` by each side set to give, into what is there.
pub(crate) fn give_by_sides(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, data: &Compound, transfer: u32) -> u32 {
    let s = sides(block, data);
    let mut wanted = 0u8;
    for d in 0..6 {
        if s[d].extracts() && energy_present(block, d) {
            wanted |= 1 << d;
        }
    }
    if wanted == 0 {
        return 0;
    }
    let dim = host.dimension().to_owned();
    // Asks only `wanted` sides, and a side without an energy neighbour is skipped as Java's null capability is.
    let mask = crate::machines::energy_sides_of(&dim, pos, 0x3F, |d| {
        energy_cap(host, level, step(pos, d), Some(DIRS[opposite(d)])).is_some()
    }) & wanted;
    let mut total = 0;
    let mut own = None;
    for d in 0..6 {
        if mask & (1 << d) == 0 || takes_nothing(&dim, pos, step(pos, d)) {
            continue;
        }
        if own.is_none() {
            own = energy_cap(host, level, pos, None);
        }
        let Some(own) = own.as_ref() else { return total };
        if own.amount(host) == 0 {
            break;
        }
        total += with_cap(host, level, &dim, step(pos, d), Some(DIRS[opposite(d)]), |host, target| {
            target.map_or(0, |target| moved(host, own, target, transfer))
        });
    }
    if total > 0 {
        set_sated(&dim, pos, false);
    }
    total
}

/// Whether `give_by_sides` could move anything now: it holds energy and some side set to give has an energy
/// neighbour that may take some (not a full or give-only Powah machine, nor a cable whose every end is one). Asked at
/// the machine's tick, so a machine with nothing to do schedules no move (no data read, name lookup or transaction).
pub(crate) fn can_push(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, nbt: &Compound) -> bool {
    if energy(nbt) == 0 && !is_creative(block) {
        return false;
    }
    let s = sides(block, nbt);
    let mut wanted = 0u8;
    for d in 0..6 {
        if s[d].extracts() && energy_present(block, d) {
            wanted |= 1 << d;
        }
    }
    if wanted == 0 {
        return false;
    }
    let dim = host.dimension().to_owned();
    let mask = crate::machines::energy_sides_of(&dim, pos, 0x3F, |d| {
        energy_cap(host, level, step(pos, d), Some(DIRS[opposite(d)])).is_some()
    }) & wanted;
    (0..6).any(|d| mask & (1 << d) != 0 && !takes_nothing(&dim, pos, step(pos, d)))
}

/// The reactor's give: past its parts, two blocks out to each side, four up and one down.
pub(crate) fn reactor_give(host: &mut dyn ServerHost, level: LevelRef, core: Pos, data: &Compound, block: &str, transfer: u32) {
    let s = sides(block, data);
    for d in 0..6 {
        if !s[d].extracts() {
            continue;
        }
        let reach = match d {
            0 => 1,
            1 => 4,
            _ => 2,
        };
        let one = step([0, 0, 0], d);
        let there = [core[0] + one[0] * reach, core[1] + one[1] * reach, core[2] + one[2] * reach];
        let Some(own) = energy_cap(host, level, core, None) else { return };
        let Some(target) = energy_cap(host, level, there, Some(DIRS[opposite(d)])) else { continue };
        moved(host, &own, &target, transfer);
    }
}

/// AbstractEnergyStorage.chargeItems(i, j): the items in slots `from..to`, each up to `transfer`.
pub(crate) fn charge_slots(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, from: usize, to: usize, transfer: u32, filled: u32) {
    for slot in from..to {
        // An empty slot charges nothing (Java's chargeItems finds no capability there either).
        if slot < 32 && filled & (1 << slot) == 0 {
            continue;
        }
        let Some(own) = energy_cap(host, level, pos, None) else { return };
        if own.amount(host) == 0 {
            return;
        }
        let place = ItemPlace::BlockEntity { level, pos, side: None, slot };
        let Some(item) = place.capability(host, &ITEM_ENERGY) else { continue };
        if moved(host, &own, &item, transfer) > 0 {
            set_sated(host.dimension(), pos, false);
        }
    }
}

/// EnergyDischargerTile.postTick: from each slot's item into the discharger, up to the transfer.
pub(crate) fn discharge_slots(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, slots: usize, transfer: u32, filled: u32) {
    for slot in 0..slots {
        if slot < 32 && filled & (1 << slot) == 0 {
            continue;
        }
        let Some(own) = energy_cap(host, level, pos, None) else { return };
        let place = ItemPlace::BlockEntity { level, pos, side: None, slot };
        let Some(item) = place.capability(host, &ITEM_ENERGY) else { continue };
        moved(host, &item, &own, transfer);
    }
}

/// EnergyHopperTile.postTick: each single item in the inventory the hopper faces, charged where it lies, up to the
/// charging speed.
pub(crate) fn hopper_charge(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, facing: usize, speed: u32) {
    let there = step(pos, facing);
    let face = Some(DIRS[opposite(facing)]);
    let Some(items) = level.capability(host, &ITEMS, there, face) else { return };
    let n = items.size(host);
    for slot in 0..n {
        // `stack.getCount() == 1`: a stack of more isn't charged.
        if items.amount(host, slot) != 1 {
            continue;
        }
        let Some(own) = energy_cap(host, level, pos, None) else { return };
        if own.amount(host) == 0 {
            return;
        }
        let place = ItemPlace::BlockEntity { level, pos: there, side: face, slot };
        let Some(item) = place.capability(host, &ITEM_ENERGY) else { continue };
        moved(host, &own, &item, speed);
    }
}

/// The player inventory's places (`ItemPlace::PlayerSlot`): the 36 slots, the armour and the off hand.
pub(crate) fn player_places(player: u128) -> impl Iterator<Item = ItemPlace> {
    (0..36).chain(100..104).chain(std::iter::once(-106)).map(move |slot| ItemPlace::PlayerSlot { player, slot })
}

/// PlayerTransmitterTile.postTick: the player's items, each up to the charging speed.
/// `avail` is what the transmitter set aside for this tick; how much went.
pub(crate) fn transmit(host: &mut dyn ServerHost, player: u128, avail: u32, speed: u32) -> u32 {
    let mut given = 0;
    for place in player_places(player) {
        let left = avail.saturating_sub(given).min(speed);
        if left == 0 {
            break;
        }
        let Some(item) = place.capability(host, &ITEM_ENERGY) else { continue };
        given += host.transaction(|host, tx| Ok::<u32, ()>(item.insert(host, tx, left).unwrap_or(0).min(left))).unwrap_or(0);
    }
    given
}

/// Energy.chargeInventory: a charging battery charges the player's other energy items (batteries left out), each
/// up to the battery's transfer.
pub(crate) fn battery_charge(host: &mut dyn ServerHost, player: u128, battery: ItemPlace, transfer: u32) {
    let Some(source) = battery.capability(host, &ITEM_ENERGY) else { return };
    for place in player_places(player) {
        if place == battery {
            continue;
        }
        let Some(stack) = place.with_stack(host, |s| s.project()).flatten() else { continue };
        if is_battery(&stack.item().id(host).unwrap_or_default().to_owned()) {
            continue;
        }
        if source.amount(host) == 0 {
            return;
        }
        let Some(item) = place.capability(host, &ITEM_ENERGY) else { continue };
        moved(host, &source, &item, transfer);
    }
}

// ---- Fluids

/// The fluid's id.
pub(crate) fn fluid_id(host: &dyn Host, r: &FluidResource) -> Option<String> {
    match r.fluid() {
        FluidIdentity::Resolved(k) => k.id(host).map(str::to_owned),
        _ => None,
    }
}

/// The tank's validator: magmatic fluids in the magmator, coolants in the thermo generator and the reactor.
pub(crate) fn takes_fluid(host: &dyn Host, block: &str, fluid: &str) -> bool {
    match machine(block) {
        Some(Mach::Magmator) => magmatic_heat(host, fluid).is_some(),
        Some(Mach::Thermo | Mach::Reactor) => coolant(host, fluid).is_some(),
        _ => false,
    }
}

/// The game's tank at `pos` (its unsided FLUIDS), taking only the machine's fluids. A provider only reads the level,
/// so the tank is taken at each call.
pub(crate) struct FluidGate {
    level: LevelRef,
    pos: Pos,
    block: String,
    insert: bool,
}

impl FluidGate {
    fn inner(&self, host: &mut dyn ServerHost) -> Option<Capability<dyn ResourceHandler<FluidResource>>> {
        self.level.capability(host, &FLUIDS, self.pos, None)
    }
}

impl ResourceHandler<FluidResource> for FluidGate {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.inner(host).map_or(0, |inner| inner.size(host))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.inner(host)?.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner(host).map_or(0, |inner| inner.amount(host, index))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&FluidResource>) -> u32 {
        self.inner(host).map_or(0, |inner| inner.capacity(host, index, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, _index: usize, resource: &FluidResource) -> bool {
        fluid_id(host, resource).is_some_and(|f| takes_fluid(host, &self.block, &f))
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !self.insert || !self.is_valid(host, index, resource) {
            return Ok(0);
        }
        self.inner(host).map_or(Ok(0), |inner| inner.insert_at(host, tx, index, resource, amount).map(|n| n.min(amount)))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        self.inner(host).map_or(Ok(0), |inner| inner.extract_at(host, tx, index, resource, amount).map(|n| n.min(amount)))
    }
}

/// FLUIDS for the magmator, thermo generator and reactor, asked before the game's: the tank takes only its fluids;
/// a reactor part answers with its core's tank.
pub(crate) fn machine_fluids(
    level: &dyn LevelHost,
    at: BlockSide,
    state: BlockState,
    entity: BlockEntityRef,
    offer: &mut BlockCapabilityOffer<'_, dyn ResourceHandler<FluidResource>>,
) {
    let block = level.state_block(state).unwrap_or_default().to_owned();
    let mut pos = at.pos;
    if is_reactor(&block) {
        let Some(data) = level.block_entity_data(entity) else { return };
        if let Some(core) = part_core(&data) {
            pos = core;
        }
    }
    if at.side.is_none() && pos == at.pos {
        return;
    }
    // A part's core has its tank while a reactor stands there.
    if pos != at.pos && !is_reactor(block_in(level, pos)) {
        return;
    }
    offer.offer(|| Box::new(FluidGate { level: at.level, pos, block, insert: true }));
}

// ---- Items: Powah's slot rules (canInsert) in front of the game's slots

/// AbstractTileEntity.canInsert of each machine: what slot `slot` takes.
pub(crate) fn may_insert(host: &dyn Host, block: &str, slot: usize, stack: &ItemStack, data: Option<&Compound>) -> bool {
    let item = stack.item().id(host).unwrap_or_default().to_owned();
    let energy_item = || item_buffer(host, &item).is_some() || crate::holds_energy(stack.item());
    if block == ORB {
        // EnergizingOrbTile.canInsert: an ingredient slot, while no result waits.
        return slot != 0;
    }
    match machine(block) {
        Some(Mach::Furnator) if slot == 1 => host.item_burn_time(stack.item()).is_some_and(|t| t > 0),
        Some(Mach::Hopper) => false,
        Some(Mach::Reactor) => {
            if data.is_some_and(|d| get_i(d, "hz_part", 0) != 0) {
                return false;
            }
            match slot {
                1 => item == "powah:uraninite",
                2 => host.item_burn_time(stack.item()).is_some_and(|t| t > 0) && !has_remainder(&item),
                3 => matches!(item.as_str(), "minecraft:redstone" | "minecraft:redstone_block"),
                4 => crate::machines::solid_coolant(&item).is_some(),
                _ => energy_item(),
            }
        }
        Some(m @ (Mach::EnderCell | Mach::EnderGate)) => {
            if slot == 0 {
                m == Mach::EnderCell && ((is_cell(&item) && !is_creative(&item)) || is_battery(&item))
            } else {
                energy_item()
            }
        }
        Some(Mach::Transmitter) => crate::items::bound(stack).is_some(),
        Some(_) => energy_item(),
        None => true,
    }
}

/// Items whose fuel leaves something behind (a lava bucket): the reactor's carbon slot refuses them.
fn has_remainder(item: &str) -> bool {
    matches!(item, "minecraft:lava_bucket")
}

/// The game's slots at `pos` (its unsided ITEMS) behind the machine's slot rules. A provider only reads the level,
/// so the slots are taken at each call.
pub(crate) struct ItemGate {
    level: LevelRef,
    pos: Pos,
    block: String,
    data: Compound,
}

impl ItemGate {
    fn inner(&self, host: &mut dyn ServerHost) -> Option<Capability<dyn ResourceHandler<ItemResource>>> {
        self.level.capability(host, &ITEMS, self.pos, None)
    }
}

impl ResourceHandler<ItemResource> for ItemGate {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.inner(host).map_or(0, |inner| inner.size(host))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.inner(host)?.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner(host).map_or(0, |inner| inner.amount(host, index))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        let c = self.inner(host).map_or(0, |inner| inner.capacity(host, index, resource));
        if self.block == ORB { c.min(1) } else { c }
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        may_insert(host, &self.block, index, resource.as_stack(), Some(&self.data))
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !self.is_valid(host, index, resource) {
            return Ok(0);
        }
        let Some(inner) = self.inner(host) else { return Ok(0) };
        let mut amount = amount;
        if self.block == ORB {
            // One of each ingredient, into an empty slot, while no result waits (getSlotLimit 1).
            if inner.amount(host, 0) > 0 || inner.amount(host, index) > 0 {
                return Ok(0);
            }
            amount = amount.min(1);
        }
        inner.insert_at(host, tx, index, resource, amount).map(|n| n.min(amount))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if self.block == ORB && index != 0 {
            // EnergizingOrbTile.canExtract: the result only.
            return Ok(0);
        }
        self.inner(host).map_or(Ok(0), |inner| inner.extract_at(host, tx, index, resource, amount).map(|n| n.min(amount)))
    }
}

/// ITEMS for Powah's machines, asked before the game's: their slot rules; a reactor part answers with its core's.
pub(crate) fn machine_items(
    level: &dyn LevelHost,
    at: BlockSide,
    state: BlockState,
    entity: BlockEntityRef,
    offer: &mut BlockCapabilityOffer<'_, dyn ResourceHandler<ItemResource>>,
) {
    let block = level.state_block(state).unwrap_or_default().to_owned();
    let Some(data) = level.block_entity_data(entity) else { return };
    let mut pos = at.pos;
    if is_reactor(&block)
        && let Some(core) = part_core(&data)
    {
        pos = core;
    }
    if at.side.is_none() && pos == at.pos {
        return;
    }
    let data = if pos == at.pos {
        data
    } else {
        let Some(core) = level.block_entity(pos).and_then(|e| level.block_entity_data(e)) else { return };
        core
    };
    // The slots behind: the game's container there (unsided, which this provider leaves to the game).
    if level.has_item_capability(pos, None) == Some(false) {
        return;
    }
    offer.offer(|| Box::new(ItemGate { level: at.level, pos, block, data }));
}
