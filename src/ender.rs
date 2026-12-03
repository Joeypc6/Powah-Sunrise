//! The ender network (EnderNetwork, AbstractEnderTile): each owner's 12 channels of energy, shared by every ender cell
//! and gate of that owner on that channel, saved with the world as Java's WorldSavedData "powah_network" is: on the
//! overworld, as the level attachment `powah:network` (the dimension's `data/sunrise/attachments.dat`), in Java's
//! layout (`network`: per owner `owner_id` and 12 `channels` of `energy_capacity_main_energy` and
//! `energy_stored_main_energy`).
//!
//! A level attachment belongs to the level whose hook is running, so the network is kept in memory for every
//! dimension's ender blocks and goes through the overworld: read at the overworld's first tick, written back at the
//! end of each server tick it changed in (before any save of that tick), and at the overworld's tick as a fallback.
//! Worlds from before 2026-11-26 kept it in `<world>/data/powah_network.txt`; that file is read once and renamed.
//!
//! Each block's buffer (the game's, reached by the ENERGY capability) is its window onto its channel: what others put
//! in or took out since its last tick goes to the network, then the buffer shows the network's amount again.

use crate::common::*;
use mod_api::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// (owner, channel) -> (capacity, stored), as Lollipop's longs.
type Channels = HashMap<(u128, i32), (i64, i64)>;

#[derive(Default)]
pub(crate) struct Ender {
    /// Which world's network is loaded (its folder), once the overworld has been read.
    world: Option<Option<PathBuf>>,
    channels: Channels,
    /// Changed since it was last written to the overworld's attachment.
    dirty: bool,
}

static ENDER: Mutex<Option<Ender>> = Mutex::new(None);

const OVERWORLD: &str = "minecraft:overworld";
const MAX_CHANNELS: i32 = 12;

/// EnderNetwork's saved form, as the overworld's attachment.
type Rows = Vec<(u128, i32, i64, i64)>;

/// The key Sunrise issues for `powah:network` (declared in `register`); None if it was refused.
static NETWORK: Mutex<Option<AttachmentKey<Rows>>> = Mutex::new(None);

/// Declares `powah:network` (saved, not synced), from `Hooks::register`.
pub(crate) fn register(r: &mut dyn Registrar) {
    let d = AttachmentDescriptor::new("powah:network", Vec::new).serialize(AttachmentCodec { encode, decode });
    let key = match r.register_attachment_type(d) {
        Ok(k) => Some(k),
        Err(e) => {
            eprintln!("[powah] ender network attachment refused: {e}");
            None
        }
    };
    *NETWORK.lock().unwrap_or_else(|e| e.into_inner()) = key;
}

fn network_key() -> Option<AttachmentKey<Rows>> {
    NETWORK.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// EnderNetwork.write: `network`, one compound per owner with its 12 channels (Energy.write(nbt, true, false)).
fn encode(rows: &Rows, _context: &CodecContext) -> Result<Option<Compound>, AttachmentError> {
    let mut owners: Vec<u128> = rows.iter().map(|r| r.0).collect();
    owners.sort_unstable();
    owners.dedup();
    let network = owners
        .into_iter()
        .map(|owner| {
            let channels = (0..MAX_CHANNELS)
                .map(|ch| {
                    let (cap, stored) = rows.iter().find(|r| r.0 == owner && r.1 == ch).map_or((0, 0), |r| (r.2, r.3));
                    let mut c = Compound::new();
                    c.insert(java("energy_capacity_main_energy"), Tag::Long(cap));
                    c.insert(java("energy_stored_main_energy"), Tag::Long(stored));
                    Tag::Compound(c)
                })
                .collect();
            let mut o = Compound::new();
            o.insert(java("owner_id"), uuid_tag(owner));
            o.insert(java("channels"), Tag::List(channels));
            Tag::Compound(o)
        })
        .collect();
    let mut out = Compound::new();
    out.insert(java("network"), Tag::List(network));
    Ok(Some(out))
}

/// EnderNetwork.read.
fn decode(c: &Compound, _context: &CodecContext) -> Result<Rows, AttachmentError> {
    let long = |c: &Compound, key: &str| match c.get(&java(key)) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => i64::from(*v),
        _ => 0,
    };
    let mut rows = Vec::new();
    let Some(Tag::List(owners)) = c.get(&java("network")) else { return Ok(rows) };
    for o in owners {
        let Tag::Compound(o) = o else { continue };
        let Some(owner) = uuid_of(o.get(&java("owner_id"))) else { continue };
        let Some(Tag::List(channels)) = o.get(&java("channels")) else { continue };
        for (ch, t) in channels.iter().enumerate().take(MAX_CHANNELS as usize) {
            let Tag::Compound(e) = t else { continue };
            let (cap, stored) = (long(e, "energy_capacity_main_energy"), long(e, "energy_stored_main_energy"));
            if cap != 0 || stored != 0 {
                rows.push((owner, ch as i32, cap, stored));
            }
        }
    }
    Ok(rows)
}

/// The pre-2026-11-26 file: `<owner hex> <channel> <capacity> <stored>` per line.
fn old_file(dir: &std::path::Path) -> PathBuf {
    dir.join("data").join("powah_network.txt")
}

fn read_old_file(dir: &std::path::Path) -> Option<Channels> {
    let text = std::fs::read_to_string(old_file(dir)).ok()?;
    let mut out = Channels::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if let [owner, ch, cap, stored] = f[..]
            && let (Ok(o), Ok(c), Ok(cap), Ok(s)) = (u128::from_str_radix(owner, 16), ch.parse(), cap.parse(), stored.parse())
        {
            out.insert((o, c), (cap, s));
        }
    }
    Some(out)
}

/// `level_tick_pre` of the overworld (the first level the server ticks): the world's network, read from the
/// overworld's attachment the first time in this world (or from the old file, once).
pub(crate) fn load(host: &mut dyn ServerHost) {
    if host.dimension() != OVERWORLD {
        return;
    }
    let dir = host.world_dir();
    let mut g = ENDER.lock().unwrap_or_else(|e| e.into_inner());
    let e = g.get_or_insert_with(Ender::default);
    if e.world.as_ref() == Some(&dir) {
        return;
    }
    e.world = Some(dir.clone());
    e.channels.clear();
    e.dirty = false;
    let Some(key) = network_key() else { return };
    match key.get_existing(host, Holder::Level, |v| v.cloned()) {
        Ok(Some(rows)) => {
            e.channels = rows.into_iter().map(|(o, c, cap, s)| ((o, c), (cap, s))).collect();
        }
        Ok(None) => {
            if let Some(old) = dir.as_deref().and_then(read_old_file) {
                e.channels = old;
                e.dirty = true;
                if let Some(d) = dir.as_deref() {
                    let _ = std::fs::rename(old_file(d), d.join("data").join("powah_network.txt.migrated"));
                }
            }
        }
        // Not readable now (busy, or a decode failure): try again next tick rather than start empty.
        Err(_) => e.world = None,
    }
}

/// Writes a changed network to the overworld's attachment (the game saves it with the world). From
/// `server_tick` (its end, before the tick's saves) and the overworld's `level_tick_post`; any other dimension's
/// host can't reach the overworld's attachment, so it waits for one of those.
pub(crate) fn flush(host: &mut dyn ServerHost) {
    if host.dimension() != OVERWORLD {
        return;
    }
    let rows = {
        let mut g = ENDER.lock().unwrap_or_else(|e| e.into_inner());
        let Some(e) = g.as_mut() else { return };
        if !e.dirty || e.world.as_ref() != Some(&host.world_dir()) {
            return;
        }
        e.dirty = false;
        let mut rows: Vec<(u128, i32, i64, i64)> = e.channels.iter().map(|(&(o, c), &(cap, s))| (o, c, cap, s)).collect();
        rows.sort_unstable();
        rows
    };
    let Some(key) = network_key() else { return };
    if key.set(host, Holder::Level, rows).is_err()
        && let Some(e) = ENDER.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
    {
        e.dirty = true;
    }
}

/// `server_stopped`: drop the closed world's network.
pub(crate) fn forget() {
    *ENDER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The network of the world in play, once the overworld has loaded it; None before (the block waits a tick).
fn with_net<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Channels, &mut bool) -> R) -> Option<R> {
    let mut g = ENDER.lock().unwrap_or_else(|e| e.into_inner());
    let e = g.as_mut()?;
    if e.world.as_ref() != Some(&host.world_dir()) {
        return None;
    }
    let Ender { channels, dirty, .. } = e;
    Some(f(channels, dirty))
}

pub(crate) fn owner(nbt: &Compound) -> Option<u128> {
    uuid_of(nbt.get(&java("owner_id")))
}

pub(crate) fn channel(nbt: &Compound) -> i32 {
    get_i(nbt, "channel", 0).clamp(0, 11)
}

pub(crate) fn max_channels(host: &dyn Host, block: &str) -> i32 {
    let Some((kind, Some(tier))) = kind_tier(block) else { return 0 };
    config_int(host, kind, &format!("Channels.{}Channels", TIERS[tier]), 1).clamp(1, 12)
}

/// The block's buffer shows its channel's energy.
pub(crate) fn sync(host: &dyn ServerHost, _block: &str, e: &mut Fields) {
    let Some(id) = owner(&e.nbt) else {
        set_i(&mut e.nbt, "energy", 0);
        set_i(&mut e.nbt, "hz_shown", 0);
        return;
    };
    let ch = channel(&e.nbt);
    let shown = get_i(&e.nbt, "hz_shown", 0);
    let delta = i64::from(energy(&e.nbt)) - i64::from(shown);
    let Some((cap, stored)) = with_net(host, |n, dirty| {
        let v = n.entry((id, ch)).or_insert((0, 0));
        if delta != 0 {
            v.1 = (v.1 + delta).clamp(0, v.0);
            *dirty = true;
        }
        *v
    }) else {
        // The network isn't loaded yet: keep the buffer as it is until it is.
        return;
    };
    let now = stored.clamp(0, i64::from(i32::MAX)) as i32;
    set_i(&mut e.nbt, "energy", now);
    set_i(&mut e.nbt, "hz_shown", now);
    set_i(&mut e.nbt, "hz_net_cap", cap.clamp(0, i64::from(i32::MAX)) as i32);
}

/// onSlotChanged(0): an energy cell or a battery in slot 0 (IEnderExtender) adds its capacity and energy to the
/// channel, and is used up.
pub(crate) fn extend(host: &dyn ServerHost, _block: &str, e: &mut Fields) {
    let Some(id) = owner(&e.nbt) else { return };
    let Some(stack) = e.items.first().cloned().flatten() else { return };
    let item = stack.item().id(host).unwrap_or_default().to_owned();
    let Some((add_cap, _)) = crate::energy::item_buffer(host, &item) else { return };
    let add_energy = crate::energy::item_energy(&item, &stack);
    let ch = channel(&e.nbt);
    let Some(ok) = with_net(host, |n, dirty| {
        let v = n.entry((id, ch)).or_insert((0, 0));
        let new_cap = v.0 + i64::from(add_cap);
        if add_cap > 0 && new_cap <= i64::MAX / 2 {
            v.0 = new_cap;
            v.1 = (v.1 + i64::from(add_energy)).min(v.0);
            *dirty = true;
            true
        } else {
            false
        }
    }) else {
        return;
    };
    if ok {
        e.items[0] = stack.shrink(1);
        let shown = with_net(host, |n, _| n.get(&(id, ch)).map_or(0, |v| v.1)).unwrap_or(0);
        let now = shown.clamp(0, i64::from(i32::MAX)) as i32;
        set_i(&mut e.nbt, "energy", now);
        set_i(&mut e.nbt, "hz_shown", now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_ender_channels_survive_codec_migration() {
        let owner = 0x1234_5678_90ab_cdef_fedc_ba09_8765_4321;
        let capacity = 5_000_000_000;
        let stored = 3_000_000_000;
        let mut channel = Compound::new();
        channel.insert(java("energy_capacity_main_energy"), Tag::Long(capacity));
        channel.insert(java("energy_stored_main_energy"), Tag::Long(stored));
        let mut owner_tag = Compound::new();
        owner_tag.insert(java("owner_id"), uuid_tag(owner));
        owner_tag.insert(java("channels"), Tag::List(vec![Tag::Compound(channel)]));
        let mut saved = Compound::new();
        saved.insert(java("network"), Tag::List(vec![Tag::Compound(owner_tag)]));

        let context = CodecContext::empty();
        let rows = decode(&saved, &context).unwrap();
        assert_eq!(rows, vec![(owner, 0, capacity, stored)]);
        let saved_again = encode(&rows, &context).unwrap().unwrap();
        assert_eq!(decode(&saved_again, &context).unwrap(), rows);
    }
}
