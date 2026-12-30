//! Exact Minecraft `26.3` (protocol `777`) <-> `26.4.1` (protocol `779`) registry ID and
//! block state ID translation tables.
//!
//! Tables copied verbatim from Horizon commit `050b30414bdb49c022cc73e0bcdee6af25f6ea6a`
//! (`crates/horizon-protocol/src/adapter/v26_3_ids.rs`).

#![allow(dead_code)]

include!("v779_ids_generated.rs");

/// `minecraft:poof` particle ID (identical in `26.3` and `26.4.1`).
const POOF_PARTICLE_ID: i32 = 69;

/// Look up `id` in sorted `(from, to, len)` runs.
#[inline]
pub fn lookup_run(runs: &[(u16, u16, u16)], id: i32) -> Option<i32> {
    let id = u16::try_from(id).ok()?;
    let idx = runs.partition_point(|&(from, _, _)| from <= id).checked_sub(1)?;
    let (from, to, len) = runs[idx];
    let offset = id - from;
    (offset < len).then(|| i32::from(to + offset))
}

#[inline]
pub fn block_state_up(state_777: u32) -> u32 {
    if state_777 >= OLD_STATES {
        return state_777;
    }
    lookup_run(BLOCK_STATE_UP, state_777 as i32)
        .map(|v| v as u32)
        .unwrap_or(state_777)
}

#[inline]
pub fn block_state_down(state_779: u32) -> Option<u32> {
    if state_779 >= PINNED_STATES {
        return None;
    }
    lookup_run(BLOCK_STATE_DOWN, state_779 as i32).map(|v| v as u32)
}

#[inline]
pub fn block_up(id_777: u32) -> u32 {
    lookup_run(BLOCK_UP, id_777 as i32)
        .map(|v| v as u32)
        .unwrap_or(id_777)
}

#[inline]
pub fn item_up(id_777: i32) -> i32 {
    lookup_run(ITEM_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn item_down(id_779: i32) -> Option<i32> {
    lookup_run(ITEM_DOWN, id_779)
}

#[inline]
pub fn entity_type_up(id_777: i32) -> i32 {
    lookup_run(ENTITY_TYPE_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn particle_type_up(id_777: i32) -> i32 {
    // Dropped in 26.4.1: `64` (`minecraft:item_snowball`) falls back to `minecraft:poof` (`69`).
    if id_777 == 64 {
        return POOF_PARTICLE_ID;
    }
    lookup_run(PARTICLE_TYPE_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn sound_event_up(id_777: i32) -> i32 {
    lookup_run(SOUND_EVENT_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn data_component_up(id_777: i32) -> i32 {
    lookup_run(DATA_COMPONENT_TYPE_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn data_component_down(id_779: i32) -> i32 {
    lookup_run(DATA_COMPONENT_TYPE_DOWN, id_779).unwrap_or(id_779)
}

#[inline]
pub fn command_argument_type_up(id_777: i32) -> i32 {
    lookup_run(COMMAND_ARGUMENT_TYPE_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn menu_up(id_777: i32) -> i32 {
    lookup_run(MENU_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn mob_effect_up(id_777: i32) -> i32 {
    lookup_run(MOB_EFFECT_UP, id_777).unwrap_or(id_777)
}

#[inline]
pub fn mob_effect_down(id_779: i32) -> Option<i32> {
    lookup_run(MOB_EFFECT_DOWN, id_779)
}

#[inline]
pub fn fluid_up(id_777: i32) -> i32 {
    // 26.4.1 dropped flowing fluid entries from `minecraft:fluid`:
    // 0 = empty -> 0, 1 (flowing_water) -> 1 (water), 2 (water) -> 1,
    // 3 (flowing_lava) -> 2 (lava), 4 (lava) -> 2.
    match id_777 {
        1 => 1,
        3 => 2,
        _ => lookup_run(FLUID_UP, id_777).unwrap_or(id_777),
    }
}

/// Remap a static `26.3` (`777`) protocol ID to `26.4.1` (`779`) for `registry`.
#[inline]
pub fn remap_static_up(registry: &str, id_777: i32) -> i32 {
    match registry {
        "block" => lookup_run(BLOCK_UP, id_777).unwrap_or(id_777),
        "item" => item_up(id_777),
        "entity_type" => entity_type_up(id_777),
        "particle_type" => particle_type_up(id_777),
        "sound_event" => sound_event_up(id_777),
        "data_component_type" => data_component_up(id_777),
        "command_argument_type" => command_argument_type_up(id_777),
        "menu" => menu_up(id_777),
        "mob_effect" => mob_effect_up(id_777),
        "fluid" => fluid_up(id_777),
        _ => id_777,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_sorted_non_overlapping(runs: &[(u16, u16, u16)], name: &str) {
        let mut prev_end = 0u32;
        for &(from, _to, len) in runs {
            assert!(len > 0, "{name}: zero-length run at {from}");
            assert!(
                u32::from(from) >= prev_end,
                "{name}: overlap or unsorted run at {from} (prev_end={prev_end})"
            );
            prev_end = u32::from(from) + u32::from(len);
        }
    }

    fn assert_covers_range(runs: &[(u16, u16, u16)], total: u32, skipped: &[u32], name: &str) {
        assert_sorted_non_overlapping(runs, name);
        for id in 0..total {
            if skipped.contains(&id) {
                assert_eq!(lookup_run(runs, id as i32), None, "{name}: expected skip at {id}");
            } else {
                assert!(
                    lookup_run(runs, id as i32).is_some(),
                    "{name}: missing mapping for {id}"
                );
            }
        }
    }

    #[test]
    fn all_tables_are_well_formed_and_cover_26_3_ranges() {
        assert_covers_range(BLOCK_STATE_UP, OLD_STATES, &[], "BLOCK_STATE_UP");
        assert_sorted_non_overlapping(BLOCK_STATE_DOWN, "BLOCK_STATE_DOWN");
        assert_covers_range(BLOCK_UP, 1286, &[], "BLOCK_UP");
        assert_sorted_non_overlapping(BLOCK_DOWN, "BLOCK_DOWN");
        assert_covers_range(ITEM_UP, 1658, &[], "ITEM_UP");
        assert_sorted_non_overlapping(ITEM_DOWN, "ITEM_DOWN");
        assert_covers_range(ENTITY_TYPE_UP, 161, &[], "ENTITY_TYPE_UP");
        assert_sorted_non_overlapping(ENTITY_TYPE_DOWN, "ENTITY_TYPE_DOWN");
        assert_covers_range(PARTICLE_TYPE_UP, 128, &[64], "PARTICLE_TYPE_UP");
        assert_sorted_non_overlapping(PARTICLE_TYPE_DOWN, "PARTICLE_TYPE_DOWN");
        // Sound 1119 in 26.3 has no entry in upstream Horizon 050b304's SOUND_EVENT_UP table.
        assert_covers_range(SOUND_EVENT_UP, 1991, &[1119], "SOUND_EVENT_UP");
        assert_sorted_non_overlapping(SOUND_EVENT_DOWN, "SOUND_EVENT_DOWN");
        assert_covers_range(DATA_COMPONENT_TYPE_UP, 122, &[], "DATA_COMPONENT_TYPE_UP");
        assert_covers_range(DATA_COMPONENT_TYPE_DOWN, 123, &[45], "DATA_COMPONENT_TYPE_DOWN");
        assert_covers_range(COMMAND_ARGUMENT_TYPE_UP, 62, &[], "COMMAND_ARGUMENT_TYPE_UP");
        assert_sorted_non_overlapping(COMMAND_ARGUMENT_TYPE_DOWN, "COMMAND_ARGUMENT_TYPE_DOWN");
        assert_covers_range(MENU_UP, 25, &[], "MENU_UP");
        assert_covers_range(MENU_DOWN, 26, &[8], "MENU_DOWN");
        assert_covers_range(MOB_EFFECT_UP, 40, &[], "MOB_EFFECT_UP");
        assert_covers_range(MOB_EFFECT_DOWN, 40, &[], "MOB_EFFECT_DOWN");
        assert_covers_range(FLUID_UP, 5, &[1, 3], "FLUID_UP");
        assert_covers_range(FLUID_DOWN, 3, &[], "FLUID_DOWN");
    }

    #[test]
    fn maps_verified_26_4_1_anchors() {
        assert_eq!(block_state_up(0), 0);
        assert_eq!(block_state_up(8633), 9045); // jukebox has_record=true
        assert_eq!(block_state_down(9045), Some(8633));
        assert_eq!(block_state_up(40_000), 40_000); // modded passthrough
        assert_eq!(block_state_down(40_000), None);

        assert_eq!(entity_type_up(5), 5); // armor_stand
        assert_eq!(entity_type_up(86), 88); // minecart
        assert_eq!(entity_type_up(90), 92); // oak_boat

        assert_eq!(data_component_up(44), 44);
        assert_eq!(data_component_up(45), 46);
        assert_eq!(data_component_down(44), 44);
        assert_eq!(data_component_down(46), 45);

        assert_eq!(menu_up(7), 7);
        assert_eq!(menu_up(8), 9);

        assert_eq!(fluid_up(0), 0);
        assert_eq!(fluid_up(1), 1);
        assert_eq!(fluid_up(2), 1);
        assert_eq!(fluid_up(3), 2);
        assert_eq!(fluid_up(4), 2);

        assert_eq!(particle_type_up(64), 69); // item_snowball -> poof
        assert_eq!(command_argument_type_up(5), 62); // brigadier:string
        assert_eq!(remap_static_up("custom_stat", 12), 12);
    }
}
