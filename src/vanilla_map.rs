//! Exact vanilla Minecraft `1.21.1` (protocol `767`) -> Sunrise `26.3` (protocol `777`)
//! numeric ID translation tables for block states, items, and entity types.
//!
//! Generated from official Minecraft `1.21.1` and `26.3` `--reports` (`blocks.json` and
//! `registries.json`) and cross-verified against Sunrise `26.3` prepared `registries.json`:
//! - Block states: `0..=26683` (26,684 states -> 26,684 exact property matches in `0..=35722`)
//! - Items: `0..=1332` (1,333 items -> 1,333 exact matches in `0..=1657`)
//! - Entity types: `0..=129` (130 types -> 130 exact matches in `0..=160`)
//!
//! Renamed vanilla entries mapped to their 26.3 equivalents:
//! - Block & item `minecraft:chain` -> `minecraft:iron_chain`
//! - Entities `minecraft:boat` -> `minecraft:oak_boat`,
//!   `minecraft:chest_boat` -> `minecraft:oak_chest_boat`,
//!   `minecraft:potion` -> `minecraft:splash_potion`
//!
//! Each table is run-length encoded as `(src_start, len, dst_start)` sorted by `src_start`,
//! representing the contiguous mapping `src_start + k -> dst_start + k` for `0 <= k < len`.

include!("vanilla_map_generated.rs");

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

/// Translate a vanilla 1.21.1 (`767`) block state ID to its Sunrise 26.3 (`777`) block state ID.
/// Returns `None` for modded block state IDs (`> VANILLA_1_21_1_MAX_BLOCK_STATE_ID`).
#[inline]
pub fn map_vanilla_block_state_767_to_777(state_id: u32) -> Option<u32> {
    lookup_run(BLOCK_STATE_RUNS_767_TO_777, state_id)
}

/// Translate a vanilla 1.21.1 (`767`) item ID to its Sunrise 26.3 (`777`) item ID.
/// Returns `None` for negative or modded item IDs (`> VANILLA_1_21_1_MAX_ITEM_ID`).
#[inline]
#[allow(dead_code)]
pub fn map_vanilla_item_767_to_777(item_id: i32) -> Option<i32> {
    let id = u32::try_from(item_id).ok()?;
    let mapped = lookup_run(ITEM_RUNS_767_TO_777, id)? as i32;
    Some(crate::vanilla_registries::runtime_remap_static_777(
        "item", mapped,
    ))
}

/// Translate a vanilla 1.21.1 (`767`) item ID to the target protocol (`777` or `779`) item ID.
#[inline]
pub(crate) fn map_vanilla_item_767_for_target(
    item_id: i32,
    target: crate::target::TargetKind,
) -> Option<i32> {
    let id = u32::try_from(item_id).ok()?;
    let static_777 = lookup_run(ITEM_RUNS_767_TO_777, id)? as i32;
    Some(crate::vanilla_registries::runtime_or_target_id(
        "item", static_777, target,
    ))
}

/// Translate a vanilla 1.21.1 (`767`) entity type ID to its Sunrise 26.3 (`777`) entity type ID.
/// Returns `None` for negative or modded entity type IDs (`> VANILLA_1_21_1_MAX_ENTITY_ID`).
#[inline]
#[allow(dead_code)]
/// Translate a vanilla 1.21.1 (`767`) entity type ID to its static canonical `26.3` (`777`)
/// ID (`0..=160`), ignoring runtime `registries.json` wire-ID overrides.
#[inline]
pub(crate) fn canonical_vanilla_entity_767_to_777(entity_type_id: i32) -> Option<i32> {
    let id = u32::try_from(entity_type_id).ok()?;
    Some(lookup_run(ENTITY_RUNS_767_TO_777, id)? as i32)
}

pub fn map_vanilla_entity_767_to_777(entity_type_id: i32) -> Option<i32> {
    let mapped = canonical_vanilla_entity_767_to_777(entity_type_id)?;
    Some(crate::vanilla_registries::runtime_remap_static_777(
        "entity_type",
        mapped,
    ))
}

/// Translate a vanilla 1.21.1 (`767`) entity type ID to the target protocol (`777` or `779`) ID.
#[inline]
pub(crate) fn map_vanilla_entity_767_for_target(
    entity_type_id: i32,
    target: crate::target::TargetKind,
) -> Option<i32> {
    let id = u32::try_from(entity_type_id).ok()?;
    let static_777 = lookup_run(ENTITY_RUNS_767_TO_777, id)? as i32;
    Some(crate::vanilla_registries::runtime_or_target_id(
        "entity_type",
        static_777,
        target,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_table_well_formed(runs: &[(u32, u32, u32)], expected_total: u32) {
        let mut cursor = 0u32;
        for &(src, len, _dst) in runs {
            assert_eq!(src, cursor, "gap or overlap in RLE table at {cursor}");
            assert!(len > 0, "zero-length run at {src}");
            cursor += len;
        }
        assert_eq!(cursor, expected_total);
    }

    #[test]
    fn rle_tables_cover_full_vanilla_1_21_1_ranges_without_gaps() {
        assert_table_well_formed(
            BLOCK_STATE_RUNS_767_TO_777,
            VANILLA_1_21_1_MAX_BLOCK_STATE_ID + 1,
        );
        assert_table_well_formed(
            ITEM_RUNS_767_TO_777,
            (VANILLA_1_21_1_MAX_ITEM_ID + 1) as u32,
        );
        assert_table_well_formed(
            ENTITY_RUNS_767_TO_777,
            (VANILLA_1_21_1_MAX_ENTITY_ID + 1) as u32,
        );
    }

    #[test]
    fn maps_verified_vanilla_block_state_anchors() {
        assert_eq!(map_vanilla_block_state_767_to_777(0), Some(0)); // air
        assert_eq!(map_vanilla_block_state_767_to_777(1), Some(1)); // stone
        assert_eq!(map_vanilla_block_state_767_to_777(9), Some(9)); // grass_block
        assert_eq!(map_vanilla_block_state_767_to_777(131), Some(140)); // oak_log
        assert_eq!(map_vanilla_block_state_767_to_777(2_075), Some(3_813)); // dandelion
        assert_eq!(map_vanilla_block_state_767_to_777(6_776), Some(9_983)); // chain -> iron_chain
        assert_eq!(map_vanilla_block_state_767_to_777(7_514), Some(11_318)); // ender_chest
        assert_eq!(map_vanilla_block_state_767_to_777(12_730), Some(17_013)); // magenta_concrete
        assert_eq!(
            map_vanilla_block_state_767_to_777(VANILLA_1_21_1_MAX_BLOCK_STATE_ID + 1),
            None
        );
    }

    #[test]
    fn maps_verified_vanilla_item_and_entity_anchors() {
        assert_eq!(map_vanilla_item_767_to_777(1), Some(1)); // stone
        assert_eq!(map_vanilla_item_767_to_777(356), Some(473)); // chain -> iron_chain
        assert_eq!(map_vanilla_item_767_to_777(557), Some(691)); // magenta_concrete
        assert_eq!(map_vanilla_item_767_to_777(805), Some(1_012)); // diamond
        assert_eq!(map_vanilla_item_767_to_777(VANILLA_1_21_1_MAX_ITEM_ID + 1), None);
        assert_eq!(map_vanilla_item_767_to_777(-1), None);

        assert_eq!(map_vanilla_entity_767_to_777(3), Some(5)); // armor_stand
        assert_eq!(map_vanilla_entity_767_to_777(10), Some(90)); // boat -> oak_boat
        assert_eq!(map_vanilla_entity_767_to_777(124), Some(154)); // zombie
        assert_eq!(map_vanilla_entity_767_to_777(128), Some(159)); // player
        assert_eq!(map_vanilla_entity_767_to_777(VANILLA_1_21_1_MAX_ENTITY_ID + 1), None);
        assert_eq!(map_vanilla_entity_767_to_777(-1), None);
    }
}
