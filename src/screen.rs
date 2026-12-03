//! The screens (Lollipop's AbstractContainerScreen, AbstractEnergyScreen, AbstractTileScreen, and Powah's
//! EnergyCellScreen, FurnatorScreen, MagmatorScreen, ThermoScreen, SolarScreen, DischargerScreen, EnergyHopperScreen,
//! PlayerTransmitterScreen, EnderCellScreen, ReactorScreen, CableScreen), drawn from Powah's and Lollipop's textures;
//! and their buttons (NextEnergyConfigPacket, NextRedstoneModePacket, SetChannelPacket, SwitchGenModePacket), checked
//! and applied on the server.

use crate::common::*;
use crate::machines::*;
use mod_api::prelude::*;
use mod_api::*;
use mod_api::client::hud_layout::{Blend, PoseOp};

/// The live data, at least `DATA_SLOTS` long (what the server fills): slots that haven't arrived yet (the first
/// frames after opening) read 0, as vanilla's ContainerData starts, so the screens' fixed indices never run past
/// the end.
fn slots(data: &[i32]) -> std::borrow::Cow<'_, [i32]> {
    const _: () = assert!(D_R_RUNNING < DATA_SLOTS);
    if data.len() >= DATA_SLOTS {
        std::borrow::Cow::Borrowed(data)
    } else {
        let mut v = data.to_vec();
        v.resize(DATA_SLOTS, 0);
        std::borrow::Cow::Owned(v)
    }
}

/// The client's screen for one opening of a Powah menu (`register_menu_screen`): the layout for the block it opened
/// on, drawn, clicked and hovered from the menu's live data.
pub(crate) fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let block = open.block?.to_owned();
    let screen = MenuScreen::new(layout(&block)?);
    let (on_draw, on_click, on_tooltip) = (block.clone(), block.clone(), block);
    Some(
        screen
            .with_draw(move |host, frame, ctx| draw(host, &on_draw, &slots(frame.data), ctx, frame.origin))
            .with_click(move |_host, frame, right| {
                if right { None } else { click(&on_click, &slots(frame.data), frame.at) }
            })
            .with_tooltip(move |host, frame, _slot, lines| {
                let mut own = Vec::new();
                tooltip(host, &on_tooltip, &slots(frame.data), frame.at, &mut own);
                lines.extend(own.iter().map(|l| (legacy(l), u32::MAX)));
            }),
    )
}

pub(crate) fn layout(block: &str) -> Option<MenuScreenLayout> {
    if is_cable(block) {
        // CableScreen: Textures.CABLE (153x29) and no inventory.
        return Some(MenuScreenLayout {
            width: 153.0,
            height: 29.0,
            slots: vec![None],
            inventory_y: -100_000.0,
            inventory_x: -100_000.0,
            own_labels: true,
            own_background: true,
            ..MenuScreenLayout::default()
        });
    }
    let m = machine(block)?;
    let (_, w, h, inv_y) = m.screen();
    Some(MenuScreenLayout {
        width: w,
        height: h,
        slots: m.slots().iter().enumerate().map(|(i, s)| m.slot_shown(i).then_some(slot_at(*s))).collect(),
        // addPlayerInventory(8, y, 4): Lollipop's 4-pixel gap above the hotbar is vanilla's.
        inventory_y: inv_y,
        inventory_x: 8.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    })
}

const BUTTON_OV: &str = "lollipop:gui/container/button_ov";

/// AbstractEnergyScreen.getSideButtonOffsets(6), by Direction index.
const SIDE_OFFSETS: [[f32; 2]; 6] = [[0.0, 6.0], [0.0, -6.0], [0.0, 0.0], [6.0, 6.0], [-6.0, 0.0], [6.0, 0.0]];

/// The side buttons' places from the screen's corner (x + xSize + 8 + offset, y + 4 + 10 + offset), 5x5 each.
fn side_rect(i: usize) -> [f32; 4] {
    [176.0 + 8.0 + SIDE_OFFSETS[i][0], 14.0 + SIDE_OFFSETS[i][1], 5.0, 5.0]
}
const ALL_RECT: [f32; 4] = [176.0 + 14.0, 8.0, 5.0, 5.0];
const REDSTONE_RECT: [f32; 4] = [176.0 + 2.0, 34.0, 9.0, 8.0];
/// CableScreen: the side's config button at 5,5 and the redstone button at xSize-21+2, 7+3.
const CABLE_CONFIG_RECT: [f32; 4] = [5.0, 5.0, 18.0, 19.0];
const CABLE_REDSTONE_RECT: [f32; 4] = [153.0 - 21.0 + 2.0, 10.0, 9.0, 8.0];

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// Texture.CONFIG: the side button's picture for its Transfer.
fn config_uv(t: Transfer) -> [f32; 2] {
    match t {
        Transfer::All => [28.0, 16.0],
        Transfer::Extract => [33.0, 16.0],
        Transfer::Receive => [38.0, 16.0],
        Transfer::None => [43.0, 16.0],
    }
}

/// Texture.REDSTONE: IGNORE, ON, OFF.
fn redstone_uv(mode: i32) -> [f32; 2] {
    [[38.0, 0.0], [38.0, 8.0], [47.0, 0.0]][mode.clamp(0, 2) as usize]
}

fn sprite(draw: &mut dyn DrawContext, texture: &str, o: [f32; 2], at: [f32; 2], uv: [f32; 4]) {
    draw.sprite(texture, uv, [o[0] + at[0], o[1] + at[1], uv[2], uv[3]], None);
}

fn fluid_name(kind: i32) -> &'static str {
    match kind {
        1 => "minecraft:water",
        2 => "minecraft:lava",
        _ => "minecraft:empty",
    }
}

/// Draw.gaugeV: a tank's fluid from the bottom of `rect`, `part` full: the fluid's still texture (its first frame) in
/// 16-pixel tiles, the top one cut to fit (a `Blit` of part of the texture), water in its biome-default tint. Another
/// mod's fluid is drawn by `DrawContext::fluid`, whole squares, and its colour above them.
fn fluid_gauge(draw: &mut dyn DrawContext, kind: i32, rect: [f32; 4], part: f32) {
    let h = (rect[3] * part.clamp(0.0, 1.0)).floor() as i32;
    if h <= 0 {
        return;
    }
    let (x, w, bottom) = (rect[0].round() as i32, rect[2] as i32, (rect[1] + rect[3]).round() as i32);
    let texture = match kind {
        // water_still.png: 32 frames of 16; lava_still.png: 20.
        1 => Some(("block/water_still", 512, 0xFF3F_76E4u32)),
        2 => Some(("block/lava_still", 320, 0xFFFF_FFFF)),
        _ => None,
    };
    if let Some((tex, tex_h, color)) = texture {
        let painted = draw.draw_gui(&mut |c: &mut dyn GuiCanvas| {
            let mut drawn = 0;
            while drawn < h {
                let piece = (h - drawn).min(16);
                let dst = [x as f32, (bottom - drawn - piece) as f32, w as f32, piece as f32];
                c.blit(tex, dst, GuiBlitRegion::new([0.0, (16 - piece) as f32], [w, piece], [16, tex_h]), color, Blend::Textured)?;
                drawn += piece;
            }
            Ok(())
        });
        if painted.is_ok() {
            return;
        }
    }
    let wf = rect[2];
    let mut drawn = 0.0;
    while drawn + wf <= h as f32 {
        draw.fluid(fluid_name(kind), [rect[0], bottom as f32 - drawn - wf], wf);
        drawn += wf;
    }
    if (h as f32) > drawn {
        draw.fill([rect[0], bottom as f32 - h as f32, wf, h as f32 - drawn], 0xFF88_88AA);
    }
}

fn title(host: &dyn ClientHost, block: &str) -> String {
    lang(host, &format!("block.powah.{}", block.trim_start_matches("powah:")), block)
}

fn cable_draw(host: &dyn ClientHost, block: &str, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2]) {
    let tex = "powah:gui/container/cable";
    sprite(draw, tex, o, [0.0, 0.0], [0.0, 0.0, 153.0, 29.0]);
    let side = data[D_CHANNEL].clamp(0, 5) as usize;
    // CABLE_ALL/OUT/IN/OFF, 18x19 at 153/171/189/207,0.
    let u = [153.0, 171.0, 189.0, 207.0][Transfer::from(data[D_SIDES + side]) as usize];
    sprite(draw, tex, o, [CABLE_CONFIG_RECT[0], CABLE_CONFIG_RECT[1]], [u, 0.0, 18.0, 19.0]);
    sprite(draw, BUTTON_OV, o, [CABLE_REDSTONE_RECT[0] - 2.0, CABLE_REDSTONE_RECT[1] - 4.0], [23.0, 0.0, 15.0, 16.0]);
    let uv = redstone_uv(data[D_REDSTONE]);
    sprite(draw, BUTTON_OV, o, [CABLE_REDSTONE_RECT[0], CABLE_REDSTONE_RECT[1]], [uv[0], uv[1], 9.0, 8.0]);
    let t = title(host, block);
    let tw = draw.text_width(&t);
    draw.text(&t, [o[0] + (76.0 - (tw / 2.0).floor()), o[1] - 14.0], 0xFF99_9999, true);
    let name = lang(host, &format!("info.lollipop.side.{}", FACE_NAMES[side]), FACE_NAMES[side]).replacen("%s", "", 1);
    let nw = draw.text_width(&name);
    draw.text(&name, [o[0] + (76.0 - (nw / 2.0).floor()), o[1] + 10.0], 0xFF55_5555, false);
}

pub(crate) fn draw(host: &dyn ClientHost, block: &str, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2]) {
    if data.len() < DATA_SLOTS {
        return;
    }
    if is_cable(block) {
        cable_draw(host, block, data, draw, o);
        return;
    }
    let Some(m) = machine(block) else { return };
    let (tex, w, h, _) = m.screen();
    let (stored, cap) = (i64::from(wide(data, D_ENERGY)), i64::from(wide(data, D_CAPACITY)));
    let part = |v: i64, of: i64| if of > 0 { (v as f64 / of as f64).clamp(0.0, 1.0) as f32 } else { 0.0 };
    sprite(draw, tex, o, [0.0, 0.0], [0.0, 0.0, w, h]);
    match m {
        Mach::EnderCell | Mach::EnderGate => {
            // ENDER_CELL_GAUGE (139x37 at 0,164) at 31,6; the channel buttons (12x12, at 176,0 for the chosen one,
            // 188,0 the others) at 5 + 14i, 55, with their numbers.
            let fill = (139.0 * part(stored, cap)).floor();
            if fill > 0.0 {
                sprite(draw, tex, o, [31.0, 6.0], [0.0, 164.0, fill, 37.0]);
            }
            let max = data[D_CHANNELS].clamp(0, 12);
            for i in 0..max {
                let u = if i == data[D_CHANNEL] { 176.0 } else { 188.0 };
                sprite(draw, tex, o, [5.0 + 14.0 * i as f32, 55.0], [u, 0.0, 12.0, 12.0]);
            }
            // EnderCellScreen: the numbers at half size (matrix.scale(0.5)), at (19 + 28(i-1), 119) in that scale.
            let (ox, oy) = ((o[0] * 2.0).round(), (o[1] * 2.0).round());
            let _ = draw.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                c.scope(&[PoseOp::Scale(0.5, 0.5)], None, &mut |c: &mut dyn GuiCanvas| {
                    for i in 1..13 {
                        let f = if i > 9 { -2.0 } else { 0.0 };
                        let x = ox + 19.0 + 28.0 * (i - 1) as f32 + f;
                        let colour: u32 = if i <= max { 0xFF3E_8087 } else { 0x723E_8087 };
                        c.text(&Text::literal(i.to_string()), [x, oy + 119.0], colour, false)?;
                    }
                    Ok(())
                })
            });
        }
        Mach::Cell | Mach::Transmitter => {
            // drawScalableW(subSized) at 31,6; the transmitter's light (6x6 at 176,0) at 9,5 with a card in.
            if m == Mach::Transmitter && data[D_BURNING] != 0 {
                sprite(draw, tex, o, [9.0, 5.0], [176.0, 0.0, 6.0, 6.0]);
            }
            let fill = (139.0 * part(stored, cap)).floor();
            if fill > 0.0 {
                sprite(draw, tex, o, [31.0, 6.0], [0.0, 141.0, fill, 37.0]);
            }
        }
        Mach::Solar | Mach::Discharger | Mach::Hopper => {
            // WIDE_ENERGY_GAUGE / DISCHARGER_GAUGE (164x37), drawScalableW at 6,6.
            let v = if m == Mach::Discharger { 166.0 } else { 141.0 };
            let fill = (164.0 * part(stored, cap)).floor();
            if fill > 0.0 {
                sprite(draw, tex, o, [6.0, 6.0], [0.0, v, fill, 37.0]);
            }
        }
        Mach::Reactor => {
            // REACTOR_GAUGE (14x39 at 176,0) at 5,5; uraninite (5x48 at 190,16) at 103,13; carbon (5x16 at 190,0)
            // at 51,6; redstone (195,0) at 51,52; coolant (200,0) at 140,52; temperature (4x18 at 205,0) at 114,28;
            // all filled from the bottom (drawScalableH).
            let gauge = |draw: &mut dyn DrawContext, v: f32, at: [f32; 2], uv: [f32; 4]| {
                let gh = (uv[3] * v.clamp(0.0, 1.0)).floor();
                if gh > 0.0 {
                    sprite(draw, tex, o, [at[0], at[1] + uv[3] - gh], [uv[0], uv[1] + uv[3] - gh, uv[2], gh]);
                }
            };
            let tk = |i: usize| part(i64::from(wide(data, D_R_FUEL + i * 4)), i64::from(wide(data, D_R_FUEL + i * 4 + 2)));
            gauge(draw, part(stored, cap), [5.0, 5.0], [176.0, 0.0, 14.0, 39.0]);
            gauge(draw, tk(0), [103.0, 13.0], [190.0, 16.0, 5.0, 48.0]);
            gauge(draw, tk(1), [51.0, 6.0], [190.0, 0.0, 5.0, 16.0]);
            gauge(draw, tk(2), [51.0, 52.0], [195.0, 0.0, 5.0, 16.0]);
            gauge(draw, tk(3), [140.0, 52.0], [200.0, 0.0, 5.0, 16.0]);
            gauge(draw, tk(4), [114.0, 28.0], [205.0, 0.0, 4.0, 18.0]);
            if data[D_FLUID] != 0 {
                fluid_gauge(draw, data[D_FLUID], [o[0] + 157.0, o[1] + 5.0, 14.0, 65.0], part(i64::from(data[D_FLUID_AMOUNT]), 1000));
            }
            // The generation mode button (8x8 at 224,0 off / 224,8 on) at -11,10, on REACTOR_GEN_MODE_BG at -15,6.
            sprite(draw, tex, o, [-15.0, 6.0], [209.0, 0.0, 15.0, 16.0]);
            let v = if data[D_R_GEN_MODE] != 0 { 8.0 } else { 0.0 };
            sprite(draw, tex, o, [-11.0, 10.0], [224.0, v, 8.0, 8.0]);
        }
        Mach::Furnator | Mach::Magmator | Mach::Thermo => {
            // The energy gauge (14x39 at 176,0), filled from the bottom, at 5,5.
            let gh = (39.0 * part(stored, cap)).floor();
            if gh > 0.0 {
                sprite(draw, tex, o, [5.0, 5.0 + 39.0 - gh], [176.0, 39.0 - gh, 14.0, gh]);
            }
            if m == Mach::Furnator {
                // The carbon gauge (4x16 at 190,0) at 110,18, and the fire (11x18 at 176,39) at 94,43 while burning.
                let ch = (16.0 * part(i64::from(wide(data, D_FUEL)), i64::from(wide(data, D_FUEL_MAX)))).floor();
                if ch > 0.0 {
                    sprite(draw, tex, o, [110.0, 18.0 + 16.0 - ch], [190.0, 16.0 - ch, 4.0, ch]);
                }
                if data[D_BURNING] != 0 {
                    sprite(draw, tex, o, [94.0, 43.0], [176.0, 39.0, 11.0, 18.0]);
                }
            }
            if m == Mach::Magmator && data[D_BURNING] != 0 {
                sprite(draw, tex, o, [83.0, 29.0], [176.0, 39.0, 11.0, 18.0]);
            }
            if data[D_FLUID] != 0 {
                // The tank (14x65 at 157,5): 4,000 mB.
                fluid_gauge(draw, data[D_FLUID], [o[0] + 157.0, o[1] + 5.0, 14.0, 65.0], part(i64::from(data[D_FLUID_AMOUNT]), 4000));
            }
            if m == Mach::Thermo {
                // "percent% (n EF/t)" at 34,10, 0x555555.
                let per_tick = generation_of(host, block);
                let now = wide(data, D_GENERATION);
                let percent = if per_tick > 0 { 100 * i64::from(now) / i64::from(per_tick) } else { 0 };
                draw.text(&format!("{percent}% ({now} EF/t)"), [o[0] + 34.0, o[1] + 10.0], 0xFF55_5555, false);
            }
        }
    }
    // AbstractTileScreen: the redstone button on REDSTONE_BTN_BG; AbstractEnergyScreen: the side buttons on CONFIG_BTN_BG.
    sprite(draw, BUTTON_OV, o, [REDSTONE_RECT[0] - 2.0, REDSTONE_RECT[1] - 4.0], [23.0, 0.0, 15.0, 16.0]);
    let uv = redstone_uv(data[D_REDSTONE]);
    sprite(draw, BUTTON_OV, o, [REDSTONE_RECT[0], REDSTONE_RECT[1]], [uv[0], uv[1], 9.0, 8.0]);
    let up = side_rect(1);
    sprite(draw, BUTTON_OV, o, [up[0] - 8.0, up[1] - 4.0], [0.0, 0.0, 23.0, 25.0]);
    for i in 0..6 {
        let r = side_rect(i);
        let uv = config_uv(Transfer::from(data[D_SIDES + i]));
        sprite(draw, BUTTON_OV, o, [r[0], r[1]], [uv[0], uv[1], 5.0, 5.0]);
    }
    sprite(draw, BUTTON_OV, o, [ALL_RECT[0], ALL_RECT[1]], [23.0, 16.0, 5.0, 5.0]);
    // drawForeground: the title 14 above, centred, 0x999999 with a shadow.
    let t = title(host, block);
    let tw = draw.text_width(&t);
    draw.text(&t, [o[0] + (w / 2.0 - (tw / 2.0).floor()), o[1] - 14.0], 0xFF99_9999, true);
    if matches!(m, Mach::Cell | Mach::Solar | Mach::Discharger | Mach::Hopper | Mach::Transmitter | Mach::EnderCell | Mach::EnderGate) {
        // EnergyCellScreen at 38, SolarScreen and DischargerScreen at 12: the energy and transfer lines (0x66000000);
        // the ender cell's in 0x724AFFDE.
        let lx = if matches!(m, Mach::Cell | Mach::Transmitter | Mach::EnderCell | Mach::EnderGate) { 38.0 } else { 12.0 };
        let creative = data[D_CREATIVE] != 0;
        let energy_line = if creative {
            lang(host, "info.powah.unlimited", "Unlimited")
        } else {
            format!("{}/{} FE", add_commas(stored), num_format(cap))
        };
        let colour = if matches!(m, Mach::EnderCell | Mach::EnderGate) { 0x724A_FFDE } else { 0x6600_0000 };
        draw.text(&energy_line, [o[0] + lx, o[1] + 13.0], colour, false);
        let transfer_line = format!("{} FE/t", num_format(i64::from(wide(data, D_TRANSFER))));
        draw.text(&transfer_line, [o[0] + lx, o[1] + 27.0], colour, false);
    }
}

pub(crate) const B_REDSTONE: i32 = 7;
pub(crate) const B_GEN_MODE: i32 = 30;
pub(crate) const B_CHANNEL: i32 = 10;

pub(crate) fn click(block: &str, data: &[i32], at: [f32; 2]) -> Option<i32> {
    if data.len() < DATA_SLOTS {
        return None;
    }
    if is_cable(block) {
        if inside(CABLE_CONFIG_RECT, at) {
            return Some(data[D_CHANNEL].clamp(0, 5));
        }
        return inside(CABLE_REDSTONE_RECT, at).then_some(B_REDSTONE);
    }
    let m = machine(block)?;
    if matches!(m, Mach::EnderCell | Mach::EnderGate)
        && let Some(i) = (0..data[D_CHANNELS].clamp(0, 12)).find(|&i| inside([5.0 + 14.0 * i as f32, 55.0, 12.0, 12.0], at))
    {
        return Some(B_CHANNEL + i);
    }
    if m == Mach::Reactor && inside([-11.0, 10.0, 8.0, 8.0], at) {
        return Some(B_GEN_MODE);
    }
    if inside(REDSTONE_RECT, at) {
        Some(B_REDSTONE)
    } else if inside(ALL_RECT, at) {
        Some(6)
    } else {
        (0..6).find(|&i| inside(side_rect(i), at)).map(|i| i as i32)
    }
}

pub(crate) fn tooltip(host: &dyn ClientHost, block: &str, data: &[i32], at: [f32; 2], lines: &mut Vec<String>) {
    if data.len() < DATA_SLOTS {
        return;
    }
    let colon = ": ";
    let redstone_line = |host: &dyn ClientHost| {
        let (key, color) = [("ignore", "§8"), ("on", "§c"), ("off", "§4")][data[D_REDSTONE].clamp(0, 2) as usize];
        format!("§7{}{colon}{color}{}", lang(host, "info.lollipop.redstone", "Redstone"), lang(host, &format!("info.lollipop.{key}"), key))
    };
    if is_cable(block) {
        let side = data[D_CHANNEL].clamp(0, 5) as usize;
        if inside(CABLE_CONFIG_RECT, at) {
            // The side, then Transfer.getDisplayName2: push / pull for extract / receive.
            lines.push(format!("§7{}", lang(host, &format!("info.lollipop.side.{}", FACE_NAMES[side]), FACE_NAMES[side]).replacen("%s", "§8", 1)));
            let t = Transfer::from(data[D_SIDES + side]);
            let key = match t {
                Transfer::Extract => "push",
                Transfer::Receive => "pull",
                other => other.key(),
            };
            let color = if t == Transfer::None { "§4" } else { "§8" };
            lines.push(format!("§7{}{colon}{color}{}", lang(host, "info.lollipop.io.mode", "Mode"), lang(host, &format!("info.lollipop.io.mode.{key}"), key)));
        } else if inside(CABLE_REDSTONE_RECT, at) {
            lines.push(redstone_line(host));
        }
        return;
    }
    let Some(m) = machine(block) else { return };
    let mode_line = |host: &dyn ClientHost, t: Transfer| {
        let color = if t == Transfer::None { "§4" } else { "§8" };
        format!("§7{}{colon}{color}{}", lang(host, "info.lollipop.io.mode", "Mode"), lang(host, &format!("info.lollipop.io.mode.{}", t.key()), t.key()))
    };
    if inside(REDSTONE_RECT, at) {
        lines.push(redstone_line(host));
    } else if inside(ALL_RECT, at) {
        lines.push(format!("§7{}{colon}§8{}", lang(host, "info.lollipop.facing", "Facing"), lang(host, "info.lollipop.all", "All")));
        lines.push(mode_line(host, Transfer::from(data[D_SIDES + 1])));
    } else if let Some(i) = (0..6).find(|&i| inside(side_rect(i), at)) {
        lines.push(format!(
            "§7{}{colon}§8{}",
            lang(host, "info.lollipop.facing", "Facing"),
            lang(host, &format!("info.lollipop.side.{}", FACE_NAMES[i]), FACE_NAMES[i]).replacen("%s", "", 1)
        ));
        lines.push(mode_line(host, Transfer::from(data[D_SIDES + i])));
    } else if m == Mach::Reactor && inside([-11.0, 10.0, 8.0, 8.0], at) {
        // ReactorScreen: the auto mode's name and what it does.
        let on = data[D_R_GEN_MODE] != 0;
        lines.push(format!("{}{}", if on { "§a" } else { "§7" }, lang(host, "info.powah.gen.mode", "Auto Mode")));
        for l in lang(host, "info.powah.gen.mode.desc", "").replace("\\n", "\n").lines() {
            lines.push(format!("§8{}", l.trim()));
        }
    } else if m == Mach::Reactor && let Some(more) = reactor_tooltip(host, block, data, at) {
        lines.extend(more);
    } else if m.generator() && m != Mach::Solar && inside([5.0, 5.0, 14.0, 39.0], at) {
        // The energy gauge: stored, generation, max extract.
        let (stored, cap) = (i64::from(wide(data, D_ENERGY)), i64::from(wide(data, D_CAPACITY)));
        let per_tick = lang(host, "info.lollipop.fe.pet.tick", "%s FE/t");
        lines.push(format!(
            "§7{}{colon}§8{}",
            lang(host, "info.lollipop.stored", "Stored"),
            lang(host, "info.lollipop.fe.stored", "%s / %s FE").replacen("%s", &add_commas(stored), 1).replacen("%s", &num_format(cap), 1)
        ));
        lines.push(format!("§7{}{colon}§8{}", lang(host, "info.lollipop.generates", "Generates"), per_tick.replacen("%s", &num_format(i64::from(generation_of(host, block))), 1)));
        lines.push(format!("§7{}{colon}§8{}", lang(host, "info.lollipop.max.extract", "Max Extract"), per_tick.replacen("%s", &num_format(i64::from(wide(data, D_TRANSFER))), 1)));
    } else if m == Mach::Furnator && inside([110.0, 18.0, 4.0, 16.0], at) {
        lines.push(format!("§8{}", lang(host, "info.powah.carbon", "Carbon")));
    } else if matches!(m, Mach::Magmator | Mach::Thermo | Mach::Reactor) && inside([157.0, 5.0, 14.0, 65.0], at) {
        if data[D_FLUID] != 0 {
            let name = match data[D_FLUID] {
                1 => lang(host, "block.minecraft.water", "Water"),
                2 => lang(host, "block.minecraft.lava", "Lava"),
                _ => lang(host, "info.lollipop.fluid", "Fluid"),
            };
            let of = if m == Mach::Reactor { "1k" } else { "4k" };
            lines.push(format!("§7{name}"));
            lines.push(format!(
                "§7{}{colon}§8{}",
                lang(host, "info.lollipop.stored", "Stored"),
                lang(host, "info.lollipop.mb.stored", "%s / %s mB").replacen("%s", &add_commas(i64::from(data[D_FLUID_AMOUNT])), 1).replacen("%s", of, 1)
            ));
        } else {
            lines.push(format!("§7{}", lang(host, "info.lollipop.empty", "Empty")));
        }
    }
}

/// ReactorScreen's gauges: energy (with the auto mode, the generation factor and what it makes now), temperature,
/// uraninite and its use, carbon, redstone and the solid coolant. The tickers come as hundredths (`reactor.rs`).
fn reactor_tooltip(host: &dyn ClientHost, block: &str, data: &[i32], at: [f32; 2]) -> Option<Vec<String>> {
    let colon = ": ";
    let tk = |i: usize| (f64::from(wide(data, D_R_FUEL + i * 4)) / 100.0, f64::from(wide(data, D_R_FUEL + i * 4 + 2)) / 100.0);
    let (fuel, fuel_max) = tk(0);
    let (carbon, carbon_max) = tk(1);
    let (redstone, redstone_max) = tk(2);
    let (solid, solid_max) = tk(3);
    let (temp, _) = tk(4);
    // ReactorTile.calc / calcProduction / calcConsumption.
    let calc = temp / 1000.0 * 0.98 / 2.0 * if redstone <= 0.0 { 1.0 } else { 1.4 };
    let generation = f64::from(generation_of(host, block));
    let production = (1.0 - calc) * (fuel / 100.0) * generation * if carbon <= 0.0 { 1.0 } else { 1.2 } * if redstone <= 0.0 { 1.0 } else { 1.4 };
    let consumption = if data[D_R_RUNNING] != 0 { (1.0 + tier_of(block) as f64 * 0.25) * calc } else { 0.0 };
    let stored_line = |value: String, max: String| {
        lang(host, "info.lollipop.mb.stored", "%s / %s mB").replacen("%s", &value, 1).replacen("%s", &max, 1)
    };
    let per_tick = lang(host, "info.lollipop.fe.pet.tick", "%s FE/t");
    let mut lines = Vec::new();
    if inside([5.0, 5.0, 14.0, 39.0], at) {
        let on = data[D_R_GEN_MODE] != 0;
        let (stored, cap) = (i64::from(wide(data, D_ENERGY)), i64::from(wide(data, D_CAPACITY)));
        lines.push(format!(
            "§7{}{colon}{}{}",
            lang(host, "info.powah.gen.mode", "Auto Mode"),
            if on { "§a" } else { "§c" },
            lang(host, if on { "info.lollipop.on" } else { "info.lollipop.off" }, if on { "On" } else { "Off" })
        ));
        lines.push(format!(
            "§7{}{colon}§8{}",
            lang(host, "info.lollipop.stored", "Stored"),
            lang(host, "info.lollipop.fe.stored", "%s / %s FE").replacen("%s", &add_commas(stored), 1).replacen("%s", &num_format(cap), 1)
        ));
        let rate = |v: i64| per_tick.replacen("%s", &num_format(v), 1);
        lines.push(format!("§7{}{colon}§8{}", lang(host, "info.powah.generation.factor", "Generation Factor"), rate(generation as i64)));
        lines.push(format!("§7{}{colon}§8{}", lang(host, "info.lollipop.generating", "Generating"), rate(production as i64)));
        lines.push(format!("§7{}{colon}§8{}", lang(host, "info.lollipop.max.extract", "Max Extract"), rate(i64::from(wide(data, D_TRANSFER)))));
    } else if inside([114.0, 28.0, 4.0, 18.0], at) {
        lines.push(format!("§7{temp:.1} C"));
    } else if inside([103.0, 13.0, 5.0, 48.0], at) {
        lines.push(format!("§a{}", lang(host, "item.powah.uraninite", "Uraninite")));
        lines.push(format!("§7{}{colon}§8{}", lang(host, "info.lollipop.stored", "Stored"), stored_line(format!("{fuel:.0}"), format!("{fuel_max:.0}"))));
        let using = lang(host, "info.lollipop.mb.pet.tick", "%s mB/t").replacen("%s", &format!("§a{consumption:.4}§8"), 1);
        lines.push(format!("§7{}{colon}§8{using}", lang(host, "info.lollipop.using", "Using")));
    } else if inside([51.0, 6.0, 5.0, 16.0], at) {
        lines.push(format!("§7{}", lang(host, "info.powah.carbon", "Carbon")));
        lines.push(format!("§8{}{colon}{}", lang(host, "info.lollipop.stored", "Stored"), stored_line(format!("{carbon:.1}"), format!("{carbon_max:.1}"))));
        lines.push(String::new());
        lines.push(format!("§3{}", lang(host, "enchantment.minecraft.efficiency", "Efficiency")));
        lines.push(format!("§4{}", if carbon <= 0.0 { "+0 C" } else { "+180 C" }));
    } else if inside([51.0, 52.0, 5.0, 16.0], at) {
        lines.push(format!("§7{}", lang(host, "info.powah.redstone", "Redstone")));
        lines.push(format!("§8{}{colon}{}", lang(host, "info.lollipop.stored", "Stored"), stored_line(format!("{redstone:.1}"), format!("{redstone_max:.1}"))));
        lines.push(String::new());
        lines.push(format!("§3{}", lang(host, "info.powah.production", "Production")));
        lines.push(format!("§4{}", lang(host, "info.powah.fuel.consumption", "Fuel Consumption")));
        lines.push(format!("§4{}", if redstone <= 0.0 { "+0 C" } else { "+120 C" }));
    } else if inside([140.0, 52.0, 5.0, 16.0], at) {
        lines.push(format!("§7{}", lang(host, "info.powah.solid.coolant", "Solid Coolant")));
        lines.push(format!("§8{}{colon}{}", lang(host, "info.lollipop.stored", "Stored"), stored_line(format!("{solid:.1}"), format!("{solid_max:.1}"))));
        lines.push(format!("§b{} C", data[D_R_SOLID_TEMP]));
    } else {
        return None;
    }
    Some(lines)
}

/// The server's side of a button: checked against the block and applied to its saved data.
pub(crate) fn button(host: &dyn Host, block: &str, e: &mut Fields, id: i32) {
    if is_cable(block) {
        // NextEnergyConfigPacket on the menu's side; NextRedstoneModePacket.
        match id {
            0..=5 if id == get_i(&e.nbt, "hz_menu_side", 2) => {
                let mut s = sides(block, &e.nbt);
                s[id as usize] = s[id as usize].next(Transfer::All);
                set_sides(&mut e.nbt, s);
            }
            B_REDSTONE => {
                let next = (redstone_mode(&e.nbt) + 1) % 3;
                set_i(&mut e.nbt, "redstone_mode", next);
            }
            _ => {}
        }
        fill_cable_data(e);
        return;
    }
    let Some(m) = machine(block) else { return };
    let allowed = transfer_type(block);
    let mut s = sides(block, &e.nbt);
    match id {
        0..=5 if energy_present(block, id as usize) => s[id as usize] = s[id as usize].next(allowed),
        0..=5 => return,
        6 => {
            // SideConfig.nextTypeAll: all one step on if they agree, otherwise all to ALL.
            if s[1..].iter().all(|t| *t == s[1]) {
                for t in &mut s {
                    *t = t.next(allowed);
                }
            } else {
                s = [Transfer::All; 6];
            }
            if allowed == Transfer::Extract {
                for t in &mut s {
                    if *t == Transfer::All || *t == Transfer::Receive {
                        *t = Transfer::Extract;
                    }
                }
            }
            for (i, t) in s.iter_mut().enumerate() {
                if !energy_present(block, i) {
                    *t = Transfer::None;
                }
            }
        }
        B_GEN_MODE if m == Mach::Reactor => {
            // SwitchGenModePacket.
            let on = get_i(&e.nbt, "gen_mode", 0) == 0;
            set_i(&mut e.nbt, "gen_mode", i32::from(on));
            if !on {
                set_i(&mut e.nbt, "generate", 1);
            }
        }
        n if (B_CHANNEL..B_CHANNEL + 12).contains(&n) && matches!(m, Mach::EnderCell | Mach::EnderGate) => {
            // SetChannelPacket: a channel the tier has.
            if n - B_CHANNEL < crate::ender::max_channels(host, block) {
                set_i(&mut e.nbt, "channel", n - B_CHANNEL);
                set_i(&mut e.nbt, "hz_shown", 0);
                set_i(&mut e.nbt, "energy", 0);
            }
        }
        B_REDSTONE => {
            // Redstone.next: IGNORE, ON, OFF and round.
            let next = (redstone_mode(&e.nbt) + 1) % 3;
            set_i(&mut e.nbt, "redstone_mode", next);
        }
        _ => return,
    }
    if id <= 6 {
        set_sides(&mut e.nbt, s);
    }
    fill_data(host, block, e);
}
