//! Powah's items with behaviour: binding cards (BindingCardItem), the wrench (WrenchItem), batteries (BatteryItem),
//! the photoelectric pane (PhotoelectricPaneItem) and the energy items' tooltips and bars (EnergyItem). Every change
//! is the server's, written to the item where it lies through its place (`ItemPlace`) in a transaction.

use crate::common::*;
use crate::energy::{self, CustomData, Glint, custom, set_custom};
use mod_api::*;

pub(crate) const CARD: &str = "powah:binding_card";
pub(crate) const CARD_DIM: &str = "powah:binding_card_dim";
pub(crate) const WRENCH: &str = "powah:wrench";
const WRENCH_MODES: [&str; 3] = ["config", "link", "rotate"];

/// The card's `bound_player_id` (a UUID, saved as Java saves one) and `bound_player_name`.
pub(crate) fn bound(stack: &ItemStack) -> Option<(u128, String)> {
    let c = stack.get(&CustomData)?;
    let id = uuid_of(c.get(&java("bound_player_id")))?;
    Some((id, string_of(c.get(&java("bound_player_name"))).unwrap_or_default()))
}

pub(crate) fn wrench_mode(stack: &ItemStack) -> usize {
    stack.get(&CustomData).map_or(0, |c| get_i(&c, "WrenchMode", 0).clamp(0, 2) as usize)
}

fn wrench_line(host: &dyn ClientHost, mode: usize) -> String {
    lang(host, &format!("info.powah.wrench.mode.{}", WRENCH_MODES[mode]), WRENCH_MODES[mode]).replacen("%s", "§e", 1)
}

pub(crate) fn charging(stack: &ItemStack) -> bool {
    stack.get(&CustomData).is_some_and(|c| get_i(&c, "charging", 0) != 0)
}

/// The stack at `place` changed by `f`, in a transaction: true when it was written.
pub(crate) fn rewrite(host: &mut dyn ServerHost, place: &ItemPlace, f: impl FnOnce(&mut ItemStack)) -> bool {
    let Some(old) = place.with_stack(host, |s| s.project()).flatten() else { return false };
    let mut new = old.clone();
    f(&mut new);
    if new == old {
        return true;
    }
    let n = old.count();
    host.transaction(|host, tx| {
        let res = ItemResource::of(&old);
        if place.extract(host, tx, &res, n).unwrap_or(0) != n || place.insert(host, tx, &ItemResource::of(&new), n).unwrap_or(0) != n {
            return Err(());
        }
        Ok(())
    })
    .is_ok()
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: Text) {
    let _ = player.action_bar(host, line);
}

/// `use_item` on the server (onItemRightClick): the wrench's and the battery's sneak-use, and binding a card.
pub(crate) fn use_item(host: &mut dyn ServerHost, stack: &ItemStack, hand: Hand) -> Option<InteractionResult> {
    let player = host.players().acting_player()?;
    let item = stack.item().id(host).unwrap_or_default().to_owned();
    let place = held_place(host, player, hand);
    let sneak = sneaking(host, player);
    if item == WRENCH {
        // WrenchItem.onItemRightClick: sneaking, the next mode, said on the action bar.
        if !sneak {
            return None;
        }
        let next = (wrench_mode(stack) + 1) % 3;
        rewrite(host, &place, |s| {
            let mut c = custom(s);
            c.insert(java("WrenchMode"), Tag::Int(next as i32));
            set_custom(s, c);
        });
        let line = tr(&format!("info.powah.wrench.mode.{}", WRENCH_MODES[next]), vec![Text::literal("")], "gray");
        tell(host, player, line);
        return Some(InteractionResult::Success);
    }
    if is_battery(&item) {
        // BatteryItem.onItemRightClick: sneaking switches charging (shown as the enchantment glint).
        if !sneak {
            return None;
        }
        let on = !charging(stack);
        rewrite(host, &place, |s| {
            let mut c = custom(s);
            c.insert(java("charging"), Tag::Byte(i8::from(on)));
            set_custom(s, c);
            if on {
                let _ = s.set(&Glint, true);
            } else {
                s.remove(&Glint);
            }
        });
        return Some(InteractionResult::Success);
    }
    if item != CARD && item != CARD_DIM {
        return None;
    }
    match bound(stack) {
        None => {
            let name = player.name(host).unwrap_or_default().to_owned();
            rewrite(host, &place, |s| {
                let mut c = custom(s);
                c.insert(java("bound_player_id"), uuid_tag(player.uuid()));
                c.insert(java("bound_player_name"), Tag::String(java(&name)));
                set_custom(s, c);
            });
            Some(InteractionResult::Success)
        }
        Some((id, name)) if id != player.uuid() => {
            // "chat.powah.no.binding": someone else's card.
            tell(host, player, tr("chat.powah.no.binding", vec![Text::literal(name)], "dark_red"));
            Some(InteractionResult::Success)
        }
        Some(_) => None,
    }
}

/// `item_bar`: BatteryItem.showDurabilityBar (while not full) and Forge's colour (green to red as it empties).
pub(crate) fn item_bar(host: &dyn ClientHost, stack: &ItemStack, bar: &mut Option<(i32, u32)>) {
    let item = stack.item().id(host).unwrap_or_default().to_owned();
    if !is_battery(&item) {
        return;
    }
    let Some((cap, _)) = energy::item_buffer(host, &item) else { return };
    let stored = energy::item_energy(&item, stack);
    if cap <= 0 || stored >= cap {
        return;
    }
    let durability = 1.0 - f64::from(stored) / f64::from(cap);
    let width = (13.0 - durability * 13.0).round().clamp(0.0, 13.0) as i32;
    // MathHelper.hsvToRGB(max(0, 1 - durability) / 3, 1, 1).
    let hue = (1.0 - durability).max(0.0) / 3.0;
    let h6 = hue * 6.0;
    let x = 1.0 - (h6 % 2.0 - 1.0).abs();
    let (r, g, b) = if h6 < 1.0 { (1.0, x, 0.0) } else { (x, 1.0, 0.0) };
    let rgb = ((r * 255.0) as u32) << 16 | ((g * 255.0) as u32) << 8 | (b * 255.0) as u32;
    *bar = Some((width, rgb));
}

/// The tooltips: the wrench's mode, an energy item's stored energy and I/O (EnergyItem), a card's owner.
pub(crate) fn tooltip(host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let item = stack.item().id(host).unwrap_or_default().to_owned();
    if item == WRENCH {
        lines.push((legacy(&format!("§7{}", wrench_line(host, wrench_mode(stack)))), u32::MAX));
        return;
    }
    if !is_battery(&item) && let Some(lines_of) = block_energy_lines(host, &item, stack) {
        lines.extend(lines_of.into_iter().map(|l| (legacy(&l), u32::MAX)));
        return;
    }
    if let Some((cap, io)) = energy::item_buffer(host, &item) {
        let stored = i64::from(energy::item_energy(&item, stack));
        let s = lang(host, "info.lollipop.fe.stored", "%s / %s FE")
            .replacen("%s", &add_commas(stored), 1)
            .replacen("%s", &num_format(i64::from(cap)), 1);
        lines.push((legacy(&format!("§7{}: §8{s}", lang(host, "info.lollipop.stored", "Stored"))), u32::MAX));
        let m = lang(host, "info.lollipop.fe.pet.tick", "%s FE/t").replacen("%s", &num_format(i64::from(io)), 1);
        lines.push((legacy(&format!("§7{}: §8{m}", lang(host, "info.lollipop.max.io", "Max I/O"))), u32::MAX));
        return;
    }
    if item != CARD && item != CARD_DIM {
        return;
    }
    let line = match bound(stack) {
        Some((_, name)) => format!("§7{}", lang(host, "info.lollipop.owner", "Owner: %s").replacen("%s", &format!("§e{name}"), 1)),
        None => format!("§8{}", lang(host, "info.powah.click.to.bind", "Right click to bind")),
    };
    lines.push((legacy(&line), u32::MAX));
}

/// AbstractEnergyBlock.addInformation for a Powah energy block's item (Lollipop's EnergyBlockItem: the block's config
/// capacity and transfer, by its transfer type): stored (when it has a capacity), max I/O or max extract / receive,
/// what a generator generates (the reactor: its generation factor), then an empty line.
fn block_energy_lines(host: &dyn ClientHost, item: &str, stack: &ItemStack) -> Option<Vec<String>> {
    let (kind, Some(tier)) = kind_tier(item)? else { return None };
    let file = match kind {
        "energizing_rod" => "energizing",
        "energizing_orb" => return None,
        _ => kind,
    };
    let (cap, transfer) = if machine(item).is_some_and(Mach::generator) { energy_of(host, item)? } else { tier_values(host, file, tier) };
    let t = transfer_type(item);
    let ext = if matches!(t, Transfer::All | Transfer::Extract) { i64::from(transfer) } else { 0 };
    let re = if matches!(t, Transfer::All | Transfer::Receive) { i64::from(transfer) } else { 0 };
    let per_tick = |v: i64| lang(host, "info.lollipop.fe.pet.tick", "%s FE/t").replacen("%s", &num_format(v), 1);
    let mut out = Vec::new();
    if cap > 0 {
        let stored = i64::from(energy::item_energy(item, stack));
        let s = lang(host, "info.lollipop.fe.stored", "%s / %s FE").replacen("%s", &add_commas(stored), 1).replacen("%s", &num_format(i64::from(cap)), 1);
        out.push(format!("§7{}: §8{s}", lang(host, "info.lollipop.stored", "Stored")));
    }
    if ext + re > 0 {
        if ext == re {
            out.push(format!("§7{}: §8{}", lang(host, "info.lollipop.max.io", "Max I/O"), per_tick(ext)));
        } else {
            if ext > 0 {
                out.push(format!("§7{}: §8{}", lang(host, "info.lollipop.max.extract", "Max Extract"), per_tick(ext)));
            }
            if re > 0 {
                out.push(format!("§7{}: §8{}", lang(host, "info.lollipop.max.receive", "Max Receive"), per_tick(re)));
            }
        }
    }
    match machine(item) {
        Some(Mach::Reactor) => out.push(format!(
            "§7{}: §8{}",
            lang(host, "info.powah.generation.factor", "Generation Factor"),
            per_tick(i64::from(generation_of(host, item)))
        )),
        Some(m) if m.generator() => {
            out.push(format!("§7{}: §8{}", lang(host, "info.lollipop.generates", "Generates"), per_tick(i64::from(generation_of(host, item)))))
        }
        _ => {}
    }
    out.push(String::new());
    Some(out)
}

/// `item_interact_mob` (BindingCardItem / PhotoelectricPaneItem.itemInteractionForEntity): a binding card used on an
/// enderman or an endermite becomes a dimensional card, keeping whom it is bound to; a photoelectric pane becomes a
/// lens of ender (one used, unless creative). The mob is taken away with the enderman's death sound, no loot.
pub(crate) fn interact_mob(host: &mut dyn ServerHost, entity: i32, kind: &str, stack: &ItemStack) -> Option<bool> {
    let item = stack.item().id(host).unwrap_or_default().to_owned();
    let ender = kind == "minecraft:enderman" || kind == "minecraft:endermite";
    // AerialPearlItem: on a zombie, a zombie villager or a husk, a player aerial pearl.
    let zombie = matches!(kind, "minecraft:zombie" | "minecraft:zombie_villager" | "minecraft:husk");
    let (made, sound) = match item.as_str() {
        CARD if ender && general_bool(host, "binding_card_dim", true) => (CARD_DIM, "minecraft:entity.enderman.death"),
        "powah:photoelectric_pane" if ender && general_bool(host, "lens_of_ender", true) => ("powah:lens_of_ender", "minecraft:entity.enderman.death"),
        "powah:aerial_pearl" if zombie && general_bool(host, "player_aerial_pearl", true) => ("powah:player_aerial_pearl", "minecraft:entity.zombie.death"),
        _ => return None,
    };
    let mob = host.entity(entity as u32)?;
    let at = mob.position(host)?;
    let level = mob.level(host)?;
    // The player using it: the acting one, else the nearest holding it.
    let mut player = host.players().acting_player();
    if player.is_none() {
        let mut best = f64::MAX;
        let mut online = Vec::new();
        let _ = level.visit_online_players(&*host, &mut |p| {
            online.push(p);
            std::ops::ControlFlow::Continue(())
        });
        for p in online {
            let place = held_place(host, p, Hand::Main);
            if place.with_stack(host, |s| s.project()).flatten().is_some_and(|s| s.item() == stack.item()) {
                let d = p.entity().distance_to_sqr(host, at).unwrap_or(f64::MAX);
                if d < best {
                    best = d;
                    player = Some(p);
                }
            }
        }
    }
    let player = player?;
    let hand = held_place(host, player, Hand::Main);
    let ok = if item == CARD {
        let mut card = stack_of(host, made, 1)?;
        let mut kept = Compound::new();
        let c = custom(stack);
        for key in ["bound_player_id", "bound_player_name"] {
            if let Some(v) = c.get(&java(key)) {
                kept.insert(java(key), v.clone());
            }
        }
        set_custom(&mut card, kept);
        host.transaction(|host, tx| match hand.exchange(host, tx, &ItemResource::of(&card), 1).unwrap_or(0) {
            1 => Ok(()),
            _ => Err(()),
        })
        .is_ok()
    } else {
        let lens = stack_of(host, made, 1)?;
        let creative = player.has_infinite_materials(host).unwrap_or(false);
        host.transaction(|host, tx| {
            let res = ItemResource::of(stack);
            if !creative && hand.extract(host, tx, &res, 1).unwrap_or(0) != 1 {
                return Err(());
            }
            // What doesn't fit in the hand goes to the inventory, else at the player's feet.
            hand.insert(host, tx, &ItemResource::of(&lens), 1).unwrap_or(0);
            Ok(())
        })
        .is_ok()
    };
    if !ok {
        return None;
    }
    let _ = level.play_sound(host, sound, at, SoundSource::Hostile, 0.5, 1.0, None);
    mob.discard(host);
    Some(true)
}

// ---- The wrench on a block (WrenchItem.onItemUseFirst)

/// CableBlock.getHitSide: the arm a click lands on (outer 0.4 of each side), by the order Java tests them.
pub(crate) fn cable_hit_side(hit: &BlockHit, pos: Pos) -> Option<usize> {
    let (x, y, z) = (hit.point[0] - f64::from(pos[0]), hit.point[1] - f64::from(pos[1]), hit.point[2] - f64::from(pos[2]));
    let inner = |v: f64| v > 0.0 && v < 0.4;
    let outer = |v: f64| v > 0.6 && v < 1.0;
    if inner(x) {
        Some(4)
    } else if outer(x) {
        Some(5)
    } else if inner(z) {
        Some(2)
    } else if outer(z) {
        Some(3)
    } else if outer(y) {
        Some(1)
    } else if inner(y) {
        Some(0)
    } else {
        None
    }
}

/// The wrench used on a block: the cable's side config (CONFIG), linking a rod and an orb (LINK); ROTATE does
/// nothing on Powah's blocks (only the rods and orb are IWrenchable, for LINK).
pub(crate) fn wrench_on(host: &mut dyn ServerHost, click: &BlockClick<'_>, stack: &ItemStack) -> Option<InteractionResult> {
    let player = host.player(click.player)?;
    let level = player.level(host)?;
    let pos = click.pos;
    let block = block_name(host, level, pos);
    let mode = wrench_mode(stack);
    let hand = held_place(host, player, click.hand);
    if mode == 0 && is_cable(&block) {
        if let Some(side) = cable_hit_side(&click.hit, pos)
            && let Some(entity) = host.block_entity(level, pos)
            && let Some(mut data) = entity.data(host)
        {
            let mut s = sides(&block, &data);
            s[side] = s[side].next(Transfer::All);
            set_sides(&mut data, s);
            let _ = entity.replace_data(host, data);
            crate::machines::mark_dirty(host.dimension(), pos);
        }
        return Some(InteractionResult::Success);
    }
    if mode == 1 && (is_rod(&block) || block == ORB) {
        // EnergizingRodBlock / EnergizingOrbBlock.onWrench: one end remembered on the wrench, then the other links.
        let (mine, other) = if is_rod(&block) { ("RodPos", "OrbPos") } else { ("OrbPos", "RodPos") };
        let c = custom(stack);
        let (rod, orb) = match get_pos(&c, other) {
            Some(o) => {
                if is_rod(&block) {
                    (pos, o)
                } else {
                    (o, pos)
                }
            }
            None => {
                rewrite(host, &hand, |s| {
                    let mut c = custom(s);
                    c.insert(java(mine), int_array(pos.to_vec()));
                    set_custom(s, c);
                });
                tell(host, player, tr("chat.powah.wrench.link.start", Vec::new(), "yellow"));
                return Some(InteractionResult::Success);
            }
        };
        let ok = is_rod(&block_name(host, level, rod)) && block_name(host, level, orb) == ORB && {
            let d = (0..3).map(|i| f64::from(rod[i] - orb[i]).powi(2)).sum::<f64>().sqrt();
            d as i32 <= energizing_range(host)
        };
        if ok && let Some(entity) = host.block_entity(level, rod) {
            let mut c = Compound::new();
            c.insert(java("OrbPos"), int_array(orb.to_vec()));
            let _ = entity.merge_data(host, c);
        }
        let (key, color) = if ok { ("chat.powah.wrench.link.done", "gold") } else { ("chat.powah.wrench.link.fail", "red") };
        tell(host, player, tr(key, Vec::new(), color));
        rewrite(host, &hand, |s| {
            let mut c = custom(s);
            c.remove(&java(other));
            c.remove(&java(mine));
            set_custom(s, c);
        });
        return Some(InteractionResult::Success);
    }
    None
}
