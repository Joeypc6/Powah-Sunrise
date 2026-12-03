//! Energizing (EnergizingOrbTile, EnergizingRodTile, EnergizingOrbBlock, EnergizingRecipe): rods within range pour
//! their energy into an orb that holds a recipe's ingredients; when it has the recipe's energy, the result replaces
//! them. Recipes are the data's `powah:energizing` type.

use crate::common::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// Energy the rods poured into each orb this tick, by (dimension, orb), until the orb's own tick takes it.
static POURED: Mutex<Option<HashMap<(String, Pos), i32>>> = Mutex::new(None);

fn ingredient_items(host: &dyn Host, json: &str) -> Vec<String> {
    match host.recipe_ingredient(json) {
        Ok(Some(i)) => i.order.clone(),
        _ => Vec::new(),
    }
}

/// EnergizingRecipe.matches: each ingredient in slots 1..6 takes one of the recipe's, and none are left over. The
/// recipe's energy and result.
pub(crate) fn recipe_for(host: &dyn Host, items: &[Option<ItemStack>]) -> Option<(i64, ItemStack)> {
    let stacks: Vec<String> = items.iter().skip(1).flatten().map(|s| s.item().id(host).unwrap_or_default().to_owned()).collect();
    if stacks.is_empty() {
        return None;
    }
    for r in host.recipes_of_type("powah:energizing").iter() {
        let Some(list) = r.json["ingredients"].as_array() else { continue };
        let mut left: Vec<Vec<String>> = list.iter().map(|i| ingredient_items(host, &i.to_string())).collect();
        let all = stacks.iter().all(|s| match left.iter().position(|ids| ids.iter().any(|id| id == s)) {
            Some(i) => {
                left.remove(i);
                true
            }
            None => false,
        });
        if all && left.is_empty() {
            let result = &r.json["result"];
            let Ok(Some(out)) = host.recipe_result(&result.to_string()) else { continue };
            let energy = r.json["energy"].as_i64().unwrap_or(0).max(1);
            return Some((energy, out));
        }
    }
    None
}

/// The ingredients as a key, to look for a recipe only when they change.
fn key(host: &dyn Host, items: &[Option<ItemStack>]) -> String {
    items.iter().skip(1).map(|s| s.as_ref().map_or(String::new(), |s| s.item().id(host).unwrap_or_default().to_owned())).collect::<Vec<_>>().join("|")
}

/// The orb (onSlotChanged, checkRecipe, fillEnergy): its buffer is the recipe's energy, emptied when what it holds
/// changes; what the rods poured comes in; full, the result replaces the ingredients.
pub(crate) fn orb_tick(host: &mut dyn ServerHost, pos: Pos, e: &mut Fields) {
    if e.items.len() < 7 {
        e.items.resize(7, None);
    }
    let k = key(host, &e.items);
    if string_of(e.nbt.get(&java("hz_key"))).as_deref() != Some(k.as_str()) {
        e.nbt.insert(java("hz_key"), Tag::String(java(&k)));
        set_i(&mut e.nbt, "hz_buffer", 0);
        let cap = if e.items[0].is_some() {
            0
        } else {
            recipe_for(host, &e.items).map_or(0, |(en, _)| en.min(i64::from(i32::MAX)) as i32)
        };
        set_i(&mut e.nbt, "hz_buffer_cap", cap);
        // containRecipe: the rods' beams and the client's floating items read it.
        set_i(&mut e.nbt, "contain_recipe", i32::from(cap > 0));
    }
    let dim = host.dimension().to_owned();
    let poured = POURED.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|m| m.remove(&(dim, pos))).unwrap_or(0);
    let cap = get_i(&e.nbt, "hz_buffer_cap", 0);
    if cap <= 0 {
        return;
    }
    let now = get_i(&e.nbt, "hz_buffer", 0).saturating_add(poured);
    if now >= cap {
        if let Some((_, result)) = recipe_for(host, &e.items) {
            e.items = vec![None; 7];
            e.items[0] = Some(result);
        }
        set_i(&mut e.nbt, "hz_buffer", 0);
        set_i(&mut e.nbt, "hz_buffer_cap", 0);
        set_i(&mut e.nbt, "contain_recipe", 0);
        let k = key(host, &e.items);
        e.nbt.insert(java("hz_key"), Tag::String(java(&k)));
    } else {
        set_i(&mut e.nbt, "hz_buffer", now);
    }
}

/// The rod (EnergizingRodTile.postTick): with an orb that holds a recipe, it warms up for 20 ticks, then pours its
/// energy in, up to its transfer a tick and the room the orb has left. Its orb is the one linked (by placing or the
/// wrench), or the first in range, found again when it's gone.
pub(crate) fn rod_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, e: &mut Fields) {
    let Some((_, transfer)) = energy_of(host, block) else { return };
    let mut orb = get_pos(&e.nbt, "OrbPos").filter(|o| block_name(host, level, *o) == ORB);
    if orb.is_none() {
        // EnergizingRodBlock.setOrbPos: the first orb in the cube around it.
        let r = energizing_range(host);
        'search: for x in -r..=r {
            for y in -r..=r {
                for z in -r..=r {
                    let p = [pos[0] + x, pos[1] + y, pos[2] + z];
                    if block_name(host, level, p) == ORB {
                        orb = Some(p);
                        break 'search;
                    }
                }
            }
        }
        match orb {
            Some(o) => {
                e.nbt.insert(java("OrbPos"), int_array(o.to_vec()));
            }
            None => {
                if e.nbt.contains_key(&java("OrbPos")) {
                    e.nbt.remove(&java("OrbPos"));
                }
            }
        }
    }
    let Some(orb) = orb else {
        set_i(&mut e.nbt, "hz_cooldown", 0);
        return;
    };
    let dim = host.dimension().to_owned();
    let orb_data = host.block_entity(level, orb).and_then(|b| b.data(host)).unwrap_or_default();
    let room = {
        let poured = POURED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&(dim.clone(), orb)).copied()).unwrap_or(0);
        get_i(&orb_data, "hz_buffer_cap", 0) - get_i(&orb_data, "hz_buffer", 0) - poured
    };
    let contains = get_i(&orb_data, "contain_recipe", 0) != 0;
    let mut cool = get_i(&e.nbt, "hz_cooldown", 0);
    if contains && energy(&e.nbt) > 0 {
        cool = (cool + 1).min(20);
    } else if cool > 0 {
        cool -= 1;
    }
    set_i(&mut e.nbt, "hz_cooldown", cool);
    if cool >= 20 && room > 0 {
        let fill = energy(&e.nbt).min(transfer).min(room);
        if fill > 0 {
            let left = energy(&e.nbt) - fill;
            set_i(&mut e.nbt, "energy", left);
            *POURED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry((dim, orb)).or_insert(0) += fill;
        }
    }
}

/// EnergizingOrbBlock.onBlockActivated: a held item goes in, one, while no result waits; otherwise the last thing in
/// it comes out to the player. Through the orb's slots (the fork's ITEMS) and the hand's place, in one transaction.
pub(crate) fn use_orb(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, player: PlayerRef, hand: Hand) -> Option<InteractionResult> {
    let slots = level.capability(host, &ITEMS, pos, None)?;
    let held = ItemPlace::PlayerHand { player: player.uuid(), hand };
    let result_waits = slots.amount(host, 0) > 0;
    if let Some(res) = held.resource(host).filter(|_| !result_waits) {
        let done = host.transaction(|host, tx| {
            let Some(slot) = (1..7).find(|i| slots.amount(host, *i) == 0) else { return Err(()) };
            if held.extract(host, tx, &res, 1).unwrap_or(0) != 1 || slots.insert_at(host, tx, slot, &res, 1).unwrap_or(0) != 1 {
                return Err(());
            }
            Ok(())
        });
        if done.is_ok() {
            return Some(InteractionResult::Success);
        }
    }
    let done = host.transaction(|host, tx| {
        let Some(slot) = (0..7).rev().find(|i| slots.amount(host, *i) > 0) else { return Err(()) };
        let Some(res) = slots.resource(host, slot) else { return Err(()) };
        let n = slots.amount(host, slot);
        if slots.extract_at(host, tx, slot, &res, n).unwrap_or(0) != n {
            return Err(());
        }
        // Into the hand when empty, else the inventory, else at the player's feet (ItemAccess.insert).
        held.insert(host, tx, &res, n).unwrap_or(0);
        Ok(())
    });
    Some(if done.is_ok() { InteractionResult::Success } else { InteractionResult::Pass })
}
