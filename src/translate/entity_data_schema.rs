//! Vanilla `26.3` (`777`) and `26.4.1` (`779`) `SynchedEntityData` serializer schemas,
//! indexed by canonical `26.3` (`777`) `minecraft:entity_type` ID (`0..=160`).
//!
//! Used by [`super::entity_data`] to validate translated `(index_777, ser_777)` entries
//! before forwarding `SET_ENTITY_DATA`, preventing client disconnects on mod-injected
//! Mixin data slots, post-1.21.1 `minecraft:*` backport entities, or unmapped protocol deltas.

use crate::target::TargetKind;
use crate::vanilla_map::canonical_vanilla_entity_767_to_777;
use crate::vanilla_registries::canonical_entity_name_to_777;

include!("entity_data_schema_generated.rs");

/// Return the expected target serializer schema (`index -> ser_777`) for a canonical `777`
/// (`26.3`) `minecraft:entity_type` ID (`0..=160`), accounting for Horizon `26.4.1` (`779`)
/// schema differences where applicable.
#[inline]
pub(crate) fn schema_for_entity_777(entity_777: i32, target: TargetKind) -> Option<&'static [i32]> {
    if target.is_horizon_779() {
        if let Some(override_schema) = schema_779_override(entity_777) {
            return Some(override_schema);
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
