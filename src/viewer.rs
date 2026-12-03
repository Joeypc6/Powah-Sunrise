// Powah's recipe categories and the server config they display.

use crate::common::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub(crate) const CHANNEL: &str = "powah:config";

const MAGMATIC: (&str, &str, &[&str]) = (
    "generators/magmator",
    "magmaticFluids",
    &["minecraft:lava=10000"],
);
const COOLANTS: (&str, &str, &[&str]) = ("general_common", "coolantFluids", &["minecraft:water=1"]);
const HEAT: (&str, &str, &[&str]) = (
    "general_common",
    "heatSources",
    &[
        "minecraft:lava=1000",
        "minecraft:magma_block=800",
        "powah:blazing_crystal_block=2800",
    ],
);

/// The server's lists, as the client got them: list name -> (id, number) in order.
static SYNCED: Mutex<Option<HashMap<String, Vec<(String, i32)>>>> = Mutex::new(None);

fn sorted(m: &HashMap<String, i32>) -> Vec<(String, i32)> {
    let mut v: Vec<(String, i32)> = m.iter().map(|(k, v)| (k.clone(), *v)).collect();
    v.sort();
    v
}

/// `magmatic\tminecraft:lava=10000,...` lines.
pub(crate) fn config_text(host: &dyn Host) -> String {
    let mut out = String::new();
    for (name, (file, key, default)) in [
        ("magmatic", MAGMATIC),
        ("coolant", COOLANTS),
        ("heat", HEAT),
    ] {
        let row: Vec<String> = sorted(list_config(host, file, key, default))
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        out.push_str(&format!("{name}\t{}\n", row.join(",")));
    }
    out
}

pub(crate) fn received(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let mut m = HashMap::new();
    for line in text.lines() {
        let Some((name, row)) = line.split_once('\t') else {
            continue;
        };
        let list: Vec<(String, i32)> = row
            .split(',')
            .filter_map(|e| e.split_once('='))
            .filter_map(|(k, v)| Some((k.to_owned(), v.parse().ok()?)))
            .collect();
        m.insert(name.to_owned(), list);
    }
    *SYNCED.lock().unwrap_or_else(|e| e.into_inner()) = Some(m);
    #[cfg(feature = "jei")]
    jei::gui::mark_needs_rebuild();
}

#[cfg(feature = "jei")]
fn list(
    host: &dyn Host,
    name: &str,
    (file, key, default): (&str, &str, &[&str]),
) -> Vec<(String, i32)> {
    if let Some(l) = SYNCED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(name).cloned())
    {
        return l;
    }
    sorted(list_config(host, file, key, default))
}

// The built-in JEI index may already exist when the server's config arrives.
#[cfg(feature = "jei")]
use jei::api::*;
#[cfg(feature = "jei")]
use std::sync::Arc;

pub(crate) fn clear_config() {
    *SYNCED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(feature = "jei")]
pub(crate) struct Plugin {
    categories: Vec<Arc<Category>>,
}

#[cfg(feature = "jei")]
impl Plugin {
    pub(crate) fn new(host: &dyn ClientHost) -> Self {
        let categories = CATEGORIES
            .into_iter()
            .map(|(id, title, icon, machines)| {
                let mut catalysts: Vec<_> = machines
                    .iter()
                    .flat_map(|machine| {
                        TIERS.iter().filter_map(move |tier| {
                            stack_of(host, &format!("powah:{machine}_{tier}"), 1)
                        })
                    })
                    .collect();
                let icon = stack_of(host, icon, 1);
                if id == "powah:energizing" {
                    catalysts.extend(icon.iter().cloned());
                }
                Arc::new(Category {
                    id,
                    title,
                    icon,
                    catalysts,
                })
            })
            .collect();
        Self { categories }
    }
}

#[cfg(feature = "jei")]
struct Category {
    id: &'static str,
    title: &'static str,
    icon: Option<ItemStack>,
    catalysts: Vec<ItemStack>,
}

#[cfg(feature = "jei")]
const CATEGORIES: [(&str, &str, &str, &[&str]); 5] = [
    (
        "powah:magmatic",
        "gui.powah.jei.category.magmatic",
        "powah:magmator_basic",
        &["magmator"],
    ),
    (
        "powah:coolant",
        "gui.powah.jei.category.coolant",
        "minecraft:water_bucket",
        &["thermo_generator", "reactor"],
    ),
    (
        "powah:solid_coolant",
        "gui.powah.jei.category.solid.coolant",
        "powah:dry_ice",
        &["reactor"],
    ),
    (
        "powah:heat_sources",
        "gui.powah.jei.category.heat.sources",
        "minecraft:magma_block",
        &["thermo_generator"],
    ),
    (
        "powah:energizing",
        "gui.powah.jei.category.energizing",
        "powah:energizing_orb",
        &["energizing_rod"],
    ),
];

#[cfg(feature = "jei")]
struct Card {
    slots: Vec<RecipeSlot>,
    labels: Vec<([f32; 2], String)>,
}

#[cfg(feature = "jei")]
impl RecipeCategory for Category {
    fn recipe_type(&self) -> RecipeTypeId {
        RecipeTypeId::new(self.id)
    }

    fn title(&self) -> Text {
        Text::translate(self.title, vec![])
    }

    fn width(&self) -> i32 {
        160
    }

    fn height(&self) -> i32 {
        if self.id == "powah:energizing" {
            38
        } else {
            24
        }
    }

    fn icon(&self) -> Option<CategoryIcon> {
        self.icon
            .clone()
            .map(|stack| CategoryIcon::Ingredient(TypedIngredient::Item(stack)))
    }

    fn set_recipe(
        &self,
        layout: &mut RecipeLayoutBuilder,
        recipe: &RegisteredRecipe,
        _: &FocusGroup,
    ) {
        let Some(card) = recipe.downcast_ref::<Card>() else {
            return;
        };
        for slot in &card.slots {
            *layout.add_slot(slot.role, slot.x, slot.y) = slot.clone();
        }
        if self.id == "powah:energizing" {
            layout.set_shapeless();
        }
    }

    fn draw(
        &self,
        recipe: &RegisteredRecipe,
        _: &[RecipeSlot],
        draw: &mut dyn DrawContext,
        origin: [f32; 2],
        _: [f32; 2],
        _: i32,
    ) {
        let Some(card) = recipe.downcast_ref::<Card>() else {
            return;
        };
        let sprite = if self.id == "powah:energizing" {
            "powah:gui/jei/energizing"
        } else {
            "powah:gui/jei/misc"
        };
        let height = self.height() as f32;
        draw.sprite(
            sprite,
            [0.0, 0.0, 160.0, height],
            [origin[0], origin[1], 160.0, height],
            None,
        );
        for ([x, y], label) in &card.labels {
            draw.text(label, [origin[0] + x, origin[1] + y], 0xFF44_4444, false);
        }
    }
}

#[cfg(feature = "jei")]
impl JeiPlugin for Plugin {
    fn plugin_uid(&self) -> String {
        "powah:jei".to_owned()
    }

    fn register_categories(&self, registration: &mut CategoryRegistration) {
        for category in &self.categories {
            registration.add_category(category.clone());
        }
    }

    fn register_recipes(&self, host: &dyn ClientHost, registration: &mut RecipeRegistration) {
        use RecipeIngredientRole::{Input, Output, RenderOnly};
        let number = |key, fallback, value: i32| {
            lang(host, key, fallback).replacen("%s", &value.to_string(), 1)
        };
        let temp = |value| number("jei.powah.temperature", "Temp: %s C", value);

        for (name, config, category, role) in [
            ("magmatic", MAGMATIC, "powah:magmatic", Input),
            ("coolant", COOLANTS, "powah:coolant", Input),
            ("heat", HEAT, "powah:heat_sources", RenderOnly),
        ] {
            for (id, value) in list(host, name, config) {
                let mut slot = RecipeSlot::new(role, 4, 4);
                if let Some(fluid) = host.fluid_key(&id) {
                    slot.add_fluid_stack(FluidStack::new(fluid, 1000));
                } else if name == "heat" {
                    let Some(stack) = stack_of(host, &id, 1) else {
                        continue;
                    };
                    slot.add_item_stack(stack);
                } else {
                    continue;
                }
                let (x, text) = if name == "magmatic" {
                    (
                        27.0,
                        number("jei.powah.heat_per_100mb", "%s FE/100 mb", value),
                    )
                } else {
                    (30.0, temp(value))
                };
                registration.add_recipe_with_id(
                    RecipeTypeId::new(category),
                    format!("{category}/{id}"),
                    Card {
                        slots: vec![slot],
                        labels: vec![([x, 8.0], text)],
                    },
                );
            }
        }

        for item in [
            "minecraft:snow_block",
            "minecraft:snowball",
            "minecraft:ice",
            "minecraft:packed_ice",
            "minecraft:blue_ice",
            "powah:dry_ice",
        ] {
            let Some((amount, cold)) = crate::machines::solid_coolant(item) else {
                continue;
            };
            let Some(stack) = stack_of(host, item, 1) else {
                continue;
            };
            let mut slot = RecipeSlot::new(Input, 4, 4);
            slot.add_item_stack(stack);
            registration.add_recipe_with_id(
                RecipeTypeId::new("powah:solid_coolant"),
                format!("powah:solid_coolant/{item}"),
                Card {
                    slots: vec![slot],
                    labels: vec![
                        (
                            [30.0, 2.0],
                            number("jei.powah.amount", "Amount: %s mb", amount),
                        ),
                        ([30.0, 14.0], temp(cold)),
                    ],
                },
            );
        }

        let energy_label = lang(host, "info.lollipop.fe", "%s FE");
        for recipe in host.recipes_of_type("powah:energizing").iter() {
            let Some(ingredients) = recipe.json["ingredients"].as_array() else {
                continue;
            };
            let Ok(Some(result)) = host.recipe_result(&recipe.json["result"].to_string()) else {
                continue;
            };
            let mut slots = Vec::new();
            for (index, ingredient) in ingredients.iter().take(6).enumerate() {
                let Ok(Some(ingredient)) = host.recipe_ingredient(&ingredient.to_string()) else {
                    continue;
                };
                let mut slot = RecipeSlot::new(Input, 4 + 20 * index as i32, 4);
                slot.add_item_stacks(
                    ingredient
                        .order
                        .iter()
                        .filter_map(|id| stack_of(host, id, 1)),
                );
                slots.push(slot);
            }
            let mut output = RecipeSlot::new(Output, 137, 4);
            output.add_item_stack(result);
            slots.push(output);
            let energy = recipe.json["energy"].as_i64().unwrap_or(0).max(1);
            registration.add_recipe_with_id(
                RecipeTypeId::new("powah:energizing"),
                &recipe.id,
                Card {
                    slots,
                    labels: vec![(
                        [2.0, 28.0],
                        energy_label.replacen("%s", &energy.to_string(), 1),
                    )],
                },
            );
        }

        use jei::vanilla::SimpleRecipeData;
        for (item, key) in [
            ("powah:binding_card_dim", "jei.powah.binding_card_dim"),
            ("powah:lens_of_ender", "jei.powah.lens_of_ender"),
            ("powah:player_aerial_pearl", "jei.powah.player_aerial_pearl"),
        ] {
            let Some(stack) = stack_of(host, item, 1) else {
                continue;
            };
            registration.add_recipe_with_id(
                recipe_types::id(recipe_types::INFORMATION),
                item,
                SimpleRecipeData {
                    id: None,
                    inputs: vec![vec![stack]],
                    outputs: vec![],
                    shapeless: false,
                    width: 1,
                    height: 1,
                    experience: None,
                    cooking_time: None,
                    note: Some(Text::literal(lang(host, key, key))),
                },
            );
        }
    }

    fn register_recipe_catalysts(&self, registration: &mut CatalystRegistration) {
        for category in &self.categories {
            for stack in &category.catalysts {
                registration.add_item_catalyst(category.recipe_type(), stack.clone());
            }
        }
    }
}
