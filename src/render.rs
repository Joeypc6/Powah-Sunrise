//! What clients draw (client/render/tile: CableRenderer, ReactorRenderer, EnergizingOrbRenderer, EnergizingRodRenderer,
//! FurnatorRenderer, MagmatorRenderer; client/model: CableModel, ReactorModel and Lollipop's CubeModel). The server
//! sends each block what its renderer reads (`update_tag`), and again when that changes (`sync_visuals`).

use crate::common::*;
use crate::energy::energy_sides;
use mod_api::prelude::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// CableModel's arms and plates: (name, texOffs, box origin, box size), each about (0, 14, 0), on a 64x32 texture.
const CABLE_PARTS: [(&str, [i32; 2], [f32; 3], [f32; 3]); 12] = [
    ("north", [0, 10], [-1.5, -1.5, -7.75], [3.0, 3.0, 6.0]),
    ("north_plate", [0, 20], [-2.5, -2.5, -8.2], [5.0, 5.0, 1.0]),
    ("south", [0, 0], [-1.5, -1.5, 1.75], [3.0, 3.0, 6.0]),
    ("south_plate", [0, 20], [-2.5, -2.5, 7.2], [5.0, 5.0, 1.0]),
    ("west", [19, 0], [-7.75, -1.5, -1.5], [6.0, 3.0, 3.0]),
    ("west_plate", [13, 20], [-8.2, -2.5, -2.5], [1.0, 5.0, 5.0]),
    ("east", [19, 7], [1.75, -1.5, -1.5], [6.0, 3.0, 3.0]),
    ("east_plate", [13, 20], [7.2, -2.5, -2.5], [1.0, 5.0, 5.0]),
    ("down", [38, 0], [-1.5, -7.75, -1.5], [3.0, 6.0, 3.0]),
    ("up_plate", [26, 20], [-2.5, 7.2, -2.5], [5.0, 1.0, 5.0]),
    ("up", [38, 10], [-1.5, 1.75, -1.5], [3.0, 6.0, 3.0]),
    ("down_plate", [26, 20], [-2.5, -8.2, -2.5], [5.0, 1.0, 5.0]),
];

fn one_box(tex: [i32; 2], origin: [f32; 3], size: [f32; 3], pivot: [f32; 3], w: u32, h: u32) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    mesh.add_or_replace_child(
        root,
        "part",
        CubeListBuilder::create().tex_offs(tex[0], tex[1]).add_box(origin, size),
        PartPose::offset(pivot[0], pivot[1], pivot[2]),
    );
    LayerDefinition::create(mesh, w, h).bake_root()
}

/// The models, baked once: `cable#north`, ..., `reactor`, `cube`.
fn models() -> &'static Mutex<HashMap<String, ModelPart>> {
    static MODELS: OnceLock<Mutex<HashMap<String, ModelPart>>> = OnceLock::new();
    MODELS.get_or_init(|| {
        let mut m = HashMap::new();
        for (name, tex, origin, size) in CABLE_PARTS {
            m.insert(format!("cable#{name}"), one_box(tex, origin, size, [0.0, 14.0, 0.0], 64, 32));
        }
        m.insert("reactor".to_owned(), one_box([0, 0], [-24.0, -32.0, -24.0], [48.0, 64.0, 48.0], [0.0, -8.0, 0.0], 256, 128));
        m.insert("cube".to_owned(), one_box([0, 0], [-8.0, -8.0, -8.0], [16.0, 16.0, 16.0], [0.0, 0.0, 0.0], 64, 32));
        Mutex::new(m)
    })
}

fn draw_model(draw: &mut dyn BlockEntityDrawContext, name: &str, sprite: &str) {
    // Drawn from the map itself (no copy of the part each frame).
    let models = models().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = models.get(name) {
        draw.model_part(p, sprite, 0xFF_FFFF);
    }
}

/// Lollipop's tiers' colours (Tier.color), for the rods' beams.
const TIER_COLORS: [u32; 7] = [10_987_431, 10_726_303, 12_298_643, 14_987_328, 1_306_322, 11_526_721, 14_120_044];
const FULL_BRIGHT: u32 = 0x00F0_00F0;

pub(crate) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let block = event.block;
    let nbt = event.entity.nbt();
    let draw = &mut *event.draw;
    if is_cable(block) {
        // CableModel.render: on each side reaching a machine and not set to NONE, the arm and the plate, in the
        // texture of its config (all, out for RECEIVE, in for EXTRACT); the model is drawn upside down.
        // Most cables join no machine (a line's middle): nothing to draw, so nothing is read further.
        if get_i(nbt, "hz_sides", 0) == 0 {
            return;
        }
        let joined = energy_sides(nbt);
        let s = sides(block, nbt);
        draw.push();
        draw.translate([0.5, 1.5, 0.5]);
        draw.translate([0.0, -0.125, 0.0]);
        draw.scale([1.0, -1.0, -1.0]);
        // By Direction index, the parts drawn (the model's y and z are flipped).
        const DRAWN: [(&str, &str); 6] = [
            ("cable#up", "cable#up_plate"),
            ("cable#down", "cable#down_plate"),
            ("cable#south", "cable#south_plate"),
            ("cable#north", "cable#north_plate"),
            ("cable#west", "cable#west_plate"),
            ("cable#east", "cable#east_plate"),
        ];
        for d in 0..6 {
            if !joined[d] || s[d] == Transfer::None {
                continue;
            }
            let tex = match s[d] {
                Transfer::All => "powah:block/tile/energy_cable_all",
                Transfer::Receive => "powah:block/tile/energy_cable_out",
                _ => "powah:block/tile/energy_cable_in",
            };
            draw_model(draw, DRAWN[d].0, tex);
            draw_model(draw, DRAWN[d].1, tex);
        }
        draw.pop();
        return;
    }
    if is_reactor(block) {
        let tier = tier_of(block);
        let built = get_i(nbt, "built", 0) != 0;
        let part = get_i(nbt, "hz_part", 0) != 0;
        draw.push();
        draw.translate([0.5, 0.5, 0.5]);
        draw.scale([1.0, -1.0, -1.0]);
        if !built && !part {
            // Not built yet: Lollipop's 16-pixel cube in reactor_block_<tier>.
            draw_model(draw, "cube", &format!("powah:block/tile/reactor_block_{}", TIERS[tier]));
        } else if !part {
            // ReactorModel: the 3x4x3 shell, then lit "on" while running, "filled" while it holds fuel, and the mark.
            draw.translate([0.0, -1.0, 0.0]);
            draw_model(draw, "reactor", "powah:block/tile/reactor");
            let light = draw.light();
            if get_i(nbt, "running", 0) != 0 {
                draw.set_light(FULL_BRIGHT);
                draw_model(draw, "reactor", "powah:block/tile/reactor_on");
                draw.set_light(light);
            }
            if get_i(nbt, "hz_fueled", 0) != 0 {
                draw.set_light(FULL_BRIGHT);
                draw_model(draw, "reactor", "powah:block/tile/reactor_filled");
                draw.set_light(light);
            }
            if tier != 0 {
                draw_model(draw, "reactor", &format!("powah:block/tile/reactor_{}", TIERS[tier]));
            }
        } else if get_i(nbt, "hz_core_built", 0) == 0 {
            // A part while its core still builds: the cube too.
            draw_model(draw, "cube", &format!("powah:block/tile/reactor_block_{}", TIERS[tier]));
        }
        draw.pop();
        return;
    }
    if block == ORB {
        // OrbModel's glow: drawn with the additive pipeline in `submit_custom_geometry` (a block entity draw has no
        // additive layer), 0.1 towards the orb's up.
        let up = state_property(host, event.state, "facing").and_then(|f| FACE_NAMES.iter().position(|n| *n == f)).unwrap_or(1);
        GLOW_ORBS.lock().unwrap_or_else(|e| e.into_inner()).push((event.pos, up));
        // EnergizingOrbRenderer: the result alone, spinning, or the ingredients round a small circle, 0.35 big.
        let turn = -((draw.game_time() as f64 + f64::from(draw.partial())) / 200.0 * 360.0) as f32;
        let items: Vec<String> = match nbt.get(&java("hz_items")) {
            Some(Tag::List(l)) => l.iter().filter_map(|t| string_of(Some(t))).collect(),
            _ => Vec::new(),
        };
        let result = get_i(nbt, "hz_result", 0) != 0;
        let n = items.len();
        for (i, id) in items.iter().enumerate() {
            let Some(stack) = stack_of(host, id, 1) else { continue };
            draw.push();
            if result || n == 1 {
                draw.translate([0.5, 0.6, 0.5]);
            } else {
                // V3d.circled(n, 0.1): evenly round a circle of radius 0.1 in x-z.
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                draw.translate([0.1 * a.cos() + 0.5, 0.6, 0.1 * a.sin() + 0.5]);
            }
            draw.scale([0.35, 0.35, 0.35]);
            draw.rotate_about([0.0, 1.0, 0.0], turn, [0.0, 0.0, 0.0]);
            draw.item(&stack, ItemDisplayContext::Fixed, None, i as i32);
            draw.pop();
        }
        return;
    }
    if is_rod(block) {
        // EnergizingRodRenderer: a beam to its orb while it pours (warmed up); two crossed strips 0.24 wide in the
        // tier's colour, half bright.
        let Some(o) = get_pos(nbt, "OrbPos") else { return };
        if get_i(nbt, "hz_cooldown", 0) < 20 {
            return;
        }
        let pos = event.pos;
        let tier = tier_of(block);
        let start = [0.5f32, 0.5, 0.5];
        let end = [(o[0] - pos[0]) as f32 + 0.5, (o[1] - pos[1]) as f32 + 0.6, (o[2] - pos[2]) as f32 + 0.5];
        let dir = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-4);
        let n = [dir[0] / len, dir[1] / len, dir[2] / len];
        let helper = if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
        let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let norm = |v: [f32; 3], k: f32| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
            [v[0] / l * k, v[1] / l * k, v[2] / l * k]
        };
        let p1 = norm(cross(n, helper), 0.12);
        let p2 = norm(cross(n, p1), 0.12);
        let light = draw.light();
        draw.set_light(0x0078_0078);
        for p in [p1, p2] {
            let c = |base: [f32; 3], s: f32| [base[0] + p[0] * s, base[1] + p[1] * s, base[2] + p[2] * s];
            let corners = [c(end, 1.0), c(start, 1.0), c(start, -1.0), c(end, -1.0)];
            draw.quad("powah:block/tile/beam", corners, [0.0, 0.0, 16.0, 16.0], TIER_COLORS[tier]);
            let back = [corners[3], corners[2], corners[1], corners[0]];
            draw.quad("powah:block/tile/beam", back, [0.0, 0.0, 16.0, 16.0], TIER_COLORS[tier]);
        }
        draw.set_light(light);
        return;
    }
    match machine(block) {
        Some(Mach::Furnator) if get_i(nbt, "burning", 0) != 0 => {
            // FurnatorRenderer: the lit face (block/furnator_lit) on its front, full bright, over the unlit one.
            let Some(f) = state_property(host, event.state, "facing").and_then(|f| FACE_NAMES.iter().position(|n| *n == f)) else { return };
            let e = 0.001;
            let corners = match f {
                2 => [[1.0, 1.0, -e], [1.0, 0.0, -e], [0.0, 0.0, -e], [0.0, 1.0, -e]],
                3 => [[0.0, 1.0, 1.0 + e], [0.0, 0.0, 1.0 + e], [1.0, 0.0, 1.0 + e], [1.0, 1.0, 1.0 + e]],
                4 => [[-e, 1.0, 0.0], [-e, 0.0, 0.0], [-e, 0.0, 1.0], [-e, 1.0, 1.0]],
                5 => [[1.0 + e, 1.0, 1.0], [1.0 + e, 0.0, 1.0], [1.0 + e, 0.0, 0.0], [1.0 + e, 1.0, 0.0]],
                _ => return,
            };
            let light = draw.light();
            draw.set_light(FULL_BRIGHT);
            draw.quad("powah:block/furnator_lit", corners, [0.0, 0.0, 16.0, 16.0], 0xFF_FFFF);
            draw.set_light(light);
        }
        Some(Mach::Magmator) => {
            // MagmatorRenderer: the fluid's surface in its basin, 0.51 up and up to 0.45 more as it fills.
            let (fluid, amount) = crate::machines::tank(nbt);
            let Some(f) = fluid else { return };
            let y = 0.51 + amount as f32 * 0.45 / 4000.0;
            let (sprite, tint) = match f.as_str() {
                "minecraft:lava" => ("block/lava_still", 0xFF_FFFF),
                _ => ("block/water_still", 0x3F_76E4),
            };
            let (a, b) = (0.1875, 0.8125);
            draw.quad(sprite, [[a, y, a], [a, y, b], [b, y, b], [b, y, a]], [3.0, 3.0, 13.0, 13.0], tint);
        }
        _ => {}
    }
}

/// `block_entity_render_bounding_box`: the built reactor stands 3x4x3 round its core; a beam reaches its orb.
pub(crate) fn bounds(host: &dyn Host, block: &str, nbt: &Compound, bounds: &mut [f32; 6]) {
    if is_reactor(block) && get_i(nbt, "hz_part", 0) == 0 {
        *bounds = [-1.0, 0.0, -1.0, 2.0, 4.0, 2.0];
    } else if is_rod(block) {
        let r = energizing_range(host) as f32 + 1.0;
        *bounds = [-r, -r, -r, r + 1.0, r + 1.0, r + 1.0];
    }
}

const VISUAL_KEYS: [&str; 12] = [
    "side_transfer_type", "hz_sides", "built", "hz_part", "running", "hz_fueled", "burning", "fluids", "OrbPos", "hz_cooldown",
    "hz_items", "hz_result",
];

/// `block_entity_update_tag`: what each block's renderer reads (and the reactor part's core state).
pub(crate) fn update_tag(nbt: &Compound) -> Compound {
    let mut out = Compound::new();
    for key in VISUAL_KEYS.iter().chain(["hz_core_built"].iter()) {
        if let Some(v) = nbt.get(&java(key)) {
            out.insert(java(key), v.clone());
        }
    }
    out
}

/// What a block's renderer shows, as a hash: when it changes, clients are sent it again. Written straight into the
/// hasher (no string per tick). The reactor part's `hz_core_built` is in it, so a part stops drawing its cube once
/// its core is built.
fn visual_key(nbt: &Compound) -> i64 {
    use std::fmt::Write as _;
    use std::hash::Hasher as _;
    struct H(std::collections::hash_map::DefaultHasher);
    impl std::fmt::Write for H {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut h = H(std::collections::hash_map::DefaultHasher::new());
    for key in VISUAL_KEYS.iter().chain(["hz_core_built"].iter()) {
        if *key == "fluids" || *key == "hz_cooldown" {
            continue;
        }
        if let Some(v) = nbt.get(&java(key)) {
            let _ = write!(h, "{key}={v:?};");
        }
    }
    let (f, a) = crate::machines::tank(nbt);
    let _ = write!(h, "{f:?}{}cool={}", a / 250, get_i(nbt, "hz_cooldown", 0) >= 20);
    h.0.finish() as i64
}

/// The orb's items, as ids, for the client's floating items (slot 0 alone when a result waits); then a sync when
/// what the renderer reads changed.
pub(crate) fn sync_visuals(host: &mut dyn ServerHost, pos: Pos, block: &str, e: &mut Fields) {
    if block == ORB {
        let result = e.items.first().cloned().flatten();
        let ids: Vec<Tag> = match &result {
            Some(r) => vec![Tag::String(java(&r.item().id(host).unwrap_or_default().to_owned()))],
            None => e.items.iter().skip(1).flatten().map(|s| Tag::String(java(&s.item().id(host).unwrap_or_default().to_owned()))).collect(),
        };
        let list = Tag::List(ids.into_iter().collect());
        if e.nbt.get(&java("hz_items")) != Some(&list) {
            e.nbt.insert(java("hz_items"), list);
        }
        set_i(&mut e.nbt, "hz_result", i32::from(result.is_some()));
    }
    let key = Tag::Long(visual_key(&e.nbt));
    if e.nbt.get(&java("hz_vis")) != Some(&key) {
        e.nbt.insert(java("hz_vis"), key);
        sync_at(host, pos);
    }
}

// ---- OrbModel's glow (EnergizingOrbRenderer: energy_charge, 1.8 times, 0.1 towards the orb's up, drawn additively)

/// The orbs the last frame's block entity draws saw: position and facing (a `FACE_NAMES` index).
static GLOW_ORBS: Mutex<Vec<([i32; 3], usize)>> = Mutex::new(Vec::new());
/// The `powah:orb_glow` pipeline (additive, GLSL `assets/powah/shaders/core/orb_glow.vsh` and `.fsh`; optional, so a
/// shader the GPU or a resource pack refuses only loses the glow), resolved at client setup and after each resource reload.
static GLOW: Mutex<Option<RenderPipelineRef>> = Mutex::new(None);

pub(crate) fn register_pipelines(event: &mut RegisterRenderPipelinesEvent<'_>) {
    let (Ok(id), Ok(frag)) = (Identifier::parse("powah:orb_glow"), Identifier::parse("powah:core/orb_glow")) else { return };
    // OrbModel.TEXTURE is `textures/model/tile/energy_charge.png`; a pipeline samples atlas sprites only, so the mod
    // ships the same image as `block/energy_charge` too, which the blocks atlas takes in.
    let Ok(sprite) = Identifier::parse("powah:block/energy_charge") else { return };
    event.register(
        RenderPipeline::new(id, frag.clone(), PipelineBlend::Additive, WorldDepth::Tested)
            .textured(PipelineTexture::Sprite(sprite))
            .optional(),
    );
    // ReactorItem's mark: the same program (texture times colour, added), on `misc/reactor_ov` as a block sprite.
    let (Ok(id), Ok(sprite)) = (Identifier::parse("powah:reactor_ov"), Identifier::parse("powah:block/reactor_ov")) else { return };
    event.register(
        RenderPipeline::new(id, frag, PipelineBlend::Additive, WorldDepth::Tested).textured(PipelineTexture::Sprite(sprite)).optional(),
    );
}

pub(crate) fn resolve_glow(host: &dyn ClientReloadHost) {
    let Ok(id) = Identifier::parse("powah:orb_glow") else { return };
    *GLOW.lock().unwrap_or_else(|e| e.into_inner()) = host.render_assets().render_pipeline(&id).ok();
    let Ok(id) = Identifier::parse("powah:reactor_ov") else { return };
    *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) = host.render_assets().render_pipeline(&id).ok();
}

/// The `powah:reactor_ov` pipeline: ReactorItem's placement mark (`misc/reactor_ov`, as a block sprite), additive.
static OVERLAY: Mutex<Option<RenderPipelineRef>> = Mutex::new(None);

/// ReactorItem.renderOv: while the player holds reactor blocks, the 3x3 mark on the ground where the next one would
/// build the reactor, green (0x75E096) when it can, red (0xCF050E) when the hand holds fewer than 36 (outside
/// creative), a block in the 3x4x3 isn't replaceable or a living entity is in the way.
pub(crate) fn submit_reactor_overlay(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Some(pipeline) = *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    let Some(player) = host.local_player() else { return };
    let Some(living) = host.living(player.entity()) else { return };
    let mut held = None;
    for hand in [Hand::Main, Hand::Off] {
        let count = living
            .with_hand_item(host, hand, |s| s.project())
            .flatten()
            .filter(|s| s.item().id(host).is_some_and(|id| id.starts_with("powah:reactor_")))
            .map(|s| s.count());
        if let Some(c) = count {
            held = Some(c);
            break;
        }
    }
    let Some(count) = held else { return };
    let Some(CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target() else { return };
    let Some(level) = here(host) else { return };
    let at: Pos = [pos.x, pos.y, pos.z];
    let name = block_name(host, level, at);
    let air = matches!(name.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air");
    let replaceable = crate::reactor::free(&name) && !air;
    if air || (!replaceable && hit.face != [0, 1, 0]) {
        return;
    }
    let base = if replaceable { at } else { [at[0] + hit.face[0], at[1] + hit.face[1], at[2] + hit.face[2]] };
    let creative = player.has_infinite_materials(host).unwrap_or(false);
    let ok = (count >= 36 || creative)
        && crate::reactor::parts(base).into_iter().all(|p| crate::reactor::free(&block_name(host, level, p)))
        && !crate::reactor::living_near(host, level, base);
    let color = if ok { 0xFF75_E096 } else { 0xFFCF_050E };
    let (x, y, z) = (f64::from(base[0]) - 1.0, f64::from(base[1]) + 0.001, f64::from(base[2]) - 1.0);
    let corners = [[x, y, z + 3.0], [x + 3.0, y, z + 3.0], [x + 3.0, y, z], [x, y, z]];
    let quad = PipelineQuad::new(corners, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], color);
    let _ = event.draw.pipeline_quads(pipeline, &[quad]);
}

/// Direction.getRotation() (1.16) for a `FACE_NAMES` index: what turns the orb's model from up to its facing.
fn orb_rotation(up: usize, v: [f64; 3]) -> [f64; 3] {
    let xp90 = |[x, y, z]: [f64; 3]| [x, -z, y];
    match up {
        0 => [v[0], -v[1], -v[2]],          // DOWN: XP 180
        1 => v,                             // UP
        2 => xp90([-v[0], -v[1], v[2]]),    // NORTH: XP 90 * ZP 180
        3 => xp90(v),                       // SOUTH: XP 90
        4 => xp90([-v[1], v[0], v[2]]),     // WEST: XP 90 * ZP 90
        _ => xp90([v[1], -v[0], v[2]]),     // EAST: XP 90 * ZP -90
    }
}

/// OrbModel's cube as ModelRenderer.ModelBox makes it: a 5-pixel box at texture offset (0, 0) of the 20 x 10
/// `energy_charge`, mirrored. Each face's four corners (in pixels, the box from -2.5 to 2.5) and its texture rect
/// (u1, v1, u2, v2 in texels), with TexturedQuad's corner order: (u2, v1), (u1, v1), (u1, v2), (u2, v2).
fn orb_faces() -> [([[f64; 3]; 4], [f32; 4]); 6] {
    // Mirrored: ModelBox swaps the box's x ends.
    let (x0, x1, y0, y1, z0, z1) = (2.5, -2.5, -2.5, 2.5, -2.5, 2.5);
    let v = [
        [x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0],
        [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1],
    ];
    // f4..f9 = 0, 5, 10, 15, 15, 20; f10..f12 = 0, 5, 10.
    [
        ([v[5], v[4], v[0], v[1]], [5.0, 0.0, 10.0, 5.0]),   // down
        ([v[2], v[3], v[7], v[6]], [10.0, 5.0, 15.0, 0.0]),  // up
        ([v[0], v[4], v[7], v[3]], [0.0, 5.0, 5.0, 10.0]),   // west
        ([v[1], v[0], v[3], v[2]], [5.0, 5.0, 10.0, 10.0]),  // north
        ([v[5], v[1], v[2], v[6]], [10.0, 5.0, 15.0, 10.0]), // east
        ([v[4], v[5], v[6], v[7]], [15.0, 5.0, 20.0, 10.0]), // south
    ]
}

/// OrbModel's glow, as EnergizingOrbRenderer draws it: from the block's centre, turned to the orb's facing, 0.1
/// towards it, scaled 1.8; `energy_charge` added to the frame (Lollipop's entityBlendedNoDept: SRC_ALPHA, ONE, no
/// depth write, no culling, no lightmap), in white.
pub(crate) fn submit_glow(event: &mut SubmitCustomGeometryEvent<'_>) {
    let orbs = std::mem::take(&mut *GLOW_ORBS.lock().unwrap_or_else(|e| e.into_inner()));
    let Some(glow) = *GLOW.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    let faces = orb_faces();
    let mut quads = Vec::with_capacity(orbs.len() * 6);
    for (pos, up) in orbs {
        let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
        let at = |p: [f64; 3]| {
            let local = [p[0] / 16.0 * 1.8, 0.1 + p[1] / 16.0 * 1.8, p[2] / 16.0 * 1.8];
            let w = orb_rotation(up.min(5), local);
            [centre[0] + w[0], centre[1] + w[1], centre[2] + w[2]]
        };
        for (corners, [u1, v1, u2, v2]) in faces {
            let (u1, u2, v1, v2) = (u1 / 20.0, u2 / 20.0, v1 / 10.0, v2 / 10.0);
            let uv = [[u2, v1], [u1, v1], [u1, v2], [u2, v2]];
            quads.push(PipelineQuad::new(corners.map(at), uv, 0xFFFF_FFFF));
        }
    }
    if !quads.is_empty() {
        let _ = event.draw.pipeline_quads(glow, &quads);
    }
}
