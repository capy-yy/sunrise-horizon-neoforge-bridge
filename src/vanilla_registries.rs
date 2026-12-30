//! Exact vanilla Minecraft `1.21.1` (protocol `767`) <-> Sunrise `26.3` (protocol `777`)
//! registry ID, name, block-state-span, ageable-mob, and fluid-bearing-state tables.
//!
//! Generated from official Minecraft `1.21.1` and `26.3` `--reports` (`registries.json` and
//! `blocks.json`) and cross-verified against Sunrise (`sunrise-org/sunrise` @ `ada3964`).
//! At runtime, callers may invoke [`crate::api::load_sunrise_registries_json`] (or set
//! `SUNRISE_REGISTRIES_JSON`) to verify these tables against the installed Sunrise `814d486`
//! build's `registries.json` and install dynamic overrides if any ID drifted.
//!
//! Renamed entries mapped explicitly:
//! - Block & item: `minecraft:chain` -> `minecraft:iron_chain`
//! - Entity types: `minecraft:boat` -> `minecraft:oak_boat`,
//!   `minecraft:chest_boat` -> `minecraft:oak_chest_boat`,
//!   `minecraft:potion` -> `minecraft:splash_potion`
//! - Attributes: `generic.` / `player.` / `zombie.` prefixes stripped (all 31 map cleanly)
//!
//! Unmapped entries removed in `26.3` (return `None` from `767 -> 777` lookups):
//! - `minecraft:block_entity_type`: `minecraft:bed`
//! - `minecraft:command_argument_type`: `minecraft:color`
//! - `minecraft:sound_event`: `minecraft:entity.goat.screaming.horn_break`,
//!   `minecraft:entity.leash_knot.break`, `minecraft:entity.leash_knot.place`,
//!   `minecraft:entity.puffer_fish.ambient`, `minecraft:entity.wolf.howl`,
//!   `minecraft:item.goat_horn.play`

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use crate::api::RegistrySyncReport;

include!("vanilla_registries_generated.rs");

#[inline]
fn lookup_run(runs: &[(u32, u32, u32)], id: u32) -> Option<u32> {
    let idx = runs.partition_point(|&(src, _, _)| src <= id);
    if idx == 0 {
        return None;
    }
    let (src, len, dst) = runs[idx - 1];
    let offset = id - src;
    if offset < len {
        Some(dst + offset)
    } else {
        None
    }
}

#[inline]
fn lookup_run_i32(runs: &[(u32, u32, u32)], id: i32) -> Option<i32> {
    let id = u32::try_from(id).ok()?;
    lookup_run(runs, id).map(|mapped| mapped as i32)
}

#[inline]
fn strip_minecraft_prefix(name: &str) -> Option<&str> {
    if let Some((ns, path)) = name.split_once(':') {
        if ns.is_empty() || ns == "minecraft" {
            Some(path)
        } else {
            None
        }
    } else {
        Some(name)
    }
}

#[inline]
fn normalize_command_arg_key(name: &str) -> Option<&str> {
    if let Some((ns, path)) = name.split_once(':') {
        match ns {
            "" | "minecraft" => Some(path),
            "brigadier" => Some(name),
            _ => None,
        }
    } else {
        Some(name)
    }
}

#[inline]
fn lookup_name_i32(table: &[(&str, i32)], name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    let idx = table.binary_search_by_key(&path, |&(k, _)| k).ok()?;
    Some(table[idx].1)
}

#[inline]
fn lookup_name_767(table: &[&'static str], id: i32) -> Option<&'static str> {
    let idx = usize::try_from(id).ok()?;
    table.get(idx).copied()
}

#[inline]
fn in_sorted_ranges(ranges: &[(u32, u32)], value: u32) -> bool {
    let idx = ranges.partition_point(|&(start, _)| start <= value);
    if idx == 0 {
        return false;
    }
    value <= ranges[idx - 1].1
}

// ---------------------------------------------------------------------------
// Blocks (`minecraft:block`: 1060 in 767, 1286 in 777)
// ---------------------------------------------------------------------------

/// Map a vanilla `1.21.1` (`767`) block registry ID to its Sunrise `26.3` (`777`) block ID.
#[allow(dead_code)]
#[inline]
pub fn map_vanilla_block_767_to_777(block_id: u32) -> Option<u32> {
    let mapped = lookup_run(BLOCK_RUNS_767_TO_777, block_id)? as i32;
    u32::try_from(runtime_remap_static_777("block", mapped)).ok()
}

/// Look up a vanilla Sunrise `26.3` (`777`) block registry ID by name (`minecraft:...` or bare).
/// Handles the `1.21.1` rename `minecraft:chain` -> `minecraft:iron_chain`.
#[allow(dead_code)]
#[inline]
pub fn vanilla_block_name_to_777(name: &str) -> Option<u32> {
    let path = strip_minecraft_prefix(name)?;
    let path = if path == "chain" { "iron_chain" } else { path };
    if let Some(id) = runtime_name_to_777("block", path) {
        return u32::try_from(id).ok();
    }
    let idx = BLOCK_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
    Some(BLOCK_NAME_TO_777[idx].1)
}

/// Return `(start_state_id_767, state_count)` for a vanilla `1.21.1` (`767`) block by name.
#[allow(dead_code)]
#[inline]
pub fn vanilla_block_state_info_767(name: &str) -> Option<(u32, u32)> {
    let path = strip_minecraft_prefix(name)?;
    let idx = BLOCK_STATE_INFO_767.binary_search_by_key(&path, |&(k, _, _)| k).ok()?;
    let (_, start, count) = BLOCK_STATE_INFO_767[idx];
    Some((start, count))
}

/// Return the bare vanilla `1.21.1` (`767`) block path owning `state_id` (e.g. `"stone"`).
#[allow(dead_code)]
pub fn vanilla_block_name_from_state_767(state_id: u32) -> Option<&'static str> {
    for &(name, start, count) in BLOCK_STATE_INFO_767 {
        if state_id >= start && state_id < start.saturating_add(count) {
            return Some(name);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Items (`minecraft:item`: 1333 in 767, 1658 in 777)
// ---------------------------------------------------------------------------

/// Look up a vanilla Sunrise `26.3` (`777`) item ID by name (`minecraft:...` or bare).
/// Handles the `1.21.1` rename `minecraft:chain` -> `minecraft:iron_chain`.
#[allow(dead_code)]
#[inline]
pub fn vanilla_item_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    let path = if path == "chain" { "iron_chain" } else { path };
    if let Some(id) = runtime_name_to_777("item", path) {
        return Some(id);
    }
    let idx = ITEM_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
    Some(ITEM_NAME_TO_777[idx].1)
}

/// Return the full `minecraft:...` item name for a vanilla `1.21.1` (`767`) item ID.
#[allow(dead_code)]
#[inline]
pub fn vanilla_item_767_name(item_id: i32) -> Option<&'static str> {
    lookup_name_767(ITEM_NAMES_767, item_id)
}

/// Map a vanilla Sunrise `26.3` (`777`) item ID back to its `1.21.1` (`767`) item ID.
/// Returns `None` for items added after `1.21.1` or modded IDs.
#[allow(dead_code)]
#[inline]
pub fn map_vanilla_item_777_to_767(item_id_777: i32) -> Option<i32> {
    if let Some(mapped) = runtime_item_777_to_767(item_id_777) {
        return mapped;
    }
    lookup_run_i32(ITEM_RUNS_777_TO_767, item_id_777)
}

// ---------------------------------------------------------------------------
// Entity types (`minecraft:entity_type`: 130 in 767, 161 in 777)
// ---------------------------------------------------------------------------

/// Look up the static canonical `26.3` (`777`) entity type ID (`0..=160`) by name
/// (`minecraft:...` or bare), ignoring runtime `registries.json` wire-ID overrides.
/// Handles the `1.21.1` renames `boat` -> `oak_boat`, `chest_boat` -> `oak_chest_boat`,
/// and `potion` -> `splash_potion`.
#[inline]
pub(crate) fn canonical_entity_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    let path = match path {
        "boat" => "oak_boat",
        "chest_boat" => "oak_chest_boat",
        "potion" => "splash_potion",
        other => other,
    };
    let idx = ENTITY_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
    Some(ENTITY_NAME_TO_777[idx].1)
}

/// Look up a vanilla Sunrise `26.3` (`777`) entity type ID by name (`minecraft:...` or bare).
/// Handles the `1.21.1` renames `boat` -> `oak_boat`, `chest_boat` -> `oak_chest_boat`,
/// and `potion` -> `splash_potion`.
#[allow(dead_code)]
#[inline]
pub fn vanilla_entity_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    let path = match path {
        "boat" => "oak_boat",
        "chest_boat" => "oak_chest_boat",
        "potion" => "splash_potion",
        other => other,
    };
    if let Some(id) = runtime_name_to_777("entity_type", path) {
        return Some(id);
    }
    let idx = ENTITY_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
    Some(ENTITY_NAME_TO_777[idx].1)
}

/// Return the full `minecraft:...` entity type name for a vanilla `1.21.1` (`767`) entity ID.
#[allow(dead_code)]
#[inline]
pub fn vanilla_entity_767_name(entity_id: i32) -> Option<&'static str> {
    lookup_name_767(ENTITY_NAMES_767, entity_id)
}

/// Return the canonical `1.21.1` (`767`) entity type ID for a vanilla `minecraft:...` entity name.
#[allow(dead_code)]
pub fn vanilla_entity_name_to_767(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    ENTITY_NAMES_767
        .iter()
        .position(|full| full.strip_prefix("minecraft:") == Some(path))
        .map(|i| i as i32)
}

/// Return whether `entity_type_767` is a subclass of `AgeableMob` in Minecraft `1.21.1` (`767`).
///
/// Cross-verified against Sunrise `26.3` `classes_generated.rs`, excluding the five entities
/// reclassified into `AgeableMob` after `1.21.1`: `dolphin`, `squid`, `glow_squid` (`1.21.2`,
/// `AgeableWaterCreature`) and `slime`, `magma_cube` (`26.x`, `AbstractCubeMob`).
#[allow(dead_code)]
#[inline]
pub fn is_ageable_mob_767(entity_type_767: i32) -> bool {
    matches!(
        entity_type_767,
        2 | 5 | 7 | 14 | 15 | 19 | 22 | 25 | 42 | 43 | 49 | 51 | 53 | 65 | 70 | 71 | 72 | 74 | 75 | 77 | 81 | 84 | 87 | 92 | 95 | 103 | 108 | 111 | 113 | 115 | 122 | 125
    )
}

// ---------------------------------------------------------------------------
// Fluids (`minecraft:fluid`: 5 in 767, 5 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_fluid_767_to_777(fluid_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(FLUID_RUNS_767_TO_777, fluid_id)?;
    Some(runtime_remap_static_777("fluid", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_fluid_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("fluid", path) {
        return Some(id);
    }
    lookup_name_i32(FLUID_NAME_TO_777, name)
}

// ---------------------------------------------------------------------------
// Menus (`minecraft:menu`: 25 in 767, 25 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_menu_767_to_777(menu_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(MENU_RUNS_767_TO_777, menu_id)?;
    Some(runtime_remap_static_777("menu", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_menu_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("menu", path) {
        return Some(id);
    }
    lookup_name_i32(MENU_NAME_TO_777, name)
}

/// Resolve a `767` vanilla `minecraft:menu` numeric ID to its `"minecraft:<path>"` resource name.
#[inline]
pub fn vanilla_menu_767_name(menu_id: i32) -> Option<String> {
    // `MENU_RUNS_767_TO_777` is 1:1 (`0..25 -> 0..25`).
    let (name, _) = MENU_NAME_TO_777.iter().find(|&&(_, id)| id == menu_id)?;
    Some(format!("minecraft:{name}"))
}

// ---------------------------------------------------------------------------
// Mob effects (`minecraft:mob_effect`: 39 in 767, 40 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_mob_effect_767_to_777(effect_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(MOB_EFFECT_RUNS_767_TO_777, effect_id)?;
    Some(runtime_remap_static_777("mob_effect", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_mob_effect_777_to_767(effect_id_777: i32) -> Option<i32> {
    if let Some(mapped) = runtime_mob_effect_777_to_767(effect_id_777) {
        return mapped;
    }
    lookup_run_i32(MOB_EFFECT_RUNS_777_TO_767, effect_id_777)
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_mob_effect_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("mob_effect", path) {
        return Some(id);
    }
    lookup_name_i32(MOB_EFFECT_NAME_TO_777, name)
}

// ---------------------------------------------------------------------------
// Attributes (`minecraft:attribute`: 31 in 767, 40 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_attribute_767_to_777(attribute_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(ATTRIBUTE_RUNS_767_TO_777, attribute_id)?;
    Some(runtime_remap_static_777("attribute", mapped))
}

/// Look up a vanilla Sunrise `26.3` (`777`) attribute ID by name.
/// Strips `1.21.1` `generic.`, `player.`, and `zombie.` prefixes when present.
#[allow(dead_code)]
#[inline]
pub fn vanilla_attribute_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    let path = path
        .strip_prefix("generic.")
        .or_else(|| path.strip_prefix("player."))
        .or_else(|| path.strip_prefix("zombie."))
        .unwrap_or(path);
    if let Some(id) = runtime_name_to_777("attribute", path) {
        return Some(id);
    }
    let idx = ATTRIBUTE_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
    Some(ATTRIBUTE_NAME_TO_777[idx].1)
}

// ---------------------------------------------------------------------------
// Potions (`minecraft:potion`: 46 in 767, 46 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_potion_767_to_777(potion_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(POTION_RUNS_767_TO_777, potion_id)?;
    Some(runtime_remap_static_777("potion", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_potion_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("potion", path) {
        return Some(id);
    }
    lookup_name_i32(POTION_NAME_TO_777, name)
}

// ---------------------------------------------------------------------------
// Block entity types (`minecraft:block_entity_type`: 44 in 767, 49 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_block_entity_type_767_to_777(be_type_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(BLOCK_ENTITY_TYPE_RUNS_767_TO_777, be_type_id)?;
    Some(runtime_remap_static_777("block_entity_type", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_block_entity_type_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("block_entity_type", path) {
        return Some(id);
    }
    lookup_name_i32(BLOCK_ENTITY_TYPE_NAME_TO_777, name)
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_block_entity_type_767_name(be_type_id: i32) -> Option<&'static str> {
    lookup_name_767(BLOCK_ENTITY_NAMES_767, be_type_id)
}

#[allow(dead_code)]
pub fn vanilla_block_entity_type_name_to_767(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    BLOCK_ENTITY_NAMES_767
        .iter()
        .position(|full| full.strip_prefix("minecraft:") == Some(path))
        .map(|i| i as i32)
}

// ---------------------------------------------------------------------------
// Particles (`minecraft:particle_type`: 109 in 767, 128 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_particle_767_to_777(particle_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(PARTICLE_RUNS_767_TO_777, particle_id)?;
    Some(runtime_remap_static_777("particle_type", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_particle_name_767(particle_id: i32) -> Option<&'static str> {
    lookup_name_767(PARTICLE_NAMES_767, particle_id)
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_particle_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("particle_type", path) {
        return Some(id);
    }
    lookup_name_i32(PARTICLE_NAME_TO_777, name)
}

#[inline]
pub fn static_map_vanilla_particle_767_to_777(particle_id: i32) -> Option<i32> {
    lookup_run_i32(PARTICLE_RUNS_767_TO_777, particle_id)
}

#[inline]
pub fn static_vanilla_particle_name_to_777(name: &str) -> Option<i32> {
    lookup_name_i32(PARTICLE_NAME_TO_777, name)
}

// ---------------------------------------------------------------------------
// Sound events (`minecraft:sound_event`: 1611 in 767, 1991 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_sound_767_to_777(sound_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(SOUND_RUNS_767_TO_777, sound_id)?;
    Some(runtime_remap_static_777("sound_event", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_sound_name_767(sound_id: i32) -> Option<&'static str> {
    lookup_name_767(SOUND_NAMES_767, sound_id)
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_sound_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("sound_event", path) {
        return Some(id);
    }
    lookup_name_i32(SOUND_NAME_TO_777, name)
}

// ---------------------------------------------------------------------------
// Command argument types (`minecraft:command_argument_type`: 54 in 767, 62 in 777)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_command_arg_767_to_777(arg_id: i32) -> Option<i32> {
    let mapped = lookup_run_i32(COMMAND_ARG_RUNS_767_TO_777, arg_id)?;
    Some(runtime_remap_static_777("command_argument_type", mapped))
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_command_arg_767_name(arg_id: i32) -> Option<&'static str> {
    let idx = usize::try_from(arg_id).ok()?;
    VANILLA_COMMAND_ARGS_767.get(idx).copied()
}

#[allow(dead_code)]
pub fn vanilla_command_arg_name_to_767(name: &str) -> Option<i32> {
    let normalized = if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    };
    VANILLA_COMMAND_ARGS_767
        .iter()
        .position(|&entry| entry == normalized)
        .map(|i| i as i32)
}

#[allow(dead_code)]
pub fn vanilla_command_arg_name_to_777(name: &str) -> Option<i32> {
    let key = normalize_command_arg_key(name)?;
    let target_key = if key == "color" { "team_color" } else { key };
    if let Some(id) = runtime_name_to_777("command_argument_type", target_key) {
        return Some(id);
    }
    if target_key == "team_color" {
        return Some(runtime_remap_static_777("command_argument_type", 16));
    }
    let id_767 = vanilla_command_arg_name_to_767(name)?;
    let static_777 = if id_767 == 16 {
        16
    } else {
        lookup_run_i32(COMMAND_ARG_RUNS_767_TO_777, id_767)?
    };
    Some(runtime_remap_static_777("command_argument_type", static_777))
}

// ---------------------------------------------------------------------------
// Data component types (`minecraft:data_component_type`: 57 in 767)
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[inline]
pub fn vanilla_data_component_767_name(id: i32) -> Option<&'static str> {
    let idx = usize::try_from(id).ok()?;
    VANILLA_DATA_COMPONENTS_767.get(idx).copied()
}

#[allow(dead_code)]
pub fn vanilla_data_component_name_to_767(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    VANILLA_DATA_COMPONENTS_767
        .iter()
        .position(|full| full.strip_prefix("minecraft:") == Some(path))
        .map(|i| i as i32)
}

// ---------------------------------------------------------------------------
// Villager types/professions & mob variants
// ---------------------------------------------------------------------------

const VILLAGER_TYPES_ALPHA: [&str; 7] = [
    "desert", "jungle", "plains", "savanna", "snow", "swamp", "taiga",
];

const VILLAGER_PROFESSIONS_ORDER: [&str; 15] = [
    "none",
    "armorer",
    "butcher",
    "cartographer",
    "cleric",
    "farmer",
    "fisherman",
    "fletcher",
    "leatherworker",
    "librarian",
    "mason",
    "nitwit",
    "shepherd",
    "toolsmith",
    "weaponsmith",
];

const CAT_VARIANTS_767: [&str; 11] = [
    "tabby",
    "black",
    "red",
    "siamese",
    "british_shorthair",
    "calico",
    "persian",
    "ragdoll",
    "white",
    "jellie",
    "all_black",
];

const CAT_VARIANTS_777: [&str; 11] = [
    "all_black",
    "black",
    "british_shorthair",
    "calico",
    "jellie",
    "persian",
    "ragdoll",
    "red",
    "siamese",
    "tabby",
    "white",
];

const FROG_VARIANTS_767: [&str; 3] = ["temperate", "warm", "cold"];
const FROG_VARIANTS_777: [&str; 3] = ["cold", "temperate", "warm"];

const WOLF_VARIANTS_777: [&str; 9] = [
    "ashen", "black", "chestnut", "pale", "rusty", "snowy", "spotted", "striped", "woods",
];

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_villager_type_767_to_777(id: i32) -> Option<i32> {
    let idx = usize::try_from(id).ok()?;
    if idx >= VILLAGER_TYPES_ALPHA.len() {
        return None;
    }
    Some(runtime_remap_static_777("villager_type", id))
}

#[allow(dead_code)]
pub fn vanilla_villager_type_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("villager_type", path) {
        return Some(id);
    }
    VILLAGER_TYPES_ALPHA
        .iter()
        .position(|&entry| entry == path)
        .map(|i| i as i32)
}

#[allow(dead_code)]
#[inline]
pub fn map_vanilla_villager_profession_767_to_777(id: i32) -> Option<i32> {
    let idx = usize::try_from(id).ok()?;
    if idx >= VILLAGER_PROFESSIONS_ORDER.len() {
        return None;
    }
    Some(runtime_remap_static_777("villager_profession", id))
}

#[allow(dead_code)]
pub fn vanilla_villager_profession_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("villager_profession", path) {
        return Some(id);
    }
    VILLAGER_PROFESSIONS_ORDER
        .iter()
        .position(|&entry| entry == path)
        .map(|i| i as i32)
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_cat_variant_767_name(id: i32) -> Option<&'static str> {
    let idx = usize::try_from(id).ok()?;
    CAT_VARIANTS_767.get(idx).copied()
}

#[allow(dead_code)]
pub fn vanilla_cat_variant_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("cat_variant", path) {
        return Some(id);
    }
    CAT_VARIANTS_777
        .iter()
        .position(|&entry| entry == path)
        .map(|i| i as i32)
}

#[allow(dead_code)]
#[inline]
pub fn vanilla_frog_variant_767_name(id: i32) -> Option<&'static str> {
    let idx = usize::try_from(id).ok()?;
    FROG_VARIANTS_767.get(idx).copied()
}

#[allow(dead_code)]
pub fn vanilla_frog_variant_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("frog_variant", path) {
        return Some(id);
    }
    FROG_VARIANTS_777
        .iter()
        .position(|&entry| entry == path)
        .map(|i| i as i32)
}

#[allow(dead_code)]
pub fn vanilla_wolf_variant_name_to_777(name: &str) -> Option<i32> {
    let path = strip_minecraft_prefix(name)?;
    if let Some(id) = runtime_name_to_777("wolf_variant", path) {
        return Some(id);
    }
    WOLF_VARIANTS_777
        .iter()
        .position(|&entry| entry == path)
        .map(|i| i as i32)
}

// ---------------------------------------------------------------------------
// Fluid-bearing 26.3 (`777`) block states (13389 states in 9456 ranges)
// ---------------------------------------------------------------------------

/// Return whether a Sunrise `26.3` (`777`) block state carries a non-empty vanilla fluid
/// (`water`, `lava`, `kelp`, `kelp_plant`, `seagrass`, `tall_seagrass`, `bubble_column`,
/// or `waterlogged=true`).
#[allow(dead_code)]
#[inline]
pub fn is_fluid_bearing_block_state_777(state_id: u32) -> bool {
    in_sorted_ranges(FLUID_BEARING_RANGES_777, state_id)
}

// ---------------------------------------------------------------------------
// Runtime `registries.json` drift guard & dynamic `777` override (#43)
// ---------------------------------------------------------------------------

struct RuntimeRegistries777 {
    by_registry: HashMap<String, HashMap<String, i32>>,
    static_777_to_runtime: HashMap<String, HashMap<i32, i32>>,
    item_777_to_767: HashMap<i32, Option<i32>>,
    mob_effect_777_to_767: HashMap<i32, Option<i32>>,
}

static HAS_RUNTIME_REGISTRIES: AtomicBool = AtomicBool::new(false);
static RUNTIME_REGISTRIES: RwLock<Option<Arc<RuntimeRegistries777>>> = RwLock::new(None);
static ACTIVE_SESSIONS: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
thread_local! {
    static TEST_RUNTIME_REGISTRIES: std::cell::RefCell<Option<Arc<RuntimeRegistries777>>> =
        const { std::cell::RefCell::new(None) };
    static TEST_ACTIVE_SESSIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// RAII guard tracking an active bridged session so runtime registry replacement
/// cannot swap global ID mappings underneath live connections.
pub(crate) struct ActiveSessionGuard;

pub(crate) fn enter_active_session() -> ActiveSessionGuard {
    // Synchronize with any in-flight `RUNTIME_REGISTRIES.write()` check before incrementing.
    let _guard = RUNTIME_REGISTRIES.read();
    ACTIVE_SESSIONS.fetch_add(1, Ordering::AcqRel);
    drop(_guard);
    ActiveSessionGuard
}

impl Drop for ActiveSessionGuard {
    fn drop(&mut self) {
        ACTIVE_SESSIONS.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
pub(crate) struct RuntimeRegistriesTestGuard;

#[cfg(test)]
impl RuntimeRegistriesTestGuard {
    pub(crate) fn new() -> Self {
        TEST_RUNTIME_REGISTRIES.with(|cell| {
            *cell.borrow_mut() = None;
        });
        Self
    }
}

#[cfg(test)]
impl Drop for RuntimeRegistriesTestGuard {
    fn drop(&mut self) {
        TEST_RUNTIME_REGISTRIES.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
}

#[cfg(test)]
pub(crate) struct TestActiveSessionGuard;

#[cfg(test)]
impl TestActiveSessionGuard {
    pub(crate) fn new() -> Self {
        TEST_ACTIVE_SESSIONS.with(|c| c.set(c.get() + 1));
        Self
    }
}

#[cfg(test)]
impl Drop for TestActiveSessionGuard {
    fn drop(&mut self) {
        TEST_ACTIVE_SESSIONS.with(|c| c.set(c.get().saturating_sub(1)));
    }
}

#[inline]
fn with_runtime_registries<R>(f: impl FnOnce(&RuntimeRegistries777) -> R) -> Option<R> {
    #[cfg(test)]
    {
        let local = TEST_RUNTIME_REGISTRIES.with(|cell| cell.borrow().clone());
        if let Some(rt) = local {
            return Some(f(&rt));
        }
    }
    if !HAS_RUNTIME_REGISTRIES.load(Ordering::Acquire) {
        return None;
    }
    let guard = RUNTIME_REGISTRIES.read().ok()?;
    guard.as_deref().map(f)
}

#[inline]
fn runtime_name_to_777(registry: &str, path: &str) -> Option<i32> {
    with_runtime_registries(|rt| rt.by_registry.get(registry)?.get(path).copied()).flatten()
}

/// Look up a runtime `registries.json` protocol ID for `"minecraft:<path>"` in `registry`.
#[inline]
pub(crate) fn runtime_entry_name_to_777(registry: &str, raw_name: &str) -> Option<i32> {
    let path = normalize_runtime_entry_path(registry, raw_name)?;
    runtime_name_to_777(registry, path)
}

#[inline]
pub(crate) fn runtime_remap_static_777(registry: &str, static_777: i32) -> i32 {
    with_runtime_registries(|rt| {
        rt.static_777_to_runtime
            .get(registry)
            .and_then(|m| m.get(&static_777))
            .copied()
    })
    .flatten()
    .unwrap_or(static_777)
}

/// Return whether a target (`777` or `779`) block state carries a non-empty vanilla fluid.
#[allow(dead_code)]
#[inline]
pub fn is_fluid_bearing_block_state(state_id: u32, target: crate::target::TargetKind) -> bool {
    if target.is_horizon_779() {
        let Some(state_777) = crate::translate::v779_ids::block_state_down(state_id) else {
            return false;
        };
        is_fluid_bearing_block_state_777(state_777)
    } else {
        is_fluid_bearing_block_state_777(state_id)
    }
}

#[inline]
pub(crate) fn runtime_or_target_id(
    registry: &str,
    static_777: i32,
    target: crate::target::TargetKind,
) -> i32 {
    if let Some(rt_id) = with_runtime_registries(|rt| {
        rt.static_777_to_runtime
            .get(registry)
            .and_then(|m| m.get(&static_777))
            .copied()
    })
    .flatten()
    {
        return rt_id;
    }
    if target.is_horizon_779() {
        crate::translate::v779_ids::remap_static_up(registry, static_777)
    } else {
        static_777
    }
}

#[inline]
pub(crate) fn runtime_item_777_to_767(item_id_777: i32) -> Option<Option<i32>> {
    with_runtime_registries(|rt| rt.item_777_to_767.get(&item_id_777).copied()).flatten()
}

#[inline]
pub(crate) fn runtime_mob_effect_777_to_767(effect_id_777: i32) -> Option<Option<i32>> {
    with_runtime_registries(|rt| rt.mob_effect_777_to_767.get(&effect_id_777).copied()).flatten()
}

#[inline]
pub(crate) fn static_map_vanilla_item_777_to_767(item_id_777: i32) -> Option<i32> {
    lookup_run_i32(ITEM_RUNS_777_TO_767, item_id_777)
}

#[inline]
pub(crate) fn static_map_vanilla_mob_effect_777_to_767(effect_id_777: i32) -> Option<i32> {
    lookup_run_i32(MOB_EFFECT_RUNS_777_TO_767, effect_id_777)
}

#[inline]
pub(crate) fn static_map_vanilla_registry_767_for_target(
    registry: &str,
    id_767: i32,
    target: crate::target::TargetKind,
) -> Option<i32> {
    let static_777 = match registry {
        "block" => lookup_run(BLOCK_RUNS_767_TO_777, u32::try_from(id_767).ok()?)? as i32,
        "item" => return crate::vanilla_map::map_vanilla_item_767_for_target(id_767, target),
        "entity_type" => {
            return crate::vanilla_map::map_vanilla_entity_767_for_target(id_767, target);
        }
        "fluid" => lookup_run_i32(FLUID_RUNS_767_TO_777, id_767)?,
        "menu" => lookup_run_i32(MENU_RUNS_767_TO_777, id_767)?,
        "mob_effect" => lookup_run_i32(MOB_EFFECT_RUNS_767_TO_777, id_767)?,
        "particle_type" => lookup_run_i32(PARTICLE_RUNS_767_TO_777, id_767)?,
        "sound_event" => lookup_run_i32(SOUND_RUNS_767_TO_777, id_767)?,
        "command_argument_type" => lookup_run_i32(COMMAND_ARG_RUNS_767_TO_777, id_767)?,
        _ => return None,
    };
    Some(runtime_or_target_id(registry, static_777, target))
}

#[inline]
pub(crate) fn vanilla_entry_name_for_target(
    registry: &str,
    raw_name: &str,
    target: crate::target::TargetKind,
) -> Option<i32> {
    if let Some(rt_id) = runtime_entry_name_to_777(registry, raw_name) {
        return Some(rt_id);
    }
    let static_777 = if registry == "command_argument_type" {
        let key = normalize_command_arg_key(raw_name)?;
        if key == "color" || key == "team_color" {
            16
        } else {
            let id_767 = vanilla_command_arg_name_to_767(raw_name)?;
            if id_767 == 16 {
                16
            } else {
                lookup_run_i32(COMMAND_ARG_RUNS_767_TO_777, id_767)?
            }
        }
    } else {
        let path = normalize_runtime_entry_path(registry, raw_name)?;
        static_id_777_for_drift_check(registry, path)?
    };
    Some(if target.is_horizon_779() {
        crate::translate::v779_ids::remap_static_up(registry, static_777)
    } else {
        static_777
    })
}

fn normalize_runtime_entry_path<'a>(registry: &str, raw_name: &'a str) -> Option<&'a str> {
    let path = strip_minecraft_prefix(raw_name)?;
    Some(match (registry, path) {
        ("block" | "item", "chain") => "iron_chain",
        ("entity_type", "boat") => "oak_boat",
        ("entity_type", "chest_boat") => "oak_chest_boat",
        ("entity_type", "potion") => "splash_potion",
        ("attribute", p) => p
            .strip_prefix("generic.")
            .or_else(|| p.strip_prefix("player."))
            .or_else(|| p.strip_prefix("zombie."))
            .unwrap_or(p),
        ("command_argument_type", "color") => "team_color",
        (_, p) => p,
    })
}

fn static_id_777_for_drift_check(registry: &str, path: &str) -> Option<i32> {
    match registry {
        "block" => {
            let idx = BLOCK_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
            Some(BLOCK_NAME_TO_777[idx].1 as i32)
        }
        "item" => {
            let idx = ITEM_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
            Some(ITEM_NAME_TO_777[idx].1)
        }
        "entity_type" => {
            let idx = ENTITY_NAME_TO_777.binary_search_by_key(&path, |&(k, _)| k).ok()?;
            Some(ENTITY_NAME_TO_777[idx].1)
        }
        "fluid" => lookup_name_i32(FLUID_NAME_TO_777, path),
        "menu" => lookup_name_i32(MENU_NAME_TO_777, path),
        "mob_effect" => lookup_name_i32(MOB_EFFECT_NAME_TO_777, path),
        "attribute" => lookup_name_i32(ATTRIBUTE_NAME_TO_777, path),
        "potion" => lookup_name_i32(POTION_NAME_TO_777, path),
        "block_entity_type" => lookup_name_i32(BLOCK_ENTITY_TYPE_NAME_TO_777, path),
        "particle_type" => lookup_name_i32(PARTICLE_NAME_TO_777, path),
        "sound_event" => lookup_name_i32(SOUND_NAME_TO_777, path),
        "command_argument_type" => {
            let id_767 = VANILLA_COMMAND_ARGS_767
                .iter()
                .position(|&entry| {
                    let Some(entry_key) = normalize_command_arg_key(entry) else {
                        return false;
                    };
                    entry_key == path || (path == "team_color" && entry_key == "color")
                })
                .map(|i| i as i32)?;
            if id_767 == 16 {
                Some(16)
            } else {
                lookup_run_i32(COMMAND_ARG_RUNS_767_TO_777, id_767)
            }
        }
        "villager_type" => VILLAGER_TYPES_ALPHA
            .iter()
            .position(|&entry| entry == path)
            .map(|i| i as i32),
        "villager_profession" => VILLAGER_PROFESSIONS_ORDER
            .iter()
            .position(|&entry| entry == path)
            .map(|i| i as i32),
        _ => None,
    }
}

/// Parse a Sunrise prepared `registries.json`, compare against static `777` tables, log any
/// detected ID drift, and install runtime overrides.
pub(crate) fn load_sunrise_registries_json_str(json: &str) -> Result<RegistrySyncReport, String> {
    let parsed = parse_registries_json(json)?;
    let mut report = RegistrySyncReport {
        registries_checked: 0,
        drifted_entries: 0,
        drift_samples: Vec::new(),
    };

    const CHECKED: &[&str] = &[
        "block",
        "item",
        "entity_type",
        "fluid",
        "menu",
        "mob_effect",
        "attribute",
        "potion",
        "block_entity_type",
        "particle_type",
        "sound_event",
        "command_argument_type",
        "villager_type",
        "villager_profession",
    ];

    let mut static_777_to_runtime: HashMap<String, HashMap<i32, i32>> = HashMap::new();
    for &reg_name in CHECKED {
        let Some(entries) = parsed.get(reg_name) else {
            continue;
        };
        report.registries_checked += 1;
        let reg_overrides = static_777_to_runtime
            .entry(reg_name.to_owned())
            .or_default();
        for (path, &runtime_id) in entries {
            if let Some(static_id) = static_id_777_for_drift_check(reg_name, path) {
                reg_overrides.insert(static_id, runtime_id);
                let expected_static_id = if crate::target::TARGET.is_horizon_779() {
                    crate::translate::v779_ids::remap_static_up(reg_name, static_id)
                } else {
                    static_id
                };
                if expected_static_id != runtime_id {
                    report.drifted_entries += 1;
                    if report.drift_samples.len() < 32 {
                        let sample = if path.contains(':') {
                            format!(
                                "minecraft:{reg_name}/{path}: static={expected_static_id} runtime={runtime_id}"
                            )
                        } else {
                            format!(
                                "minecraft:{reg_name}/minecraft:{path}: static={expected_static_id} runtime={runtime_id}"
                            )
                        };
                        report.drift_samples.push(sample);
                    }
                }
            }
        }
    }

    if report.drifted_entries > 0 {
        eprintln!(
            "[nf-bridge] detected {} drifted registry ID(s) in runtime registries.json across {} registries; applying runtime overrides (samples: {})",
            report.drifted_entries,
            report.registries_checked,
            report.drift_samples.join(", ")
        );
    }

    let mut item_777_to_767: HashMap<i32, Option<i32>> = HashMap::new();
    if let Some(items) = parsed.get("item") {
        // Every runtime ID present in the snapshot is authoritative and defaults to unmapped
        // so a newer-only item occupying a formerly-vanilla wire ID never falls through to static.
        for &id_777 in items.values() {
            item_777_to_767.insert(id_777, None);
        }
        // Any static wire ID vacated by a drifted vanilla item must also not fall through.
        for (path, &runtime_id) in items {
            if let Some(static_id) = static_id_777_for_drift_check("item", path) {
                let expected_static_id = if crate::target::TARGET.is_horizon_779() {
                    crate::translate::v779_ids::remap_static_up("item", static_id)
                } else {
                    static_id
                };
                if expected_static_id != runtime_id {
                    item_777_to_767.entry(expected_static_id).or_insert(None);
                }
            }
        }
        for (id_767, &full_name) in ITEM_NAMES_767.iter().enumerate() {
            if let Some(path) = normalize_runtime_entry_path("item", full_name) {
                if let Some(&id_777) = items.get(path) {
                    item_777_to_767.insert(id_777, Some(id_767 as i32));
                }
            }
        }
    }

    let mut mob_effect_777_to_767: HashMap<i32, Option<i32>> = HashMap::new();
    if let Some(effects) = parsed.get("mob_effect") {
        for &runtime_777 in effects.values() {
            mob_effect_777_to_767.insert(runtime_777, None);
        }
        for (path, &runtime_id) in effects {
            if let Some(static_id) = static_id_777_for_drift_check("mob_effect", path) {
                let expected_static_id = if crate::target::TARGET.is_horizon_779() {
                    crate::translate::v779_ids::remap_static_up("mob_effect", static_id)
                } else {
                    static_id
                };
                if expected_static_id != runtime_id {
                    mob_effect_777_to_767
                        .entry(expected_static_id)
                        .or_insert(None);
                }
            }
        }
        for &(name, static_777) in MOB_EFFECT_NAME_TO_777 {
            if let Some(static_767) = lookup_run_i32(MOB_EFFECT_RUNS_777_TO_767, static_777) {
                if let Some(&runtime_777) = effects.get(name) {
                    mob_effect_777_to_767.insert(runtime_777, Some(static_767));
                }
            }
        }
    }

    let snapshot = Arc::new(RuntimeRegistries777 {
        by_registry: parsed,
        static_777_to_runtime,
        item_777_to_767,
        mob_effect_777_to_767,
    });

    #[cfg(test)]
    {
        if TEST_ACTIVE_SESSIONS.with(|c| c.get()) > 0 {
            return Err(
                "cannot replace Sunrise runtime registries while bridged session(s) are active; load registries before connecting"
                    .to_owned(),
            );
        }
        TEST_RUNTIME_REGISTRIES.with(|cell| {
            *cell.borrow_mut() = Some(snapshot);
        });
    }
    #[cfg(not(test))]
    {
        let mut guard = RUNTIME_REGISTRIES
            .write()
            .map_err(|_| "runtime registries lock poisoned".to_owned())?;
        if ACTIVE_SESSIONS.load(Ordering::Acquire) > 0 {
            return Err(
                "cannot replace Sunrise runtime registries while bridged session(s) are active; load registries before connecting"
                    .to_owned(),
            );
        }
        *guard = Some(snapshot);
        HAS_RUNTIME_REGISTRIES.store(true, Ordering::Release);
    }
    Ok(report)
}

/// Minimal zero-dependency parser for Mojang/Sunrise `registries.json`:
/// `{ "<registry>": { "entries": { "<entry>": { "protocol_id": <i32> } } } }`.
fn parse_registries_json(input: &str) -> Result<HashMap<String, HashMap<String, i32>>, String> {
    let mut p = JsonScanner::new(input);
    let mut out = HashMap::new();
    p.skip_ws();
    p.expect_byte(b'{')?;
    p.skip_ws();
    if p.consume_byte(b'}') {
        return Ok(out);
    }
    loop {
        p.skip_ws();
        let reg_key = p.parse_string()?;
        p.skip_ws();
        p.expect_byte(b':')?;
        let norm_reg = strip_minecraft_prefix(&reg_key);
        let allow_brigadier = norm_reg == Some("command_argument_type");
        let entries = parse_registry_object(&mut p, allow_brigadier)?;
        if let Some(norm_reg) = norm_reg {
            if !entries.is_empty() {
                out.insert(norm_reg.to_owned(), entries);
            }
        }
        p.skip_ws();
        if p.consume_byte(b',') {
            continue;
        }
        p.expect_byte(b'}')?;
        break;
    }
    Ok(out)
}

fn parse_registry_object(
    p: &mut JsonScanner<'_>,
    allow_brigadier: bool,
) -> Result<HashMap<String, i32>, String> {
    let mut entries = HashMap::new();
    p.skip_ws();
    p.expect_byte(b'{')?;
    p.skip_ws();
    if p.consume_byte(b'}') {
        return Ok(entries);
    }
    loop {
        p.skip_ws();
        let key = p.parse_string()?;
        p.skip_ws();
        p.expect_byte(b':')?;
        if key == "entries" {
            entries = parse_entries_object(p, allow_brigadier)?;
        } else {
            p.skip_value()?;
        }
        p.skip_ws();
        if p.consume_byte(b',') {
            continue;
        }
        p.expect_byte(b'}')?;
        break;
    }
    Ok(entries)
}

fn parse_entries_object(
    p: &mut JsonScanner<'_>,
    allow_brigadier: bool,
) -> Result<HashMap<String, i32>, String> {
    let mut entries = HashMap::new();
    p.skip_ws();
    p.expect_byte(b'{')?;
    p.skip_ws();
    if p.consume_byte(b'}') {
        return Ok(entries);
    }
    loop {
        p.skip_ws();
        let entry_key = p.parse_string()?;
        p.skip_ws();
        p.expect_byte(b':')?;
        let protocol_id = parse_entry_protocol_id(p)?;
        let normalized = if allow_brigadier {
            normalize_command_arg_key(&entry_key)
        } else {
            strip_minecraft_prefix(&entry_key)
        };
        if let (Some(path), Some(id)) = (normalized, protocol_id) {
            entries.insert(path.to_owned(), id);
        }
        p.skip_ws();
        if p.consume_byte(b',') {
            continue;
        }
        p.expect_byte(b'}')?;
        break;
    }
    Ok(entries)
}

fn parse_entry_protocol_id(p: &mut JsonScanner<'_>) -> Result<Option<i32>, String> {
    let mut protocol_id = None;
    p.skip_ws();
    p.expect_byte(b'{')?;
    p.skip_ws();
    if p.consume_byte(b'}') {
        return Ok(None);
    }
    loop {
        p.skip_ws();
        let key = p.parse_string()?;
        p.skip_ws();
        p.expect_byte(b':')?;
        if key == "protocol_id" {
            protocol_id = Some(p.parse_i32()?);
        } else {
            p.skip_value()?;
        }
        p.skip_ws();
        if p.consume_byte(b',') {
            continue;
        }
        p.expect_byte(b'}')?;
        break;
    }
    Ok(protocol_id)
}

struct JsonScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonScanner<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_byte(&mut self) -> Result<u8, String> {
        let b = *self
            .bytes
            .get(self.pos)
            .ok_or_else(|| format!("unexpected EOF in JSON at byte {}", self.pos))?;
        self.pos += 1;
        Ok(b)
    }

    fn consume_byte(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
        let got = self.next_byte()?;
        if got == expected {
            Ok(())
        } else {
            Err(format!(
                "expected '{}' at byte {}, got '{}'",
                expected as char, self.pos - 1, got as char
            ))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws();
        self.expect_byte(b'"')?;
        let mut out = String::new();
        loop {
            let b = self.next_byte()?;
            match b {
                b'"' => return Ok(out),
                b'\\' => match self.next_byte()? {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("invalid JSON escape \\{}", other as char)),
                },
                c if c < 0x80 => out.push(c as char),
                _ => {
                    // Decode UTF-8 sequence starting at self.pos - 1.
                    let start = self.pos - 1;
                    let mut end = start + 1;
                    while end < self.bytes.len() && (self.bytes[end] & 0xC0) == 0x80 {
                        end += 1;
                    }
                    let slice = std::str::from_utf8(&self.bytes[start..end])
                        .map_err(|_| "invalid UTF-8 in JSON string".to_owned())?;
                    out.push_str(slice);
                    self.pos = end;
                }
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u32, String> {
        let mut val = 0u32;
        for _ in 0..4 {
            let d = self.next_byte()?;
            let nib = match d {
                b'0'..=b'9' => (d - b'0') as u32,
                b'a'..=b'f' => (d - b'a' + 10) as u32,
                b'A'..=b'F' => (d - b'A' + 10) as u32,
                _ => return Err("invalid \\uXXXX hex digit".to_owned()),
            };
            val = (val << 4) | nib;
        }
        Ok(val)
    }

    fn parse_i32(&mut self) -> Result<i32, String> {
        self.skip_ws();
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid number in JSON".to_owned())?;
        s.parse::<i32>()
            .map_err(|e| format!("invalid i32 '{s}' in JSON: {e}"))
    }

    fn skip_value(&mut self) -> Result<(), String> {
        self.skip_ws();
        match self.peek().ok_or("unexpected EOF in JSON value")? {
            b'"' => {
                let _ = self.parse_string()?;
                Ok(())
            }
            b'{' => {
                self.pos += 1;
                self.skip_ws();
                if self.consume_byte(b'}') {
                    return Ok(());
                }
                loop {
                    self.skip_ws();
                    let _ = self.parse_string()?;
                    self.skip_ws();
                    self.expect_byte(b':')?;
                    self.skip_value()?;
                    self.skip_ws();
                    if self.consume_byte(b',') {
                        continue;
                    }
                    self.expect_byte(b'}')?;
                    return Ok(());
                }
            }
            b'[' => {
                self.pos += 1;
                self.skip_ws();
                if self.consume_byte(b']') {
                    return Ok(());
                }
                loop {
                    self.skip_value()?;
                    self.skip_ws();
                    if self.consume_byte(b',') {
                        continue;
                    }
                    self.expect_byte(b']')?;
                    return Ok(());
                }
            }
            b't' => self.expect_literal(b"true"),
            b'f' => self.expect_literal(b"false"),
            b'n' => self.expect_literal(b"null"),
            b'-' | b'0'..=b'9' => {
                if self.peek() == Some(b'-') {
                    self.pos += 1;
                }
                while let Some(b) = self.peek() {
                    if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Ok(())
            }
            other => Err(format!("unexpected JSON token '{}' at {}", other as char, self.pos)),
        }
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Result<(), String> {
        for &b in lit {
            self.expect_byte(b)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_map::{map_vanilla_entity_767_to_777, map_vanilla_item_767_to_777};

    fn assert_runs_sorted_and_disjoint(runs: &[(u32, u32, u32)], max_exclusive: u32) {
        let mut prev_end = 0u32;
        for &(src, len, _dst) in runs {
            assert!(len > 0, "zero-length run at {src}");
            assert!(src >= prev_end, "unsorted or overlapping run at {src} < {prev_end}");
            prev_end = src.checked_add(len).unwrap();
            assert!(prev_end <= max_exclusive, "run exceeds {max_exclusive}: {prev_end}");
        }
    }

    fn assert_ranges_sorted_and_merged(ranges: &[(u32, u32)]) {
        let mut prev_end: Option<u32> = None;
        for &(start, end) in ranges {
            assert!(start <= end, "inverted range ({start}, {end})");
            if let Some(pe) = prev_end {
                assert!(start > pe + 1, "unmerged or overlapping range ({start}, {end}) after {pe}");
            }
            prev_end = Some(end);
        }
    }

    fn assert_name_table_sorted<T: Copy>(table: &[(&str, T)]) {
        for pair in table.windows(2) {
            assert!(pair[0].0 < pair[1].0, "unsorted or duplicate key: {} >= {}", pair[0].0, pair[1].0);
        }
    }

    #[test]
    fn generated_tables_are_well_formed() {
        assert_runs_sorted_and_disjoint(BLOCK_RUNS_767_TO_777, 1060);
        assert_runs_sorted_and_disjoint(ITEM_RUNS_777_TO_767, 1658);
        assert_runs_sorted_and_disjoint(FLUID_RUNS_767_TO_777, 5);
        assert_runs_sorted_and_disjoint(MENU_RUNS_767_TO_777, 25);
        assert_runs_sorted_and_disjoint(MOB_EFFECT_RUNS_767_TO_777, 39);
        assert_runs_sorted_and_disjoint(MOB_EFFECT_RUNS_777_TO_767, 40);
        assert_runs_sorted_and_disjoint(ATTRIBUTE_RUNS_767_TO_777, 31);
        assert_runs_sorted_and_disjoint(POTION_RUNS_767_TO_777, 46);
        assert_runs_sorted_and_disjoint(BLOCK_ENTITY_TYPE_RUNS_767_TO_777, 44);
        assert_runs_sorted_and_disjoint(PARTICLE_RUNS_767_TO_777, 109);
        assert_runs_sorted_and_disjoint(SOUND_RUNS_767_TO_777, 1611);
        assert_runs_sorted_and_disjoint(COMMAND_ARG_RUNS_767_TO_777, 54);

        assert_ranges_sorted_and_merged(FLUID_BEARING_RANGES_777);

        assert_name_table_sorted(BLOCK_NAME_TO_777);
        assert_name_table_sorted(ITEM_NAME_TO_777);
        assert_name_table_sorted(ENTITY_NAME_TO_777);
        assert_name_table_sorted(FLUID_NAME_TO_777);
        assert_name_table_sorted(MENU_NAME_TO_777);
        assert_name_table_sorted(MOB_EFFECT_NAME_TO_777);
        assert_name_table_sorted(ATTRIBUTE_NAME_TO_777);
        assert_name_table_sorted(POTION_NAME_TO_777);
        assert_name_table_sorted(BLOCK_ENTITY_TYPE_NAME_TO_777);
        assert_name_table_sorted(PARTICLE_NAME_TO_777);
        assert_name_table_sorted(SOUND_NAME_TO_777);

        for pair in BLOCK_STATE_INFO_767.windows(2) {
            assert!(pair[0].0 < pair[1].0, "unsorted block state info: {} >= {}", pair[0].0, pair[1].0);
        }
        let total_states: u32 = BLOCK_STATE_INFO_767.iter().map(|&(_, _, count)| count).sum();
        assert_eq!(total_states, 26_684);
    }

    #[test]
    fn block_item_entity_lookups_and_renames_match_vanilla_map() {
        // Blocks & chain -> iron_chain
        assert_eq!(map_vanilla_block_767_to_777(309), Some(400));
        assert_eq!(vanilla_block_name_to_777("minecraft:chain"), vanilla_block_name_to_777("minecraft:iron_chain"));
        assert_eq!(vanilla_block_name_to_777("chain"), vanilla_block_name_to_777("iron_chain"));
        assert_eq!(vanilla_block_name_to_777("mymod:chain"), None);
        assert_eq!(vanilla_block_state_info_767("minecraft:dandelion"), Some((2075, 1)));
        assert_eq!(vanilla_block_state_info_767("dandelion"), Some((2075, 1)));
        assert_eq!(vanilla_block_state_info_767("minecraft:chain"), Some((6773, 6)));

        // Items: full round-trip against vanilla_map
        for id767 in 0..1333i32 {
            let id777 = map_vanilla_item_767_to_777(id767).unwrap();
            assert_eq!(map_vanilla_item_777_to_767(id777), Some(id767));
            let name767 = vanilla_item_767_name(id767).unwrap();
            assert_eq!(vanilla_item_name_to_777(name767), Some(id777));
        }
        assert_eq!(vanilla_item_767_name(805), Some("minecraft:diamond"));
        assert_eq!(vanilla_item_name_to_777("minecraft:diamond"), Some(1012));
        assert_eq!(vanilla_item_name_to_777("minecraft:chain"), Some(473));
        assert_eq!(map_vanilla_item_777_to_767(473), Some(356));
        assert_eq!(map_vanilla_item_777_to_767(-1), None);

        // Entities: full cross-check against vanilla_map
        for id767 in 0..130i32 {
            let id777 = map_vanilla_entity_767_to_777(id767).unwrap();
            let name767 = vanilla_entity_767_name(id767).unwrap();
            assert_eq!(vanilla_entity_name_to_777(name767), Some(id777));
        }
        assert_eq!(ENTITY_767_FALLING_BLOCK, 40);
        assert_eq!(ENTITY_767_PLAYER, 128);
        assert_eq!(ENTITY_777_EXPERIENCE_ORB, 50);
        assert_eq!(vanilla_entity_767_name(124), Some("minecraft:zombie"));
        assert_eq!(vanilla_entity_name_to_777("minecraft:zombie"), Some(154));
        assert_eq!(vanilla_entity_name_to_777("boat"), Some(90));
        assert_eq!(vanilla_entity_name_to_777("chest_boat"), Some(91));
        assert_eq!(vanilla_entity_name_to_777("potion"), Some(108));
    }

    #[test]
    fn ageable_mob_767_excludes_post_1_21_1_additions() {
        assert!(is_ageable_mob_767(22));
        assert!(is_ageable_mob_767(113));
        assert!(is_ageable_mob_767(115));
        assert!(is_ageable_mob_767(2));
        assert!(is_ageable_mob_767(43));
        assert!(is_ageable_mob_767(103));
        assert!(is_ageable_mob_767(51));
        // Reclassified after 1.21.1:
        assert!(!is_ageable_mob_767(24));
        assert!(!is_ageable_mob_767(101));
        assert!(!is_ageable_mob_767(48));
        assert!(!is_ageable_mob_767(93));
        assert!(!is_ageable_mob_767(67));
        // Never AgeableMob:
        assert!(!is_ageable_mob_767(124));
        assert!(!is_ageable_mob_767(128));
        assert!(!is_ageable_mob_767(104));
        let count = (0..130i32).filter(|&id| is_ageable_mob_767(id)).count();
        assert_eq!(count, 32);
    }

    #[test]
    fn secondary_registries_and_removed_entries() {
        assert_eq!(map_vanilla_fluid_767_to_777(0), Some(0));
        assert_eq!(vanilla_fluid_name_to_777("minecraft:water"), Some(2));
        assert_eq!(map_vanilla_menu_767_to_777(0), Some(0));
        assert_eq!(vanilla_menu_name_to_777("generic_9x3"), Some(2));

        // Mob effects round-trip cleanly.
        for id767 in 0..39i32 {
            let id777 = map_vanilla_mob_effect_767_to_777(id767).unwrap();
            assert_eq!(map_vanilla_mob_effect_777_to_767(id777), Some(id767));
        }
        assert_eq!(
            vanilla_mob_effect_name_to_777("minecraft:speed"),
            map_vanilla_mob_effect_767_to_777(0)
        );
        assert_eq!(
            map_vanilla_mob_effect_777_to_767(39),
            None
        );

        // Attributes strip generic./player./zombie. prefixes.
        for id767 in 0..31i32 {
            assert!(map_vanilla_attribute_767_to_777(id767).is_some());
        }
        assert_eq!(
            vanilla_attribute_name_to_777("minecraft:generic.max_health"),
            vanilla_attribute_name_to_777("minecraft:max_health")
        );
        assert_eq!(
            vanilla_attribute_name_to_777("minecraft:player.block_break_speed"),
            vanilla_attribute_name_to_777("block_break_speed")
        );
        assert_eq!(
            vanilla_attribute_name_to_777("minecraft:zombie.spawn_reinforcements"),
            vanilla_attribute_name_to_777("spawn_reinforcements")
        );

        // Potions, particles, sounds.
        assert_eq!(
            vanilla_potion_name_to_777("minecraft:water"),
            map_vanilla_potion_767_to_777(0)
        );
        assert_eq!(
            vanilla_particle_name_767(0).and_then(vanilla_particle_name_to_777),
            map_vanilla_particle_767_to_777(0)
        );
        assert_eq!(
            vanilla_sound_name_767(0).and_then(vanilla_sound_name_to_777),
            map_vanilla_sound_767_to_777(0)
        );

        // Removed entries return None.
        assert_eq!(
            map_vanilla_block_entity_type_767_to_777(24),
            None
        );
        assert_eq!(
            map_vanilla_command_arg_767_to_777(16),
            None
        );
        for missing_sound in [
            626,
            778,
            779,
            1139,
            1555,
            617,
        ] {
            assert_eq!(map_vanilla_sound_767_to_777(missing_sound), None);
        }
    }

    #[test]
    fn fluid_bearing_block_states_777_match_anchors() {
        assert!(!is_fluid_bearing_block_state_777(0)); // air
        assert!(!is_fluid_bearing_block_state_777(1)); // stone
        assert!(is_fluid_bearing_block_state_777(89)); // water
        assert!(is_fluid_bearing_block_state_777(105)); // lava
        assert!(is_fluid_bearing_block_state_777(18419));
        assert!(is_fluid_bearing_block_state_777(18445));
        assert!(is_fluid_bearing_block_state_777(2370));
        assert!(is_fluid_bearing_block_state_777(2372));
        assert!(is_fluid_bearing_block_state_777(18651));
        assert!(!is_fluid_bearing_block_state_777(99_999));
    }

    #[test]
    fn runtime_registries_json_detects_drift_and_overrides_lookups() {
        let _guard = RuntimeRegistriesTestGuard::new();

        // Baseline lookup before override.
        let base_item = vanilla_item_name_to_777("minecraft:diamond").unwrap();
        assert_ne!(base_item, 7777);

        let json = r#"{
            "minecraft:block": { "entries": { "minecraft:stone": { "protocol_id": 9101 } } },
            "minecraft:item": { "entries": { "minecraft:diamond": { "protocol_id": 7777 } } },
            "minecraft:entity_type": { "entries": { "minecraft:zombie": { "protocol_id": 9102 } } },
            "minecraft:fluid": { "entries": { "minecraft:lava": { "protocol_id": 9103 } } },
            "minecraft:menu": { "entries": { "minecraft:furnace": { "protocol_id": 9104 } } },
            "minecraft:mob_effect": { "entries": { "minecraft:poison": { "protocol_id": 9105 } } },
            "minecraft:attribute": { "entries": { "minecraft:max_health": { "protocol_id": 9106 } } },
            "minecraft:potion": { "entries": { "minecraft:healing": { "protocol_id": 9107 } } },
            "minecraft:block_entity_type": { "entries": { "minecraft:piston": { "protocol_id": 9108 } } },
            "minecraft:particle_type": { "entries": { "minecraft:flame": { "protocol_id": 9109 } } },
            "minecraft:sound_event": { "entries": { "minecraft:entity.experience_orb.pickup": { "protocol_id": 9110 } } },
            "minecraft:command_argument_type": { "entries": { "minecraft:team_color": { "protocol_id": 9111 }, "minecraft:uuid": { "protocol_id": 9114 } } },
            "minecraft:villager_type": { "entries": { "minecraft:plains": { "protocol_id": 9112 } } },
            "minecraft:villager_profession": { "entries": { "minecraft:farmer": { "protocol_id": 9113 } } }
        }"#;
        let report = crate::api::load_sunrise_registries_json_str(json).expect("valid registries json");
        assert!(report.registries_checked >= 14);
        assert!(report.drifted_entries >= 10);
        assert!(!report.drift_samples.is_empty());

        assert_eq!(vanilla_block_name_to_777("minecraft:stone"), Some(9101));
        assert_eq!(vanilla_item_name_to_777("minecraft:diamond"), Some(7777));
        assert_eq!(vanilla_entity_name_to_777("minecraft:zombie"), Some(9102));
        assert_eq!(vanilla_fluid_name_to_777("minecraft:lava"), Some(9103));
        assert_eq!(vanilla_menu_name_to_777("minecraft:furnace"), Some(9104));
        assert_eq!(vanilla_mob_effect_name_to_777("minecraft:poison"), Some(9105));
        assert_eq!(vanilla_attribute_name_to_777("minecraft:max_health"), Some(9106));
        assert_eq!(vanilla_potion_name_to_777("minecraft:healing"), Some(9107));
        assert_eq!(vanilla_block_entity_type_name_to_777("minecraft:piston"), Some(9108));
        assert_eq!(vanilla_particle_name_to_777("minecraft:flame"), Some(9109));
        assert_eq!(
            vanilla_sound_name_to_777("minecraft:entity.experience_orb.pickup"),
            Some(9110)
        );
        assert_eq!(vanilla_command_arg_name_to_777("minecraft:color"), Some(9111));
        assert_eq!(vanilla_villager_type_name_to_777("minecraft:plains"), Some(9112));
        assert_eq!(
            vanilla_villager_profession_name_to_777("minecraft:farmer"),
            Some(9113)
        );
        // Also verify static 767->777 path routes through runtime override table.
        assert_eq!(map_vanilla_menu_767_to_777(14), Some(9104));
        assert_eq!(map_vanilla_command_arg_767_to_777(53), Some(9114));
        assert_eq!(crate::remap::RemapTable::new().remap_command_arg(16), Some(9111));
    }

    #[test]
    fn runtime_registries_preserve_brigadier_command_arguments() {
        let _guard = RuntimeRegistriesTestGuard::new();
        let json = r#"{
            "minecraft:command_argument_type": {
                "entries": {
                    "brigadier:integer": { "protocol_id": 70 },
                    "brigadier:string": { "protocol_id": 71 },
                    "minecraft:team_color": { "protocol_id": 72 }
                }
            }
        }"#;
        let report = crate::api::load_sunrise_registries_json_str(json).expect("valid registries json");
        assert_eq!(report.drifted_entries, 3);
        let expected_int_static = if crate::target::TARGET.is_horizon_779() {
            24
        } else {
            3
        };
        let expected_sample = format!(
            "command_argument_type/brigadier:integer: static={expected_int_static} runtime=70"
        );
        assert!(
            report
                .drift_samples
                .iter()
                .any(|s| s.contains(&expected_sample)),
            "unexpected drift samples: {:?}",
            report.drift_samples
        );
        assert_eq!(vanilla_command_arg_name_to_777("brigadier:integer"), Some(70));
        assert_eq!(map_vanilla_command_arg_767_to_777(3), Some(70));
        assert_eq!(vanilla_command_arg_name_to_777("brigadier:string"), Some(71));
        assert_eq!(map_vanilla_command_arg_767_to_777(5), Some(71));
        assert_eq!(vanilla_command_arg_name_to_777("minecraft:team_color"), Some(72));
        assert_eq!(vanilla_command_arg_name_to_777("minecraft:color"), Some(72));
    }

    #[test]
    fn runtime_reverse_lookups_distinguish_unsupported_and_vacated_ids() {
        let _guard = RuntimeRegistriesTestGuard::new();
        let diamond_static_id = if crate::target::TARGET.is_horizon_779() {
            1035
        } else {
            1012
        };
        let json = format!(
            r#"{{
            "minecraft:item": {{
                "entries": {{
                    "minecraft:diamond": {{ "protocol_id": 2000 }},
                    "minecraft:copper_sword": {{ "protocol_id": {diamond_static_id} }}
                }}
            }},
            "minecraft:mob_effect": {{
                "entries": {{
                    "minecraft:poison": {{ "protocol_id": 50 }},
                    "minecraft:breath_of_the_nautilus": {{ "protocol_id": 18 }}
                }}
            }}
        }}"#
        );
        crate::api::load_sunrise_registries_json_str(&json).expect("valid registries json");
        let remap = crate::remap::RemapTable::new_for_target(crate::target::TARGET);
        assert_eq!(map_vanilla_item_777_to_767(diamond_static_id), None); // copper_sword has no 767 counterpart
        assert_eq!(remap.remap_item_777_to_767(diamond_static_id), None);
        assert_eq!(map_vanilla_item_777_to_767(2000), Some(805)); // diamond moved to 2000
        assert_eq!(map_vanilla_item_777_to_767(1), Some(1)); // unmentioned stone falls back statically

        assert_eq!(map_vanilla_mob_effect_777_to_767(18), None); // breath_of_the_nautilus has no 767 counterpart
        assert_eq!(map_vanilla_mob_effect_777_to_767(50), Some(18)); // poison moved to 50

        // Vacated static ID (even without a new item occupying it) must also return None.
        let vacated_json = r#"{
            "minecraft:item": {
                "entries": {
                    "minecraft:diamond": { "protocol_id": 2001 }
                }
            }
        }"#;
        crate::api::load_sunrise_registries_json_str(vacated_json).expect("valid registries json");
        assert_eq!(map_vanilla_item_777_to_767(diamond_static_id), None);
        assert_eq!(remap.remap_item_777_to_767(diamond_static_id), None);
        assert_eq!(map_vanilla_item_777_to_767(2001), Some(805));
        assert_eq!(remap.remap_item_777_to_767(2001), Some(805));
    }

    #[test]
    fn runtime_registries_reject_replacement_while_session_active() {
        let _guard = RuntimeRegistriesTestGuard::new();
        let json = r#"{ "minecraft:item": { "entries": { "minecraft:diamond": { "protocol_id": 2222 } } } }"#;
        {
            let _session = TestActiveSessionGuard::new();
            let err = crate::api::load_sunrise_registries_json_str(json)
                .expect_err("must reject runtime registry replacement during active session");
            assert!(err.contains("active"), "unexpected error: {err}");
        }
        crate::api::load_sunrise_registries_json_str(json)
            .expect("replacement succeeds once no sessions are active");
        assert_eq!(vanilla_item_name_to_777("minecraft:diamond"), Some(2222));
    }
}
