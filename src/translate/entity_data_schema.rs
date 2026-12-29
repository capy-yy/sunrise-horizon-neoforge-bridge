//! Vanilla `26.3` (`777`) and `26.4.1` (`779`) `SynchedEntityData` serializer schemas,
//! indexed by canonical `1.21.1` (`767`) `minecraft:entity_type` ID (`0..=129`).
//!
//! Used by [`super::entity_data`] to validate translated `(index_777, ser_777)` entries
//! before forwarding `SET_ENTITY_DATA`, preventing client disconnects on mod-injected
//! Mixin data slots or unmapped protocol deltas.

use crate::target::TargetKind;

/// Canonical `767` entity IDs whose `779` (`26.4.1`) schema differs from `777` (`26.3`)
/// due to `Zombie::DATA_FROSTBITE_CONVERSION_ID` (`BOOLEAN = 8`) inserted at index 19.
const ZOMBIE_779: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8, 8];
const ZOMBIE_VILLAGER_779: &[i32] = &[
    0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8, 8, 8, 18, 8,
];

const BASE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1];
const MOB: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0];
const MOB_BYTE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 0];
const MOB_INT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 1];
const MOB_BOOL: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8];
const MOB_BOOL_INT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1];
const SPELLCASTER: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 0];
const AGEABLE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8];
const AGEABLE_BYTE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0];
const AGEABLE_INT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1];
const AGEABLE_BOOL: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8];
const AGEABLE_BOOL2: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8, 8];
const CHESTED_HORSE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 8];
const LLAMA: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 8, 1, 1];
const ZOMBIE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8];
const BOAT: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 8, 8, 1];
const MINECART: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 15, 1];
const ITEM_PROJECTILE: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 7];
const ITEM_FRAME: &[i32] = &[0, 1, 6, 8, 8, 8, 20, 1, 12, 7, 1];

/// Expected `777` (`26.3`) serializer IDs per slot index, indexed by canonical `767` entity ID.
const SCHEMA_777_BY_ENTITY_767: [&[i32]; 130] = [
    // 0: minecraft:allay
    AGEABLE,
    // 1: minecraft:area_effect_cloud
    &[0, 1, 6, 8, 8, 8, 20, 1, 3, 8, 16],
    // 2: minecraft:armadillo
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 36],
    // 3: minecraft:armor_stand
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 9, 9, 9, 9, 9, 9],
    // 4: minecraft:arrow
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 0, 8, 1],
    // 5: minecraft:axolotl
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 8, 8],
    // 6: minecraft:bat
    MOB_BYTE,
    // 7: minecraft:bee
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 2],
    // 8: minecraft:blaze
    MOB_BYTE,
    // 9: minecraft:block_display
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 1, 39, 39, 40, 40, 0, 1, 3, 3, 3, 3, 3, 1, 14],
    // 10: minecraft:boat
    BOAT,
    // 11: minecraft:bogged
    MOB_BOOL,
    // 12: minecraft:breeze
    MOB,
    // 13: minecraft:breeze_wind_charge
    BASE,
    // 14: minecraft:camel
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 8, 2],
    // 15: minecraft:cat
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 21, 8, 8, 1, 22],
    // 16: minecraft:cave_spider
    MOB_BYTE,
    // 17: minecraft:chest_boat
    BOAT,
    // 18: minecraft:chest_minecart
    MINECART,
    // 19: minecraft:chicken
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 30, 31],
    // 20: minecraft:cod
    MOB_BOOL,
    // 21: minecraft:command_block_minecart
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 15, 1, 4, 5],
    // 22: minecraft:cow
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 23, 24],
    // 23: minecraft:creeper
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 1, 8, 8],
    // 24: minecraft:dolphin
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8, 1],
    // 25: minecraft:donkey
    CHESTED_HORSE,
    // 26: minecraft:dragon_fireball
    BASE,
    // 27: minecraft:drowned
    ZOMBIE,
    // 28: minecraft:egg
    ITEM_PROJECTILE,
    // 29: minecraft:elder_guardian
    MOB_BOOL_INT,
    // 30: minecraft:end_crystal
    &[0, 1, 6, 8, 8, 8, 20, 1, 11, 8],
    // 31: minecraft:ender_dragon
    MOB_INT,
    // 32: minecraft:ender_pearl
    ITEM_PROJECTILE,
    // 33: minecraft:enderman
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 15, 8, 8],
    // 34: minecraft:endermite
    MOB,
    // 35: minecraft:evoker
    SPELLCASTER,
    // 36: minecraft:evoker_fangs
    BASE,
    // 37: minecraft:experience_bottle
    ITEM_PROJECTILE,
    // 38: minecraft:experience_orb
    &[0, 1, 6, 8, 8, 8, 20, 1, 1],
    // 39: minecraft:eye_of_ender
    ITEM_PROJECTILE,
    // 40: minecraft:falling_block
    &[0, 1, 6, 8, 8, 8, 20, 1, 10],
    // 41: minecraft:firework_rocket
    &[0, 1, 6, 8, 8, 8, 20, 1, 7, 19, 8],
    // 42: minecraft:fox
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 0, 13, 13],
    // 43: minecraft:frog
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 27, 19],
    // 44: minecraft:furnace_minecart
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 3, 15, 1, 8],
    // 45: minecraft:ghast
    MOB_BOOL,
    // 46: minecraft:giant
    MOB,
    // 47: minecraft:glow_item_frame
    ITEM_FRAME,
    // 48: minecraft:glow_squid
    AGEABLE_INT,
    // 49: minecraft:goat
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 8, 8, 8],
    // 50: minecraft:guardian
    MOB_BOOL_INT,
    // 51: minecraft:hoglin
    AGEABLE_BOOL,
    // 52: minecraft:hopper_minecart
    MINECART,
    // 53: minecraft:horse
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 1],
    // 54: minecraft:husk
    ZOMBIE,
    // 55: minecraft:illusioner
    SPELLCASTER,
    // 56: minecraft:interaction
    &[0, 1, 6, 8, 8, 8, 20, 1, 3, 3, 8],
    // 57: minecraft:iron_golem
    MOB_BYTE,
    // 58: minecraft:item
    ITEM_PROJECTILE,
    // 59: minecraft:item_display
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 1, 39, 39, 40, 40, 0, 1, 3, 3, 3, 3, 3, 1, 7, 0],
    // 60: minecraft:item_frame
    ITEM_FRAME,
    // 61: minecraft:ominous_item_spawner
    ITEM_PROJECTILE,
    // 62: minecraft:fireball
    ITEM_PROJECTILE,
    // 63: minecraft:leash_knot
    BASE,
    // 64: minecraft:lightning_bolt
    BASE,
    // 65: minecraft:llama
    LLAMA,
    // 66: minecraft:llama_spit
    BASE,
    // 67: minecraft:magma_cube
    AGEABLE_INT,
    // 68: minecraft:marker
    BASE,
    // 69: minecraft:minecart
    MINECART,
    // 70: minecraft:mooshroom
    AGEABLE_INT,
    // 71: minecraft:mule
    CHESTED_HORSE,
    // 72: minecraft:ocelot
    AGEABLE_BOOL,
    // 73: minecraft:painting
    &[0, 1, 6, 8, 8, 8, 20, 1, 12, 34],
    // 74: minecraft:panda
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 1, 1, 0, 0, 0],
    // 75: minecraft:parrot
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 1],
    // 76: minecraft:phantom
    MOB_INT,
    // 77: minecraft:pig
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 28, 29],
    // 78: minecraft:piglin
    AGEABLE_BOOL2,
    // 79: minecraft:piglin_brute
    MOB_BOOL,
    // 80: minecraft:pillager
    AGEABLE,
    // 81: minecraft:polar_bear
    AGEABLE_BOOL,
    // 82: minecraft:potion
    ITEM_PROJECTILE,
    // 83: minecraft:pufferfish
    MOB_BOOL_INT,
    // 84: minecraft:rabbit
    AGEABLE_INT,
    // 85: minecraft:ravager
    MOB_BOOL,
    // 86: minecraft:salmon
    MOB_BOOL_INT,
    // 87: minecraft:sheep
    AGEABLE_BYTE,
    // 88: minecraft:shulker
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 12, 0, 0],
    // 89: minecraft:shulker_bullet
    BASE,
    // 90: minecraft:silverfish
    MOB,
    // 91: minecraft:skeleton
    MOB_BOOL,
    // 92: minecraft:skeleton_horse
    AGEABLE_BYTE,
    // 93: minecraft:slime
    AGEABLE_INT,
    // 94: minecraft:small_fireball
    ITEM_PROJECTILE,
    // 95: minecraft:sniffer
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 35, 1],
    // 96: minecraft:snow_golem
    MOB_BYTE,
    // 97: minecraft:snowball
    ITEM_PROJECTILE,
    // 98: minecraft:spawner_minecart
    MINECART,
    // 99: minecraft:spectral_arrow
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 0, 8],
    // 100: minecraft:spider
    MOB_BYTE,
    // 101: minecraft:squid
    AGEABLE,
    // 102: minecraft:stray
    MOB,
    // 103: minecraft:strider
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 8],
    // 104: minecraft:tadpole
    AGEABLE,
    // 105: minecraft:text_display
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 1, 1, 39, 39, 40, 40, 0, 1, 3, 3, 3, 3, 3, 1, 5, 1, 1, 0, 0],
    // 106: minecraft:tnt
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 14],
    // 107: minecraft:tnt_minecart
    MINECART,
    // 108: minecraft:trader_llama
    LLAMA,
    // 109: minecraft:trident
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 0, 8, 0, 8],
    // 110: minecraft:tropical_fish
    MOB_BOOL_INT,
    // 111: minecraft:turtle
    AGEABLE_BOOL2,
    // 112: minecraft:vex
    MOB_BYTE,
    // 113: minecraft:villager
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 1, 18, 8],
    // 114: minecraft:vindicator
    MOB_BOOL,
    // 115: minecraft:wandering_trader
    AGEABLE_INT,
    // 116: minecraft:warden
    MOB_INT,
    // 117: minecraft:wind_charge
    BASE,
    // 118: minecraft:witch
    AGEABLE,
    // 119: minecraft:wither
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 1, 1, 1, 1],
    // 120: minecraft:wither_skeleton
    MOB,
    // 121: minecraft:wither_skull
    &[0, 1, 6, 8, 8, 8, 20, 1, 8],
    // 122: minecraft:wolf
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 8, 0, 13, 8, 1, 2, 25, 26],
    // 123: minecraft:zoglin
    MOB_BOOL,
    // 124: minecraft:zombie
    ZOMBIE,
    // 125: minecraft:zombie_horse
    AGEABLE_BYTE,
    // 126: minecraft:zombie_villager
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 0, 8, 1, 8, 8, 18, 8],
    // 127: minecraft:zombified_piglin
    ZOMBIE,
    // 128: minecraft:player
    &[0, 1, 6, 8, 8, 8, 20, 1, 0, 3, 17, 8, 1, 1, 11, 42, 0, 3, 1, 19, 19],
    // 129: minecraft:fishing_bobber
    &[0, 1, 6, 8, 8, 8, 20, 1, 1, 8],
];

/// Return the expected target serializer slice for a canonical vanilla `767` entity ID.
pub(crate) fn schema_for_canonical_entity_767(
    canonical_entity_767: i32,
    target: TargetKind,
) -> Option<&'static [i32]> {
    if target.is_horizon_779() {
        match canonical_entity_767 {
            // drowned, husk, zombie, zombified_piglin
            27 | 54 | 124 | 127 => return Some(ZOMBIE_779),
            // zombie_villager
            126 => return Some(ZOMBIE_VILLAGER_779),
            _ => {}
        }
    }
    let idx = usize::try_from(canonical_entity_767).ok()?;
    SCHEMA_777_BY_ENTITY_767.get(idx).copied()
}
