//! Vanilla `26.3` (`777`) and `26.4.1` (`779`) `SynchedEntityData` serializer schemas,
//! indexed by canonical `26.3` (`777`) `minecraft:entity_type` ID (`0..=160`).
//!
//! Used by [`super::entity_data`] to validate translated `(index_777, ser_777)` entries
//! before forwarding `SET_ENTITY_DATA`, preventing client disconnects on mod-injected
//! Mixin data slots, post-1.21.1 `minecraft:*` backport entities, or unmapped protocol deltas.

use crate::target::TargetKind;
use crate::vanilla_map::canonical_vanilla_entity_767_to_777;
use crate::vanilla_registries::canonical_entity_name_to_777;

/// Canonical `777` entity IDs whose `779` (`26.4.1`) schema differs from `777` (`26.3`)
/// due to `Zombie::DATA_FROSTBITE_CONVERSION_ID` (`BOOLEAN = 8`) inserted at index 19.
const ZOMBIE_779: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8, 8];
const ZOMBIE_VILLAGER_779: &[i32] = &[
    0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8, 8, 8, 18, 8,
];

const BASE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1];
const BOAT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 8, 8, 1];
const ITEM_PROJECTILE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 7];
const MINECART: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 15, 1];
const MOB: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0];
const MOB_BYTE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 0];
const MOB_INT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 1];
const MOB_BOOL: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8];
const SPELLCASTER: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 0];
const MOB_BOOL_INT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1];
const AGEABLE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8];
const AGEABLE_BYTE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0];
const AGEABLE_INT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1];
const AGEABLE_BOOL: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8];
const AGEABLE_BOOL2: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8, 8];
const CHESTED_HORSE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 8];
const CAMEL: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 8, 2];
const LLAMA: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 8, 1, 1];
const ZOMBIE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8];
const ITEM_FRAME: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 12, 7, 1];

/// Expected `777` (`26.3`) serializer IDs per slot index, indexed by canonical `777` entity ID.
const SCHEMA_777_BY_ENTITY_777: [&[i32]; 161] = [
    // 0: minecraft:acacia_boat
    BOAT,
    // 1: minecraft:acacia_chest_boat
    BOAT,
    // 2: minecraft:allay
    AGEABLE,
    // 3: minecraft:area_effect_cloud
    &[0, 1, 6, 8, 8, 8, 20, 1, 3, 8, 16],
    // 4: minecraft:armadillo
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 36],
    // 5: minecraft:armor_stand
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 9, 9, 9, 9, 9, 9],
    // 6: minecraft:arrow
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 0, 8, 1],
    // 7: minecraft:axolotl
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 8, 8],
    // 8: minecraft:bamboo_chest_raft
    BOAT,
    // 9: minecraft:bamboo_raft
    BOAT,
    // 10: minecraft:bat
    MOB_BYTE,
    // 11: minecraft:bee
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 2],
    // 12: minecraft:birch_boat
    BOAT,
    // 13: minecraft:birch_chest_boat
    BOAT,
    // 14: minecraft:blaze
    MOB_BYTE,
    // 15: minecraft:block_display
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 1, 39, 39, 40, 40, 0, 1, 3, 3, 3, 3, 3, 1, 14],
    // 16: minecraft:bogged
    MOB_BOOL,
    // 17: minecraft:breeze
    MOB,
    // 18: minecraft:breeze_wind_charge
    BASE,
    // 19: minecraft:camel
    CAMEL,
    // 20: minecraft:camel_husk
    CAMEL,
    // 21: minecraft:cat
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 21, 8, 8, 1, 22],
    // 22: minecraft:cave_spider
    MOB_BYTE,
    // 23: minecraft:cherry_boat
    BOAT,
    // 24: minecraft:cherry_chest_boat
    BOAT,
    // 25: minecraft:chest_minecart
    MINECART,
    // 26: minecraft:chicken
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 30, 31],
    // 27: minecraft:cod
    MOB_BOOL,
    // 28: minecraft:copper_golem
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 38, 37],
    // 29: minecraft:command_block_minecart
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 15, 1, 4, 5],
    // 30: minecraft:cow
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 23, 24],
    // 31: minecraft:creaking
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8, 11],
    // 32: minecraft:creeper
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 1, 8, 8],
    // 33: minecraft:cushion
    &[0, 1, 6, 8, 8, 8, 20, 1, 43],
    // 34: minecraft:dark_oak_boat
    BOAT,
    // 35: minecraft:dark_oak_chest_boat
    BOAT,
    // 36: minecraft:dolphin
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8, 1],
    // 37: minecraft:donkey
    CHESTED_HORSE,
    // 38: minecraft:dragon_fireball
    BASE,
    // 39: minecraft:drowned
    ZOMBIE,
    // 40: minecraft:egg
    ITEM_PROJECTILE,
    // 41: minecraft:elder_guardian
    MOB_BOOL_INT,
    // 42: minecraft:enderman
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 15, 8, 8],
    // 43: minecraft:endermite
    MOB,
    // 44: minecraft:ender_dragon
    MOB_INT,
    // 45: minecraft:ender_pearl
    ITEM_PROJECTILE,
    // 46: minecraft:end_crystal
    &[0, 1, 6, 8, 8, 8, 20, 1, 11, 8],
    // 47: minecraft:evoker
    SPELLCASTER,
    // 48: minecraft:evoker_fangs
    BASE,
    // 49: minecraft:experience_bottle
    ITEM_PROJECTILE,
    // 50: minecraft:experience_orb
    &[0, 1, 6, 8, 8, 8, 20, 1, 1],
    // 51: minecraft:eye_of_ender
    ITEM_PROJECTILE,
    // 52: minecraft:falling_block
    &[0, 1, 6, 8, 8, 8, 20, 1, 10],
    // 53: minecraft:fireball
    ITEM_PROJECTILE,
    // 54: minecraft:firework_rocket
    &[0, 1, 6, 8, 8, 8, 20, 1, 7, 19, 8],
    // 55: minecraft:fox
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 0, 13, 13],
    // 56: minecraft:frog
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 27, 19],
    // 57: minecraft:furnace_minecart
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 15, 1, 8],
    // 58: minecraft:ghast
    MOB_BOOL,
    // 59: minecraft:happy_ghast
    AGEABLE_BOOL2,
    // 60: minecraft:giant
    MOB,
    // 61: minecraft:glow_item_frame
    ITEM_FRAME,
    // 62: minecraft:glow_squid
    AGEABLE_INT,
    // 63: minecraft:goat
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8, 8, 8],
    // 64: minecraft:guardian
    MOB_BOOL_INT,
    // 65: minecraft:hoglin
    AGEABLE_BOOL,
    // 66: minecraft:hopper_minecart
    MINECART,
    // 67: minecraft:horse
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 1],
    // 68: minecraft:husk
    ZOMBIE,
    // 69: minecraft:illusioner
    SPELLCASTER,
    // 70: minecraft:interaction
    &[0, 1, 6, 8, 8, 8, 20, 1, 3, 3, 8],
    // 71: minecraft:iron_golem
    MOB_BYTE,
    // 72: minecraft:item
    ITEM_PROJECTILE,
    // 73: minecraft:item_display
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 1, 39, 39, 40, 40, 0, 1, 3, 3, 3, 3, 3, 1, 7, 0],
    // 74: minecraft:item_frame
    ITEM_FRAME,
    // 75: minecraft:jungle_boat
    BOAT,
    // 76: minecraft:jungle_chest_boat
    BOAT,
    // 77: minecraft:leash_knot
    BASE,
    // 78: minecraft:lightning_bolt
    BASE,
    // 79: minecraft:llama
    LLAMA,
    // 80: minecraft:llama_spit
    BASE,
    // 81: minecraft:magma_cube
    AGEABLE_INT,
    // 82: minecraft:mangrove_boat
    BOAT,
    // 83: minecraft:mangrove_chest_boat
    BOAT,
    // 84: minecraft:mannequin
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 42, 0, 41, 8, 6],
    // 85: minecraft:marker
    BASE,
    // 86: minecraft:minecart
    MINECART,
    // 87: minecraft:mooshroom
    AGEABLE_INT,
    // 88: minecraft:mule
    CHESTED_HORSE,
    // 89: minecraft:nautilus
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 8],
    // 90: minecraft:oak_boat
    BOAT,
    // 91: minecraft:oak_chest_boat
    BOAT,
    // 92: minecraft:ocelot
    AGEABLE_BOOL,
    // 93: minecraft:ominous_item_spawner
    ITEM_PROJECTILE,
    // 94: minecraft:painting
    &[0, 1, 6, 8, 8, 8, 20, 1, 12, 34],
    // 95: minecraft:pale_oak_boat
    BOAT,
    // 96: minecraft:pale_oak_chest_boat
    BOAT,
    // 97: minecraft:panda
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 1, 1, 0, 0, 0],
    // 98: minecraft:parched
    MOB,
    // 99: minecraft:parrot
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 1],
    // 100: minecraft:phantom
    MOB_INT,
    // 101: minecraft:pig
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 28, 29],
    // 102: minecraft:piglin
    AGEABLE_BOOL2,
    // 103: minecraft:piglin_brute
    MOB_BOOL,
    // 104: minecraft:pillager
    AGEABLE,
    // 105: minecraft:polar_bear
    AGEABLE_BOOL,
    // 106: minecraft:poplar_boat
    BOAT,
    // 107: minecraft:poplar_chest_boat
    BOAT,
    // 108: minecraft:splash_potion
    ITEM_PROJECTILE,
    // 109: minecraft:lingering_potion
    ITEM_PROJECTILE,
    // 110: minecraft:pufferfish
    MOB_BOOL_INT,
    // 111: minecraft:rabbit
    AGEABLE_INT,
    // 112: minecraft:ravager
    MOB_BOOL,
    // 113: minecraft:salmon
    MOB_BOOL_INT,
    // 114: minecraft:sheep
    AGEABLE_BYTE,
    // 115: minecraft:shulker
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 12, 0, 0],
    // 116: minecraft:shulker_bullet
    BASE,
    // 117: minecraft:silverfish
    MOB,
    // 118: minecraft:skeleton
    MOB_BOOL,
    // 119: minecraft:skeleton_horse
    AGEABLE_BYTE,
    // 120: minecraft:slime
    AGEABLE_INT,
    // 121: minecraft:small_fireball
    ITEM_PROJECTILE,
    // 122: minecraft:sniffer
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 35, 1],
    // 123: minecraft:snowball
    ITEM_PROJECTILE,
    // 124: minecraft:snow_golem
    MOB_BYTE,
    // 125: minecraft:spawner_minecart
    MINECART,
    // 126: minecraft:spectral_arrow
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 0, 8],
    // 127: minecraft:spider
    MOB_BYTE,
    // 128: minecraft:spruce_boat
    BOAT,
    // 129: minecraft:spruce_chest_boat
    BOAT,
    // 130: minecraft:squid
    AGEABLE,
    // 131: minecraft:stray
    MOB,
    // 132: minecraft:strider
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 8],
    // 133: minecraft:sulfur_cube
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 1, 8],
    // 134: minecraft:tadpole
    AGEABLE,
    // 135: minecraft:text_display
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 1, 39, 39, 40, 40, 0, 1, 3, 3, 3, 3, 3, 1, 5, 1, 1, 0, 0],
    // 136: minecraft:tnt
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 14],
    // 137: minecraft:tnt_minecart
    MINECART,
    // 138: minecraft:trader_llama
    LLAMA,
    // 139: minecraft:trident
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 0, 8, 0, 8],
    // 140: minecraft:tropical_fish
    MOB_BOOL_INT,
    // 141: minecraft:turtle
    AGEABLE_BOOL2,
    // 142: minecraft:vex
    MOB_BYTE,
    // 143: minecraft:villager
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 18, 8],
    // 144: minecraft:vindicator
    MOB_BOOL,
    // 145: minecraft:wandering_trader
    AGEABLE_INT,
    // 146: minecraft:warden
    MOB_INT,
    // 147: minecraft:wind_charge
    BASE,
    // 148: minecraft:witch
    AGEABLE,
    // 149: minecraft:wither
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 1, 1, 1, 1],
    // 150: minecraft:wither_skeleton
    MOB,
    // 151: minecraft:wither_skull
    &[0, 1, 6, 8, 8, 8, 20, 1, 8],
    // 152: minecraft:wolf
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 8, 1, 2, 25, 26],
    // 153: minecraft:zoglin
    MOB_BOOL,
    // 154: minecraft:zombie
    ZOMBIE,
    // 155: minecraft:zombie_horse
    AGEABLE_BYTE,
    // 156: minecraft:zombie_nautilus
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 8, 32],
    // 157: minecraft:zombie_villager
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8, 8, 18, 8],
    // 158: minecraft:zombified_piglin
    ZOMBIE,
    // 159: minecraft:player
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 42, 0, 3, 1, 19, 19],
    // 160: minecraft:fishing_bobber
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 8],

];

/// Return the expected target serializer schema (`index -> ser_777`) for a canonical `777`
/// (`26.3`) `minecraft:entity_type` ID (`0..=160`), accounting for Horizon `26.4.1` (`779`)
/// schema differences where applicable.
#[inline]
pub(crate) fn schema_for_entity_777(entity_777: i32, target: TargetKind) -> Option<&'static [i32]> {
    if target.is_horizon_779() {
        match entity_777 {
            // drowned (39), husk (68), zombie (154), zombified_piglin (158)
            39 | 68 | 154 | 158 => return Some(ZOMBIE_779),
            // zombie_villager (157)
            157 => return Some(ZOMBIE_VILLAGER_779),
            _ => {}
        }
    }
    let idx = usize::try_from(entity_777).ok()?;
    SCHEMA_777_BY_ENTITY_777.get(idx).copied()
}

/// Return the expected target serializer schema for a vanilla `minecraft:*` entity name
/// (including post-1.21.1 entities such as `minecraft:happy_ghast`, `minecraft:creaking`,
/// `minecraft:nautilus`, `minecraft:copper_golem`, `minecraft:pale_oak_boat`, etc.).
#[inline]
pub(crate) fn schema_for_entity_name(name: &str, target: TargetKind) -> Option<&'static [i32]> {
    let entity_777 = canonical_entity_name_to_777(name)?;
    schema_for_entity_777(entity_777, target)
}

/// Return the expected target serializer schema (`index -> ser_777`) for a canonical `767`
/// (`1.21.1`) `minecraft:entity_type` ID (`0..=129`).
#[inline]
pub(crate) fn schema_for_canonical_entity_767(
    canonical_767: i32,
    target: TargetKind,
) -> Option<&'static [i32]> {
    let entity_777 = canonical_vanilla_entity_767_to_777(canonical_767)?;
    schema_for_entity_777(entity_777, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_161_entities_have_valid_base_schema() {
        for id in 0..161 {
            let schema = schema_for_entity_777(id, TargetKind::Sunrise777)
                .unwrap_or_else(|| panic!("missing 777 schema for id {id}"));
            assert!(schema.len() >= BASE.len());
            assert_eq!(&schema[..BASE.len()], BASE);
        }
    }

    #[test]
    fn all_130_vanilla_767_entities_resolve_to_schema() {
        for id in 0..130 {
            let schema = schema_for_canonical_entity_767(id, TargetKind::Sunrise777)
                .unwrap_or_else(|| panic!("missing schema for 767 entity {id}"));
            assert!(schema.len() >= BASE.len());
            assert_eq!(&schema[..BASE.len()], BASE);
        }
    }

    #[test]
    fn post_1_21_1_minecraft_entities_resolve_by_name() {
        for name in [
            "minecraft:happy_ghast",
            "minecraft:creaking",
            "minecraft:nautilus",
            "minecraft:zombie_nautilus",
            "minecraft:copper_golem",
            "minecraft:camel_husk",
            "minecraft:parched",
            "minecraft:pale_oak_boat",
        ] {
            let schema = schema_for_entity_name(name, TargetKind::Sunrise777)
                .unwrap_or_else(|| panic!("missing schema for {name}"));
            assert!(schema.len() >= BASE.len());
        }
    }
}
