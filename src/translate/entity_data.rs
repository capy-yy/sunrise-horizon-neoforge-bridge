//! Entity metadata (`SET_ENTITY_DATA`) and equipment (`SET_EQUIPMENT`) translators (`767 -> 777`).
//!
//! Serializer IDs (`0..=30` in 1.21.1 / `767` -> `0..=43` in 26.3 / `777`) and entity class
//! accessor indices were cross-verified against `server-1.21.1.jar` (`ajy`, `bsr`, `btn`, `btp`,
//! `bsl`, `cmx`, `bua`, `chv$a`, `cgn$a`, `cfi`, `cgi`, `cfp`, `cjd`, `cml`, and all 92 classes
//! calling `SynchedEntityData.defineId`) and Sunrise `26.3` (`sunrise-protocol/src/entity_data.rs`
//! and `classes_generated.rs`).

use crate::api::{
    BridgeRegistry, EntityMetadataAction, EntityMetadataContext, EntityMetadataEntry777,
    SessionInfo,
};
use crate::diag;
use crate::remap::RemapTable;
use crate::target::TargetKind;
use crate::translate::{entity_data_schema, item, particle, text};
use crate::vanilla_registries::{is_ageable_mob_767, ENTITY_767_PLAYER};
use crate::wire::{read_nbt_value, NbtValue, Reader, WireError, WireResult, Writer};

/// `ClientboundSetEntityDataPacket` ID in protocol `767` (`1.21.1`).
#[allow(dead_code)]
pub const SET_ENTITY_DATA_767: i32 = 0x58;
/// `ClientboundSetEntityDataPacket` ID in protocol `777` (`26.3`).
#[allow(dead_code)]
pub const SET_ENTITY_DATA_777: i32 = 101;
/// `ClientboundSetEquipmentPacket` ID in protocol `767` (`1.21.1`).
#[allow(dead_code)]
pub const SET_EQUIPMENT_767: i32 = 0x5B;
/// `ClientboundSetEquipmentPacket` ID in protocol `777` (`26.3`).
#[allow(dead_code)]
pub const SET_EQUIPMENT_777: i32 = 104;

/// Sentinel terminating `SynchedEntityData` entry lists.
const END_OF_DATA: u8 = 0xFF;
/// Continuation bit on `SetEquipment` slot bytes.
const EQUIPMENT_MORE_BIT: u8 = 0x80;

/// Entity type IDs in protocol `767` (`1.21.1`) requiring metadata index/format adjustments.
mod entity_767 {
    pub const ARROW: i32 = 4;
    pub const BEE: i32 = 7;
    pub const BOAT: i32 = 10;
    pub const CHEST_BOAT: i32 = 17;
    pub const CHEST_MINECART: i32 = 18;
    pub const COMMAND_BLOCK_MINECART: i32 = 21;
    pub const DOLPHIN: i32 = 24;
    pub const FURNACE_MINECART: i32 = 44;
    pub const GLOW_ITEM_FRAME: i32 = 47;
    pub const GLOW_SQUID: i32 = 48;
    pub const HOPPER_MINECART: i32 = 52;
    pub const ITEM_FRAME: i32 = 60;
    pub const MAGMA_CUBE: i32 = 67;
    pub const MINECART: i32 = 69;
    pub const MOOSHROOM: i32 = 70;
    pub const PAINTING: i32 = 73;
    pub const PIG: i32 = 77;
    pub const SLIME: i32 = 93;
    pub const SPAWNER_MINECART: i32 = 98;
    pub const STRIDER: i32 = 103;
    pub const TNT_MINECART: i32 = 107;
    pub const TRIDENT: i32 = 109;
    pub const TURTLE: i32 = 111;
    pub const WOLF: i32 = 122;
    pub const ZOMBIE_VILLAGER: i32 = 126;
}

/// `EntityDataSerializers` IDs in protocol `767` (`1.21.1`, `ajy.class` registration order).
#[allow(dead_code)]
mod ser_767 {
    pub const BYTE: i32 = 0;
    pub const INT: i32 = 1;
    pub const LONG: i32 = 2;
    pub const FLOAT: i32 = 3;
    pub const STRING: i32 = 4;
    pub const COMPONENT: i32 = 5;
    pub const OPTIONAL_COMPONENT: i32 = 6;
    pub const ITEM_STACK: i32 = 7;
    pub const BOOLEAN: i32 = 8;
    pub const ROTATIONS: i32 = 9;
    pub const BLOCK_POS: i32 = 10;
    pub const OPTIONAL_BLOCK_POS: i32 = 11;
    pub const DIRECTION: i32 = 12;
    pub const OPTIONAL_UUID: i32 = 13;
    pub const BLOCK_STATE: i32 = 14;
    pub const OPTIONAL_BLOCK_STATE: i32 = 15;
    pub const COMPOUND_TAG: i32 = 16;
    pub const PARTICLE: i32 = 17;
    pub const PARTICLES: i32 = 18;
    pub const VILLAGER_DATA: i32 = 19;
    pub const OPTIONAL_UNSIGNED_INT: i32 = 20;
    pub const POSE: i32 = 21;
    pub const CAT_VARIANT: i32 = 22;
    pub const WOLF_VARIANT: i32 = 23;
    pub const FROG_VARIANT: i32 = 24;
    pub const OPTIONAL_GLOBAL_POS: i32 = 25;
    pub const PAINTING_VARIANT: i32 = 26;
    pub const SNIFFER_STATE: i32 = 27;
    pub const ARMADILLO_STATE: i32 = 28;
    pub const VECTOR3: i32 = 29;
    pub const QUATERNION: i32 = 30;
}

/// `EntityDataSerializers` IDs in protocol `777` (`26.3`, `sunrise-protocol/src/entity_data.rs`).
#[allow(dead_code)]
mod ser_777 {
    pub const BYTE: i32 = 0;
    pub const INT: i32 = 1;
    pub const LONG: i32 = 2;
    pub const FLOAT: i32 = 3;
    pub const STRING: i32 = 4;
    pub const COMPONENT: i32 = 5;
    pub const OPTIONAL_COMPONENT: i32 = 6;
    pub const ITEM_STACK: i32 = 7;
    pub const BOOLEAN: i32 = 8;
    pub const ROTATIONS: i32 = 9;
    pub const BLOCK_POS: i32 = 10;
    pub const OPTIONAL_BLOCK_POS: i32 = 11;
    pub const DIRECTION: i32 = 12;
    pub const OPTIONAL_LIVING_ENTITY_REFERENCE: i32 = 13;
    pub const BLOCK_STATE: i32 = 14;
    pub const OPTIONAL_BLOCK_STATE: i32 = 15;
    pub const PARTICLE: i32 = 16;
    pub const PARTICLES: i32 = 17;
    pub const VILLAGER_DATA: i32 = 18;
    pub const OPTIONAL_UNSIGNED_INT: i32 = 19;
    pub const POSE: i32 = 20;
    pub const CAT_VARIANT: i32 = 21;
    pub const WOLF_VARIANT: i32 = 25;
    pub const FROG_VARIANT: i32 = 27;
    pub const OPTIONAL_GLOBAL_POS: i32 = 33;
    pub const PAINTING_VARIANT: i32 = 34;
    pub const SNIFFER_STATE: i32 = 35;
    pub const ARMADILLO_STATE: i32 = 36;
    pub const VECTOR3: i32 = 39;
    pub const QUATERNION: i32 = 40;
    pub const HUMANOID_ARM: i32 = 42;
}

/// Map a `767` serializer ID to its `777` counterpart (`None` for dropped `COMPOUND_TAG` or unknown).
const fn map_serializer_767_to_777(ser: i32) -> Option<i32> {
    match ser {
        0..=15 => Some(ser),
        ser_767::COMPOUND_TAG => None,
        ser_767::PARTICLE => Some(ser_777::PARTICLE),
        ser_767::PARTICLES => Some(ser_777::PARTICLES),
        ser_767::VILLAGER_DATA => Some(ser_777::VILLAGER_DATA),
        ser_767::OPTIONAL_UNSIGNED_INT => Some(ser_777::OPTIONAL_UNSIGNED_INT),
        ser_767::POSE => Some(ser_777::POSE),
        ser_767::CAT_VARIANT => Some(ser_777::CAT_VARIANT),
        ser_767::WOLF_VARIANT => Some(ser_777::WOLF_VARIANT),
        ser_767::FROG_VARIANT => Some(ser_777::FROG_VARIANT),
        ser_767::OPTIONAL_GLOBAL_POS => Some(ser_777::OPTIONAL_GLOBAL_POS),
        ser_767::PAINTING_VARIANT => Some(ser_777::PAINTING_VARIANT),
        ser_767::SNIFFER_STATE => Some(ser_777::SNIFFER_STATE),
        ser_767::ARMADILLO_STATE => Some(ser_777::ARMADILLO_STATE),
        ser_767::VECTOR3 => Some(ser_777::VECTOR3),
        ser_767::QUATERNION => Some(ser_777::QUATERNION),
        _ => None,
    }
}

enum EntryAction {
    Standard { index_777: u8 },
    Drop,
    PlayerMainHand,
    PlayerShoulderParrot { index_777: u8 },
    MooshroomType,
    AngerTimeToEndTime { index_777: u8 },
    MinecartDisplayBlock,
}

fn shift_checked(index: u8, delta: i16) -> Option<u8> {
    let shifted = i16::from(index).checked_add(delta)?;
    if (0..i16::from(END_OF_DATA)).contains(&shifted) {
        Some(shifted as u8)
    } else {
        None
    }
}

fn standard_or_drop(index_777: Option<u8>) -> EntryAction {
    match index_777 {
        Some(idx) if idx != END_OF_DATA => EntryAction::Standard { index_777: idx },
        _ => EntryAction::Drop,
    }
}

fn classify_entry(
    entity_type_767: Option<i32>,
    index_767: u8,
    ser_767: i32,
    target: TargetKind,
) -> EntryAction {
    let Some(et) = entity_type_767 else {
        return standard_or_drop(Some(index_767));
    };

    if et == ENTITY_767_PLAYER {
        // 1.21.1 `cmx`: 15=absorption(F), 16=score(I), 17=model(B), 18=main_hand(B),
        // 19=shoulder_left(NBT), 20=shoulder_right(NBT).
        // 26.3 `AvatarC`+`PlayerC`: 15=main_hand(HUMANOID_ARM), 16=model(B),
        // 17=absorption(F), 18=score(I), 19/20=shoulder_parrot(OPT_UINT).
        return match index_767 {
            15 if ser_767 == ser_767::FLOAT => EntryAction::Standard { index_777: 17 },
            16 if ser_767 == ser_767::INT => EntryAction::Standard { index_777: 18 },
            17 if ser_767 == ser_767::BYTE => EntryAction::Standard { index_777: 16 },
            18 if ser_767 == ser_767::BYTE => EntryAction::PlayerMainHand,
            19 if ser_767 == ser_767::COMPOUND_TAG => {
                EntryAction::PlayerShoulderParrot { index_777: 19 }
            }
            20 if ser_767 == ser_767::COMPOUND_TAG => {
                EntryAction::PlayerShoulderParrot { index_777: 20 }
            }
            15..=20 => EntryAction::Drop,
            _ => standard_or_drop(Some(index_767)),
        };
    }

    match et {
        // Post-1.21.1 AgeableMob reclassifications verified directly against `classes_generated.rs`:
        // - dolphin (`cfm`): drops TREASURE_POS(16), shifts >=17 by +1 (17->18, 18->19).
        entity_767::DOLPHIN => {
            if index_767 == 16 {
                EntryAction::Drop
            } else if index_767 >= 17 {
                standard_or_drop(shift_checked(index_767, 1))
            } else {
                standard_or_drop(Some(index_767))
            }
        }
        // - glow_squid (`bte`), slime/magma_cube (`ckm`): shift >=16 by +2 (16->18).
        entity_767::GLOW_SQUID | entity_767::SLIME | entity_767::MAGMA_CUBE => {
            if index_767 >= 16 {
                standard_or_drop(shift_checked(index_767, 2))
            } else {
                standard_or_drop(Some(index_767))
            }
        }
        // Hanging entities gained `HangingEntityC::DATA_DIRECTION` at index 8 in 777.
        entity_767::ITEM_FRAME | entity_767::GLOW_ITEM_FRAME | entity_767::PAINTING => {
            if index_767 >= 8 {
                standard_or_drop(shift_checked(index_767, 1))
            } else {
                standard_or_drop(Some(index_767))
            }
        }
        // AbstractArrow gained `IN_GROUND` at index 10 in 777.
        entity_767::ARROW | entity_767::TRIDENT => {
            if index_767 >= 10 {
                standard_or_drop(shift_checked(index_767, 1))
            } else {
                standard_or_drop(Some(index_767))
            }
        }
        // Boats dropped `DATA_ID_TYPE` (11), shifting paddle/bubble indices 12..=14 down by 1.
        entity_767::BOAT | entity_767::CHEST_BOAT => {
            if index_767 == 11 {
                EntryAction::Drop
            } else if index_767 >= 12 {
                standard_or_drop(shift_checked(index_767, -1))
            } else {
                standard_or_drop(Some(index_767))
            }
        }
        // Minecarts changed index 11 from INT to OPTIONAL_BLOCK_STATE and dropped SHOW_BLOCK (13).
        entity_767::MINECART
        | entity_767::CHEST_MINECART
        | entity_767::COMMAND_BLOCK_MINECART
        | entity_767::FURNACE_MINECART
        | entity_767::HOPPER_MINECART
        | entity_767::SPAWNER_MINECART
        | entity_767::TNT_MINECART => match index_767 {
            11 if ser_767 == ser_767::INT => EntryAction::MinecartDisplayBlock,
            11 | 13 => EntryAction::Drop,
            12 => EntryAction::Standard { index_777: 12 },
            idx if idx >= 14 => standard_or_drop(shift_checked(idx, -1)),
            idx => standard_or_drop(Some(idx)),
        },
        // Pig (`cfv`): dropped DATA_SADDLE_ID(17); DATA_BOOST_TIME stays at 18.
        entity_767::PIG => match index_767 {
            17 => EntryAction::Drop,
            18 => EntryAction::Standard { index_777: 18 },
            idx if idx >= 19 => standard_or_drop(shift_checked(idx, 2)),
            idx => standard_or_drop(Some(idx)),
        },
        // Strider (`ckq`): 17->18, 18->19, dropped DATA_SADDLED(19).
        entity_767::STRIDER => match index_767 {
            17 | 18 => standard_or_drop(shift_checked(index_767, 1)),
            19 => EntryAction::Drop,
            idx => standard_or_drop(Some(idx)),
        },
        // Turtle (`cgf`): dropped HOME_POS(17), TRAVEL_POS(20), GOING_HOME(21), TRAVELLING(22);
        // HAS_EGG(18) and LAYING_EGG(19) stay at 18 and 19.
        entity_767::TURTLE => match index_767 {
            17 | 20..=22 => EntryAction::Drop,
            18 | 19 => EntryAction::Standard {
                index_777: index_767,
            },
            idx => standard_or_drop(Some(idx)),
        },
        // Mooshroom (`cfr`): 17=DATA_TYPE(String) -> 18=DATA_TYPE(Int: 0=red, 1=brown).
        entity_767::MOOSHROOM => match index_767 {
            17 if ser_767 == ser_767::STRING => EntryAction::MooshroomType,
            17 => EntryAction::Drop,
            idx => standard_or_drop(Some(idx)),
        },
        // Bee (`cff`): 17->18(Byte), 18=remaining anger(Int) -> 19=anger end time(Long).
        entity_767::BEE => match index_767 {
            17 => EntryAction::Standard { index_777: 18 },
            18 if ser_767 == ser_767::INT => EntryAction::AngerTimeToEndTime { index_777: 19 },
            18 => EntryAction::Drop,
            idx => standard_or_drop(Some(idx)),
        },
        // Wolf (`cgh`): TamableAnimal 17..=18 -> 18..=19, 19..=20 -> 20..=21,
        // 21=remaining anger(Int) -> 22=anger end time(Long), 22=WOLF_VARIANT -> 23.
        entity_767::WOLF => match index_767 {
            17..=20 | 22 => standard_or_drop(shift_checked(index_767, 1)),
            21 if ser_767 == ser_767::INT => EntryAction::AngerTimeToEndTime { index_777: 22 },
            21 => EntryAction::Drop,
            idx => standard_or_drop(Some(idx)),
        },
        // Horizon 26.4.1 inserted `Zombie.DATA_FROSTBITE_CONVERSION_ID` at index 19,
        // shifting `ZombieVillager`'s own indices 19..=21 up by +1.
        entity_767::ZOMBIE_VILLAGER
            if target.is_horizon_779() && (19..=21).contains(&index_767) =>
        {
            standard_or_drop(shift_checked(index_767, 1))
        }
        // Standard 1.21.1 AgeableMob subclasses: `AGE_LOCKED` inserted at 17 in 777 shifts >=17 by +1.
        _ if is_ageable_mob_767(et) && index_767 >= 17 => {
            standard_or_drop(shift_checked(index_767, 1))
        }
        _ => standard_or_drop(Some(index_767)),
    }
}

fn extract_shoulder_parrot_variant(tag: &NbtValue) -> Option<i32> {
    let NbtValue::Compound(map) = tag else {
        return None;
    };
    let raw = match map.get("Variant")? {
        NbtValue::Byte(v) => i64::from(*v),
        NbtValue::Short(v) => i64::from(*v),
        NbtValue::Int(v) => i64::from(*v),
        NbtValue::Long(v) => *v,
        _ => return None,
    };
    if raw >= 0 && raw < i64::from(i32::MAX) {
        Some(raw as i32)
    } else {
        None
    }
}

fn emit_entry_header(w: &mut Writer, index_777: u8, ser_777: i32) {
    w.u8(index_777);
    w.varint(ser_777);
}

/// Consume an inline `767` `WolfVariant` (`cgi.b`: 3 texture IDs + `HolderSet<Biome>`).
/// Returns `Ok(())` once the reader is aligned right after the inline variant.
fn skip_inline_wolf_variant_767(r: &mut Reader<'_>) -> WireResult<()> {
    let _wild_texture = r.string(32767)?;
    let _tame_texture = r.string(32767)?;
    let _angry_texture = r.string(32767)?;
    let count_plus_one = r.varint()?;
    if count_plus_one < 0 {
        return Err(WireError::LimitExceeded(
            "negative wolf variant biome holder set",
        ));
    }
    if count_plus_one == 0 {
        let _tag_id = r.string(32767)?;
    } else {
        let count = (count_plus_one - 1) as usize;
        if count > r.remaining() {
            return Err(WireError::LimitExceeded(
                "wolf variant biome list exceeds buffer",
            ));
        }
        for _ in 0..count {
            let _biome_id = r.varint()?;
        }
    }
    Ok(())
}

/// Expected `777` serializers for base `Entity` metadata indices `0..=7`.
const ENTITY_BASE_SER_777: [i32; 8] = [
    ser_777::BYTE,               // 0: shared flags
    ser_777::INT,                // 1: air supply
    ser_777::OPTIONAL_COMPONENT, // 2: custom name
    ser_777::BOOLEAN,            // 3: custom name visible
    ser_777::BOOLEAN,            // 4: silent
    ser_777::BOOLEAN,            // 5: no gravity
    ser_777::POSE,               // 6: pose
    ser_777::INT,                // 7: ticks frozen
];

/// Validate a translated `(index_777, ser_777)` entry against the target entity's `777`/`779`
/// schema (keyed by emitted `777` entity ID, canonical `767` ID, or `minecraft:*` resource name).
/// When no target schema is known, clamps fail-closed against base `Entity` (`0..=7`).
/// Logs a deduplicated warning and returns `false` on mismatch or out-of-range index.
#[allow(clippy::too_many_arguments)]
fn validate_entry_777(
    target_entity_777: Option<i32>,
    canonical_entity_767: Option<i32>,
    entity_resource_id: Option<&str>,
    entity_type_767: Option<i32>,
    index_767: u8,
    index_777: u8,
    ser_767: i32,
    ser_777: i32,
    target: TargetKind,
) -> bool {
    let schema = target_entity_777
        .and_then(|id| entity_data_schema::schema_for_entity_777(id, target))
        .or_else(|| {
            canonical_entity_767
                .and_then(|et| entity_data_schema::schema_for_canonical_entity_767(et, target))
        })
        .or_else(|| {
            entity_resource_id
                .and_then(|name| entity_data_schema::schema_for_entity_name(name, target))
        })
        .unwrap_or(&ENTITY_BASE_SER_777);
    match schema.get(usize::from(index_777)) {
        Some(&expected_ser) if expected_ser == ser_777 => true,
        Some(&expected_ser) => {
            let entity_name = entity_resource_id
                .or_else(|| {
                    canonical_entity_767
                        .and_then(crate::vanilla_registries::vanilla_entity_767_name)
                })
                .unwrap_or("unknown:entity");
            let wire_et = entity_type_767.or(canonical_entity_767).unwrap_or(-1);
            diag::warn_once(
                "entity_data_schema_mismatch",
                &format!("{entity_name}:{index_767}->{index_777}:{ser_767}->{ser_777}"),
                &format!(
                    "dropping SET_ENTITY_DATA entry on '{entity_name}' (wire type {wire_et}): index {index_767}->{index_777}, serializer {ser_767}->{ser_777} != expected {expected_ser}"
                ),
            );
            false
        }
        None => {
            let entity_name = entity_resource_id
                .or_else(|| {
                    canonical_entity_767
                        .and_then(crate::vanilla_registries::vanilla_entity_767_name)
                })
                .unwrap_or("unknown:entity");
            let wire_et = entity_type_767.or(canonical_entity_767).unwrap_or(-1);
            diag::warn_once(
                "entity_data_schema_mismatch",
                &format!("{entity_name}:{index_767}->{index_777}:{ser_767}->{ser_777}:oob"),
                &format!(
                    "dropping SET_ENTITY_DATA entry on '{entity_name}' (wire type {wire_et}): index {index_767}->{index_777} out of range (schema len {}), serializer {ser_767}->{ser_777}",
                    schema.len()
                ),
            );
            false
        }
    }
}

#[cfg(test)]
pub fn translate_set_entity_data_767_to_777(
    payload: &[u8],
    entity_type_767: Option<i32>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<Vec<u8>> {
    translate_set_entity_data_767_to_777_with_placeholder(
        payload,
        entity_type_767,
        false,
        remap,
        registry,
    )
}

fn emit_custom_entries(w: &mut Writer, entries: &[EntityMetadataEntry777]) {
    for entry in entries {
        if entry.index == END_OF_DATA || entry.serializer_id < 0 {
            continue;
        }
        emit_entry_header(w, entry.index, entry.serializer_id);
        w.bytes(&entry.value);
    }
}

/// Translate `ClientboundSetEntityDataPacket` (`767` `0x58` -> `777` `101`).
///
/// When `is_placeholder` is `true`, only validated base `Entity` indices (`0..=7`) are emitted
/// by default; all entries `>= 8` and serializer mismatches are consumed and dropped safely unless
/// an addon [`crate::api::EntityMetadataTranslator`] hook emits a replacement.
/// Always terminates the emitted entry list with `0xFF`.
#[cfg(test)]
pub fn translate_set_entity_data_767_to_777_with_placeholder(
    payload: &[u8],
    entity_type_767: Option<i32>,
    is_placeholder: bool,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<Vec<u8>> {
    translate_set_entity_data_767_to_777_with_context(
        payload,
        entity_type_767,
        is_placeholder,
        None,
        remap,
        registry,
    )
}

/// Translate `ClientboundSetEntityDataPacket` (`767` `0x58` -> `777` `101`) with session context,
/// [`crate::api::EntityDataSerializerDecoder`] skippers/decoders, and
/// [`crate::api::EntityMetadataTranslator`] hooks.
#[allow(dead_code)]
pub fn translate_set_entity_data_767_to_777_with_context(
    payload: &[u8],
    entity_type_767: Option<i32>,
    is_placeholder: bool,
    session: Option<&SessionInfo>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<Vec<u8>> {
    translate_set_entity_data_767_to_777_with_target(
        payload,
        entity_type_767,
        None,
        is_placeholder,
        session,
        remap,
        registry,
    )
}

/// Translate `ClientboundSetEntityDataPacket` (`767` `0x58` -> `777` `101`) with an explicit
/// emitted canonical `777` (`26.3`) entity type ID for schema validation, session context,
/// serializer decoders, and metadata translator hooks.
#[allow(clippy::too_many_arguments)]
pub fn translate_set_entity_data_767_to_777_with_target(
    payload: &[u8],
    entity_type_767: Option<i32>,
    target_entity_777: Option<i32>,
    is_placeholder: bool,
    session: Option<&SessionInfo>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<Vec<u8>> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len() + 16);

    let entity_id = r.varint()?;
    w.varint(entity_id);

    let has_meta_hooks = registry.has_entity_metadata_translators();
    let canonical_entity_767 =
        entity_type_767.and_then(|t| remap.canonical_vanilla_entity_767(t));
    let entity_resource_id = if has_meta_hooks || !is_placeholder {
        entity_type_767.and_then(|t| remap.entity_resource_name(t))
    } else {
        None
    };

    loop {
        let index_767 = r.u8()?;
        if index_767 == END_OF_DATA {
            break;
        }
        let ser_767 = r.varint()?;
        if !(0..=ser_767::QUATERNION).contains(&ser_767) {
            let ser_name = remap
                .entity_data_serializer_name(ser_767)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("unknown:serializer_{ser_767}"));
            if let Some(decoded) = registry.decode_entity_data_serializer(&ser_name, r.rest()) {
                if decoded.consumed <= r.remaining() {
                    let raw_value_767 = r.bytes(decoded.consumed)?;
                    let mut entry_w = Writer::new();
                    emit_custom_entries(&mut entry_w, &decoded.translated);
                    if has_meta_hooks {
                        let ctx = EntityMetadataContext {
                            entity_resource_id: entity_resource_id.as_deref(),
                            entity_id,
                            entity_type_767,
                            is_placeholder,
                            index_767,
                            serializer_id_767: ser_767,
                            serializer_name: Some(&ser_name),
                            raw_value_767,
                            session,
                        };
                        match registry.translate_entity_metadata(&ctx) {
                            EntityMetadataAction::Default => w.bytes(&entry_w.data),
                            EntityMetadataAction::Drop => {}
                            EntityMetadataAction::Replace(entries) => {
                                emit_custom_entries(&mut w, &entries);
                            }
                        }
                    } else {
                        w.bytes(&entry_w.data);
                    }
                    continue;
                }
            }
            diag::warn_once(
                "unknown_entity_data_serializer",
                &ser_name,
                &format!(
                    "unknown entity data serializer '{ser_name}' (wire id {ser_767}) on entity {entity_id}; terminating metadata cleanly"
                ),
            );
            break;
        }

        let action = if is_placeholder {
            if let (Some(&expected_ser), Some(mapped_ser)) = (
                ENTITY_BASE_SER_777.get(index_767 as usize),
                map_serializer_767_to_777(ser_767),
            ) {
                if mapped_ser == expected_ser {
                    EntryAction::Standard { index_777: index_767 }
                } else {
                    EntryAction::Drop
                }
            } else {
                EntryAction::Drop
            }
        } else {
            classify_entry(canonical_entity_767, index_767, ser_767, remap.target)
        };

        let val_start = r.rest();
        let mut entry_w = Writer::new();
        let mut stop_after = false;
        let mut handled_special = false;

        match action {
            EntryAction::PlayerMainHand => {
                let arm_byte = r.i8()?;
                if is_placeholder
                    || validate_entry_777(
                        target_entity_777,
                        canonical_entity_767,
                        entity_resource_id.as_deref(),
                        entity_type_767,
                        index_767,
                        15,
                        ser_767,
                        ser_777::HUMANOID_ARM,
                        remap.target,
                    )
                {
                    emit_entry_header(&mut entry_w, 15, ser_777::HUMANOID_ARM);
                    // Matches `sunrise-protocol::entity_data::humanoid_arm_id`: 1=right, else left(0).
                    entry_w.varint(i32::from(arm_byte == 1));
                }
                handled_special = true;
            }
            EntryAction::PlayerShoulderParrot { index_777 } => {
                let tag = read_nbt_value(&mut r)?;
                let encoded = match extract_shoulder_parrot_variant(&tag) {
                    Some(variant) => variant + 1,
                    None => 0,
                };
                if is_placeholder
                    || validate_entry_777(
                        target_entity_777,
                        canonical_entity_767,
                        entity_resource_id.as_deref(),
                        entity_type_767,
                        index_767,
                        index_777,
                        ser_767,
                        ser_777::OPTIONAL_UNSIGNED_INT,
                        remap.target,
                    )
                {
                    emit_entry_header(&mut entry_w, index_777, ser_777::OPTIONAL_UNSIGNED_INT);
                    entry_w.varint(encoded);
                }
                handled_special = true;
            }
            EntryAction::MooshroomType => {
                let name = r.string(32767)?;
                let id = match name.as_str() {
                    "brown" => 1,
                    _ => 0,
                };
                if is_placeholder
                    || validate_entry_777(
                        target_entity_777,
                        canonical_entity_767,
                        entity_resource_id.as_deref(),
                        entity_type_767,
                        index_767,
                        18,
                        ser_767,
                        ser_777::INT,
                        remap.target,
                    )
                {
                    emit_entry_header(&mut entry_w, 18, ser_777::INT);
                    entry_w.varint(id);
                }
                handled_special = true;
            }
            EntryAction::AngerTimeToEndTime { index_777 } => {
                let remaining_ticks = r.varint()?;
                // 777 stores absolute game time (`-1` when calm); drop positive ticks because
                // this packet carries no world clock to convert relative duration into end time.
                if remaining_ticks <= 0
                    && (is_placeholder
                        || validate_entry_777(
                            target_entity_777,
                            canonical_entity_767,
                            entity_resource_id.as_deref(),
                            entity_type_767,
                            index_767,
                            index_777,
                            ser_767,
                            ser_777::LONG,
                            remap.target,
                        ))
                {
                    emit_entry_header(&mut entry_w, index_777, ser_777::LONG);
                    entry_w.varlong(-1);
                }
                handled_special = true;
            }
            EntryAction::MinecartDisplayBlock => {
                let state_767 = r.varint()?;
                let mapped = if state_767 > 0 {
                    remap.remap_block_state(state_767 as u32, registry) as i32
                } else {
                    0
                };
                if is_placeholder
                    || validate_entry_777(
                        target_entity_777,
                        canonical_entity_767,
                        entity_resource_id.as_deref(),
                        entity_type_767,
                        index_767,
                        11,
                        ser_767,
                        ser_777::OPTIONAL_BLOCK_STATE,
                        remap.target,
                    )
                {
                    emit_entry_header(&mut entry_w, 11, ser_777::OPTIONAL_BLOCK_STATE);
                    entry_w.varint(mapped);
                }
                handled_special = true;
            }
            EntryAction::Standard { .. } | EntryAction::Drop => {}
        }

        if !handled_special {
            let target = match (action, map_serializer_767_to_777(ser_767)) {
                (EntryAction::Standard { index_777 }, Some(ser_777))
                    if is_placeholder
                        || validate_entry_777(
                            target_entity_777,
                            canonical_entity_767,
                            entity_resource_id.as_deref(),
                            entity_type_767,
                            index_767,
                            index_777,
                            ser_767,
                            ser_777,
                            remap.target,
                        ) =>
                {
                    Some((index_777, ser_777))
                }
                _ => None,
            };

            match ser_767 {
                ser_767::BYTE => {
                    let v = r.i8()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.i8(v);
                    }
                }
                ser_767::INT
                | ser_767::DIRECTION
                | ser_767::OPTIONAL_UNSIGNED_INT
                | ser_767::POSE
                | ser_767::SNIFFER_STATE
                | ser_767::ARMADILLO_STATE => {
                    let v = r.varint()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(v);
                    }
                }
                ser_767::CAT_VARIANT => {
                    let v = r.varint()?;
                    if let (Some((idx, ser)), Some(mapped)) = (target, remap.remap_cat_variant(v)) {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(mapped);
                    }
                }
                ser_767::FROG_VARIANT => {
                    let v = r.varint()?;
                    if let (Some((idx, ser)), Some(mapped)) = (target, remap.remap_frog_variant(v))
                    {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(mapped);
                    }
                }
                ser_767::LONG => {
                    let v = r.varlong()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varlong(v);
                    }
                }
                ser_767::FLOAT => {
                    let v = r.f32()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.f32(v);
                    }
                }
                ser_767::STRING => {
                    let v = r.string(32767)?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.string(&v);
                    }
                }
                ser_767::COMPONENT => {
                    let mut tmp = Writer::new();
                    text::translate_text_component_767_to_777(&mut r, &mut tmp)?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bytes(&tmp.data);
                    }
                }
                ser_767::OPTIONAL_COMPONENT => {
                    let mut tmp = Writer::new();
                    text::translate_optional_text_component_767_to_777(&mut r, &mut tmp)?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bytes(&tmp.data);
                    }
                }
                ser_767::ITEM_STACK => {
                    let mut tmp = Writer::new();
                    let synced = item::translate_slot_767_to_777(&mut r, &mut tmp, remap, registry)?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bytes(&tmp.data);
                    }
                    if !synced {
                        // `translate_slot_767_to_777` drained the rest of the buffer to keep the
                        // emitted slot valid; terminate cleanly with 0xFF.
                        stop_after = true;
                    }
                }
                ser_767::BOOLEAN => {
                    let v = r.bool()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bool(v);
                    }
                }
                ser_767::ROTATIONS | ser_767::VECTOR3 => {
                    let x = r.f32()?;
                    let y = r.f32()?;
                    let z = r.f32()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.f32(x);
                        entry_w.f32(y);
                        entry_w.f32(z);
                    }
                }
                ser_767::QUATERNION => {
                    let x = r.f32()?;
                    let y = r.f32()?;
                    let z = r.f32()?;
                    let qw = r.f32()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.f32(x);
                        entry_w.f32(y);
                        entry_w.f32(z);
                        entry_w.f32(qw);
                    }
                }
                ser_767::BLOCK_POS => {
                    let v = r.i64()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.i64(v);
                    }
                }
                ser_767::OPTIONAL_BLOCK_POS => {
                    let present = r.bool()?;
                    let pos = if present { Some(r.i64()?) } else { None };
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bool(present);
                        if let Some(p) = pos {
                            entry_w.i64(p);
                        }
                    }
                }
                ser_767::OPTIONAL_UUID => {
                    let present = r.bool()?;
                    let uuid = if present { Some(r.uuid()?) } else { None };
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bool(present);
                        if let Some(u) = uuid {
                            entry_w.uuid(u);
                        }
                    }
                }
                ser_767::BLOCK_STATE => {
                    let state_767 = r.varint()?;
                    let mapped = if state_767 >= 0 {
                        remap.remap_block_state(state_767 as u32, registry) as i32
                    } else {
                        state_767
                    };
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(mapped);
                    }
                }
                ser_767::OPTIONAL_BLOCK_STATE => {
                    let state_767 = r.varint()?;
                    let mapped = if state_767 > 0 {
                        remap.remap_block_state(state_767 as u32, registry) as i32
                    } else {
                        0
                    };
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(mapped);
                    }
                }
                ser_767::COMPOUND_TAG => {
                    // Non-shoulder CompoundTag serializer was removed in 777; consume and drop.
                    let _ = read_nbt_value(&mut r)?;
                }
                ser_767::PARTICLE => {
                    let mut tmp = Writer::new();
                    let synced = match particle::translate_particle_options_767_to_777(
                        &mut r, &mut tmp, remap, registry,
                    ) {
                        Ok(s) => s,
                        Err(_) => {
                            diag::warn_once(
                                "entity_data_particle_truncated",
                                &format!("particle_{entity_id}"),
                                &format!("SET_ENTITY_DATA truncated on entity {entity_id} due to unknown particle"),
                            );
                            break;
                        }
                    };
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bytes(&tmp.data);
                    }
                    if !synced || r.remaining() == 0 {
                        if !synced {
                            diag::warn_once(
                                "entity_data_particle_truncated",
                                &format!("particle_item_{entity_id}"),
                                &format!("SET_ENTITY_DATA truncated on entity {entity_id} due to unknown component in ITEM particle"),
                            );
                        }
                        stop_after = true;
                    }
                }
                ser_767::PARTICLES => {
                    let count = r.count(r.remaining())?;
                    let mut chunks = Vec::with_capacity(count.min(64));
                    let mut particle_err = false;
                    for i in 0..count {
                        let mut tmp = Writer::new();
                        let synced = match particle::translate_particle_options_767_to_777(
                            &mut r, &mut tmp, remap, registry,
                        ) {
                            Ok(s) => s,
                            Err(_) => {
                                diag::warn_once(
                                    "entity_data_particle_truncated",
                                    &format!("particles_{entity_id}"),
                                    &format!("SET_ENTITY_DATA PARTICLES list truncated on entity {entity_id} due to unknown particle"),
                                );
                                particle_err = true;
                                break;
                            }
                        };
                        chunks.push(tmp.data);
                        if !synced {
                            diag::warn_once(
                                "entity_data_particle_truncated",
                                &format!("particles_item_{entity_id}"),
                                &format!("SET_ENTITY_DATA PARTICLES list truncated on entity {entity_id} due to unknown component in ITEM particle"),
                            );
                            stop_after = true;
                            break;
                        }
                        if r.remaining() == 0 {
                            if i + 1 < count || target.is_some() {
                                stop_after = true;
                            }
                            break;
                        }
                    }
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(chunks.len() as i32);
                        for chunk in chunks {
                            entry_w.bytes(&chunk);
                        }
                    }
                    if particle_err {
                        w.bytes(&entry_w.data);
                        break;
                    }
                }
                ser_767::VILLAGER_DATA => {
                    let v_type = r.varint()?;
                    let profession = r.varint()?;
                    let level = r.varint()?;
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        // Resolve fallbacks through runtime registry (static defaults: plains = 2, none = 0).
                        let mapped_type = remap.remap_villager_type(v_type).unwrap_or_else(|| {
                            let key = remap
                                .villager_type_resource_name(v_type)
                                .map(str::to_owned)
                                .unwrap_or_else(|| format!("id_{v_type}"));
                            diag::warn_once(
                                "villager_data_fallback",
                                &format!("type:{key}"),
                                &format!(
                                    "VILLAGER_DATA villager type '{key}' (wire id {v_type}) unmapped; falling back to minecraft:plains"
                                ),
                            );
                            crate::vanilla_registries::vanilla_villager_type_name_to_777(
                                "minecraft:plains",
                            )
                            .unwrap_or(2)
                        });
                        let mapped_prof =
                            remap.remap_villager_profession(profession).unwrap_or_else(|| {
                                let key = remap
                                    .villager_profession_resource_name(profession)
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| format!("id_{profession}"));
                                diag::warn_once(
                                    "villager_data_fallback",
                                    &format!("profession:{key}"),
                                    &format!(
                                        "VILLAGER_DATA villager profession '{key}' (wire id {profession}) unmapped; falling back to minecraft:none"
                                    ),
                                );
                                crate::vanilla_registries::vanilla_villager_profession_name_to_777(
                                    "minecraft:none",
                                )
                                .unwrap_or(0)
                            });
                        entry_w.varint(mapped_type);
                        entry_w.varint(mapped_prof);
                        entry_w.varint(level);
                    }
                }
                ser_767::WOLF_VARIANT => {
                    // 767 encodes `Holder<WolfVariant>` (0=inline, id+1=ref); 777 uses plain
                    // `holderRegistry` (0-based VarInt, no inline form).
                    let holder = r.varint()?;
                    if holder < 0 {
                        return Err(WireError::LimitExceeded("negative wolf variant holder"));
                    }
                    if holder == 0 {
                        skip_inline_wolf_variant_767(&mut r)?;
                    } else if let (Some((idx, ser)), Some(mapped)) =
                        (target, remap.remap_wolf_variant(holder - 1))
                    {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(mapped);
                    }
                }
                ser_767::OPTIONAL_GLOBAL_POS => {
                    let present = r.bool()?;
                    let val = if present {
                        Some((r.string(32767)?, r.i64()?))
                    } else {
                        None
                    };
                    if let Some((idx, ser)) = target {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.bool(present);
                        if let Some((dim, pos)) = val {
                            entry_w.string(&dim);
                            entry_w.i64(pos);
                        }
                    }
                }
                ser_767::PAINTING_VARIANT => {
                    // 767 inline `PaintingVariant` (`cjd.b`) has (width, height, asset_id).
                    // 777 inline `PaintingVariant` appends `title: Opt<Component>, author: Opt<Component>`.
                    let holder = r.varint()?;
                    if holder < 0 {
                        return Err(WireError::LimitExceeded("negative painting variant holder"));
                    }
                    if holder == 0 {
                        let width = r.varint()?;
                        let height = r.varint()?;
                        let asset_id = r.string(32767)?;
                        if let Some((idx, ser)) = target {
                            emit_entry_header(&mut entry_w, idx, ser);
                            entry_w.varint(0);
                            entry_w.varint(width);
                            entry_w.varint(height);
                            entry_w.string(&asset_id);
                            entry_w.bool(false); // title absent
                            entry_w.bool(false); // author absent
                        }
                    } else if let (Some((idx, ser)), Some(mapped)) =
                        (target, remap.remap_painting_variant_holder(holder))
                    {
                        emit_entry_header(&mut entry_w, idx, ser);
                        entry_w.varint(mapped);
                    }
                }
                _ => break,
            }
        }

        if has_meta_hooks {
            let raw_value_767 = &val_start[..val_start.len() - r.remaining()];
            let ctx = EntityMetadataContext {
                entity_resource_id: entity_resource_id.as_deref(),
                entity_id,
                entity_type_767,
                is_placeholder,
                index_767,
                serializer_id_767: ser_767,
                serializer_name: remap.entity_data_serializer_name(ser_767),
                raw_value_767,
                session,
            };
            match registry.translate_entity_metadata(&ctx) {
                EntityMetadataAction::Default => w.bytes(&entry_w.data),
                EntityMetadataAction::Drop => {}
                EntityMetadataAction::Replace(entries) => emit_custom_entries(&mut w, &entries),
            }
        } else {
            w.bytes(&entry_w.data);
        }

        if stop_after {
            break;
        }
    }

    w.u8(END_OF_DATA);
    Ok(w.data)
}

/// Translate `ClientboundSetEquipmentPacket` (`767` `0x5B` -> `777` `104`).
///
/// Buffers translated `(slot_id, encoded_slot)` pairs before emitting so the `0x80` continuation
/// bit is always cleared on the final entry—including when an unknown/modded item component causes
/// `item::translate_slot_767_to_777` to drain the remaining buffer early.
pub fn translate_set_equipment_767_to_777(
    payload: &[u8],
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<Vec<u8>> {
    let mut r = Reader::new(payload);
    let entity_id = r.varint()?;

    let mut entries: Vec<(u8, Vec<u8>)> = Vec::new();
    loop {
        let slot_byte = r.u8()?;
        let slot_id = slot_byte & !EQUIPMENT_MORE_BIT;
        let has_more = (slot_byte & EQUIPMENT_MORE_BIT) != 0;

        let mut tmp = Writer::new();
        let synced = item::translate_slot_767_to_777(&mut r, &mut tmp, remap, registry)?;
        entries.push((slot_id, tmp.data));

        if !has_more || !synced {
            break;
        }
    }

    let mut w = Writer::with_capacity(payload.len() + 8);
    w.varint(entity_id);
    for (i, (slot_id, slot_bytes)) in entries.iter().enumerate() {
        let byte = if i + 1 < entries.len() {
            slot_id | EQUIPMENT_MORE_BIT
        } else {
            *slot_id
        };
        w.u8(byte);
        w.bytes(slot_bytes);
    }
    Ok(w.data)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::wire::write_nbt_value;

    fn write_simple_text(w: &mut Writer, text_val: &str) {
        let mut map = BTreeMap::new();
        map.insert("text".to_owned(), NbtValue::String(text_val.to_owned()));
        write_nbt_value(w, &NbtValue::Compound(map));
    }

    fn write_compound_with_int(w: &mut Writer, key: &str, value: i32) {
        let mut map = BTreeMap::new();
        map.insert(key.to_owned(), NbtValue::Int(value));
        write_nbt_value(w, &NbtValue::Compound(map));
    }

    #[test]
    fn remaps_all_31_serializer_ids() {
        let expected = [
            (0, Some(0)),
            (1, Some(1)),
            (2, Some(2)),
            (3, Some(3)),
            (4, Some(4)),
            (5, Some(5)),
            (6, Some(6)),
            (7, Some(7)),
            (8, Some(8)),
            (9, Some(9)),
            (10, Some(10)),
            (11, Some(11)),
            (12, Some(12)),
            (13, Some(13)),
            (14, Some(14)),
            (15, Some(15)),
            (16, None),
            (17, Some(16)),
            (18, Some(17)),
            (19, Some(18)),
            (20, Some(19)),
            (21, Some(20)),
            (22, Some(21)),
            (23, Some(25)),
            (24, Some(27)),
            (25, Some(33)),
            (26, Some(34)),
            (27, Some(35)),
            (28, Some(36)),
            (29, Some(39)),
            (30, Some(40)),
        ];
        for (s767, s777) in expected {
            assert_eq!(map_serializer_767_to_777(s767), s777, "ser {s767}");
        }
        assert_eq!(map_serializer_767_to_777(31), None);
    }

    #[test]
    fn translates_ageable_mob_shift_and_post_1_21_1_reclassifications() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        // Standard AgeableMob (sheep = 87): 16 stays 16, 17 shifts to 18.
        let mut src = Writer::new();
        src.varint(42);
        src.u8(16);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(17);
        src.varint(ser_767::BYTE);
        src.i8(5);
        src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777(&src.data, Some(87), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 42);
        assert_eq!(r.u8().unwrap(), 16);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::BYTE);
        assert_eq!(r.i8().unwrap(), 5);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // Dolphin (24): drops 16 (TREASURE_POS), shifts 17->18 and 18->19.
        let mut src = Writer::new();
        src.varint(7);
        src.u8(16);
        src.varint(ser_767::BLOCK_POS);
        src.i64(0x1234);
        src.u8(17);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(18);
        src.varint(ser_767::INT);
        src.varint(2400);
        src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::DOLPHIN),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 7);
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), 19);
        assert_eq!(r.varint().unwrap(), ser_777::INT);
        assert_eq!(r.varint().unwrap(), 2400);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // Slime (93), MagmaCube (67), GlowSquid (48): 16 shifts by +2 to 18.
        for et in [
            entity_767::SLIME,
            entity_767::MAGMA_CUBE,
            entity_767::GLOW_SQUID,
        ] {
            let mut src = Writer::new();
            src.varint(9);
            src.u8(16);
            src.varint(ser_767::INT);
            src.varint(3);
            src.u8(END_OF_DATA);
            let out =
                translate_set_entity_data_767_to_777(&src.data, Some(et), &remap, &reg).unwrap();
            let mut r = Reader::new(&out);
            assert_eq!(r.varint().unwrap(), 9);
            assert_eq!(r.u8().unwrap(), 18);
            assert_eq!(r.varint().unwrap(), ser_777::INT);
            assert_eq!(r.varint().unwrap(), 3);
            assert_eq!(r.u8().unwrap(), END_OF_DATA);
        }

        // Non-AgeableMob (zombie = 124) does not shift index 17 (special_type Int).
        {
            let mut src = Writer::new();
            src.varint(11);
            src.u8(17);
            src.varint(ser_767::INT);
            src.varint(2);
            src.u8(END_OF_DATA);
            let out =
                translate_set_entity_data_767_to_777(&src.data, Some(124), &remap, &reg).unwrap();
            let mut r = Reader::new(&out);
            assert_eq!(r.varint().unwrap(), 11);
            assert_eq!(r.u8().unwrap(), 17);
            assert_eq!(r.varint().unwrap(), ser_777::INT);
            assert_eq!(r.varint().unwrap(), 2);
            assert_eq!(r.u8().unwrap(), END_OF_DATA);
        }
        // Squid (101) does not shift index 16 (Bool).
        {
            let mut src = Writer::new();
            src.varint(11);
            src.u8(16);
            src.varint(ser_767::BOOLEAN);
            src.bool(true);
            src.u8(END_OF_DATA);
            let out =
                translate_set_entity_data_767_to_777(&src.data, Some(101), &remap, &reg).unwrap();
            let mut r = Reader::new(&out);
            assert_eq!(r.varint().unwrap(), 11);
            assert_eq!(r.u8().unwrap(), 16);
            assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
            assert!(r.bool().unwrap());
            assert_eq!(r.u8().unwrap(), END_OF_DATA);
        }
    }

    #[test]
    fn translates_player_reordered_fields_and_shoulder_parrots() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        let mut src = Writer::new();
        src.varint(1);
        // 15: absorption(Float) -> 17
        src.u8(15);
        src.varint(ser_767::FLOAT);
        src.f32(4.0);
        // 16: score(Int) -> 18
        src.u8(16);
        src.varint(ser_767::INT);
        src.varint(123);
        // 17: model_customisation(Byte) -> 16
        src.u8(17);
        src.varint(ser_767::BYTE);
        src.i8(0x7F);
        // 18: main_hand(Byte) -> 15 (HUMANOID_ARM=42 VarInt)
        src.u8(18);
        src.varint(ser_767::BYTE);
        src.i8(1);
        // 19: left shoulder parrot with Variant=2 -> 19 (OPT_UINT = 3)
        src.u8(19);
        src.varint(ser_767::COMPOUND_TAG);
        write_compound_with_int(&mut src, "Variant", 2);
        // 20: right shoulder empty compound -> 20 (OPT_UINT = 0)
        src.u8(20);
        src.varint(ser_767::COMPOUND_TAG);
        write_nbt_value(&mut src, &NbtValue::Compound(BTreeMap::new()));
        src.u8(END_OF_DATA);

        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(ENTITY_767_PLAYER), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 1);

        assert_eq!(r.u8().unwrap(), 17);
        assert_eq!(r.varint().unwrap(), ser_777::FLOAT);
        assert_eq!(r.f32().unwrap(), 4.0);

        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::INT);
        assert_eq!(r.varint().unwrap(), 123);

        assert_eq!(r.u8().unwrap(), 16);
        assert_eq!(r.varint().unwrap(), ser_777::BYTE);
        assert_eq!(r.i8().unwrap(), 0x7F);

        assert_eq!(r.u8().unwrap(), 15);
        assert_eq!(r.varint().unwrap(), ser_777::HUMANOID_ARM);
        assert_eq!(r.varint().unwrap(), 1);

        assert_eq!(r.u8().unwrap(), 19);
        assert_eq!(r.varint().unwrap(), ser_777::OPTIONAL_UNSIGNED_INT);
        assert_eq!(r.varint().unwrap(), 3);

        assert_eq!(r.u8().unwrap(), 20);
        assert_eq!(r.varint().unwrap(), ser_777::OPTIONAL_UNSIGNED_INT);
        assert_eq!(r.varint().unwrap(), 0);

        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn translates_hanging_arrow_boat_minecart_and_mob_deltas() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        // ItemFrame (60): 8 -> 9, 9 -> 10.
        let mut src = Writer::new();
        src.varint(5);
        src.u8(9);
        src.varint(ser_767::INT);
        src.varint(4);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::ITEM_FRAME),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 5);
        assert_eq!(r.u8().unwrap(), 10);
        assert_eq!(r.varint().unwrap(), ser_777::INT);
        assert_eq!(r.varint().unwrap(), 4);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Arrow (4): 10 -> 11.
        let mut src = Writer::new();
        src.varint(6);
        src.u8(10);
        src.varint(ser_767::INT);
        src.varint(0xFF0000);
        src.u8(END_OF_DATA);
        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(entity_767::ARROW), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 6);
        assert_eq!(r.u8().unwrap(), 11);
        assert_eq!(r.varint().unwrap(), ser_777::INT);
        assert_eq!(r.varint().unwrap(), 0xFF0000);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Boat (10): drop 11 (type), shift 12 -> 11.
        let mut src = Writer::new();
        src.varint(8);
        src.u8(11);
        src.varint(ser_767::INT);
        src.varint(2);
        src.u8(12);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(END_OF_DATA);
        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(entity_767::BOAT), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 8);
        assert_eq!(r.u8().unwrap(), 11);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Minecart (69): 11(Int) -> 11(OPT_BLOCK_STATE), drop 13(SHOW_BLOCK), 14 -> 13.
        let mut src = Writer::new();
        src.varint(10);
        src.u8(11);
        src.varint(ser_767::INT);
        src.varint(1);
        src.u8(13);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(14);
        src.varint(ser_767::STRING);
        src.string("/say hi");
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::COMMAND_BLOCK_MINECART),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 10);
        assert_eq!(r.u8().unwrap(), 11);
        assert_eq!(r.varint().unwrap(), ser_777::OPTIONAL_BLOCK_STATE);
        assert_eq!(r.varint().unwrap(), remap.remap_block_state(1, &reg) as i32);
        assert_eq!(r.u8().unwrap(), 13);
        assert_eq!(r.varint().unwrap(), ser_777::STRING);
        assert_eq!(r.string(64).unwrap(), "/say hi");
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Mooshroom (70): 17("brown") -> 18(Int = 1).
        let mut src = Writer::new();
        src.varint(12);
        src.u8(17);
        src.varint(ser_767::STRING);
        src.string("brown");
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::MOOSHROOM),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 12);
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::INT);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Bee (7): calm anger ticks 0 -> Long(-1); positive ticks dropped.
        let mut src = Writer::new();
        src.varint(13);
        src.u8(18);
        src.varint(ser_767::INT);
        src.varint(0);
        src.u8(18);
        src.varint(ser_767::INT);
        src.varint(400);
        src.u8(END_OF_DATA);
        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(entity_767::BEE), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 13);
        assert_eq!(r.u8().unwrap(), 19);
        assert_eq!(r.varint().unwrap(), ser_777::LONG);
        assert_eq!(r.varlong().unwrap(), -1);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Pig (77): drops 17 (saddle), keeps 18 (boost_time).
        let mut src = Writer::new();
        src.varint(14);
        src.u8(17);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(18);
        src.varint(ser_767::INT);
        src.varint(100);
        src.u8(END_OF_DATA);
        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(entity_767::PIG), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 14);
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::INT);
        assert_eq!(r.varint().unwrap(), 100);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Strider (103): 17->18, 18->19, drops 19 (saddle).
        let mut src = Writer::new();
        src.varint(15);
        src.u8(17);
        src.varint(ser_767::INT);
        src.varint(50);
        src.u8(19);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::STRIDER),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 15);
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::INT);
        assert_eq!(r.varint().unwrap(), 50);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Turtle (111): drops 17 & 20..=22, keeps 18 & 19.
        let mut src = Writer::new();
        src.varint(16);
        src.u8(17);
        src.varint(ser_767::BLOCK_POS);
        src.i64(1);
        src.u8(18);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(20);
        src.varint(ser_767::BLOCK_POS);
        src.i64(2);
        src.u8(END_OF_DATA);
        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(entity_767::TURTLE), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 16);
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
    }

    #[test]
    fn translates_embedded_components_items_blocks_particles_and_drops_compound_tag() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();
        let state_767 = 1000i32;
        let expected_state = remap.remap_block_state(state_767 as u32, &reg) as i32;

        // minecraft:item (58): 2=OptComponent, 8=ItemStack, 12=CompoundTag (dropped).
        let mut src = Writer::new();
        src.varint(99);
        src.u8(2);
        src.varint(ser_767::OPTIONAL_COMPONENT);
        src.bool(true);
        write_simple_text(&mut src, "hello");
        src.u8(8);
        src.varint(ser_767::ITEM_STACK);
        src.varint(0);
        src.u8(12);
        src.varint(ser_767::COMPOUND_TAG);
        write_compound_with_int(&mut src, "Foo", 42);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(58), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 99);
        assert_eq!(r.u8().unwrap(), 2);
        assert_eq!(r.varint().unwrap(), ser_777::OPTIONAL_COMPONENT);
        assert!(r.bool().unwrap());
        let _ = read_nbt_value(&mut r).unwrap();
        assert_eq!(r.u8().unwrap(), 8);
        assert_eq!(r.varint().unwrap(), ser_777::ITEM_STACK);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:text_display (105): 23=Component.
        let mut src = Writer::new();
        src.varint(100);
        src.u8(23);
        src.varint(ser_767::COMPONENT);
        write_simple_text(&mut src, "title");
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(105), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 100);
        assert_eq!(r.u8().unwrap(), 23);
        assert_eq!(r.varint().unwrap(), ser_777::COMPONENT);
        let _ = read_nbt_value(&mut r).unwrap();
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:block_display (9): 23=BlockState.
        let mut src = Writer::new();
        src.varint(101);
        src.u8(23);
        src.varint(ser_767::BLOCK_STATE);
        src.varint(state_767);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(9), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 101);
        assert_eq!(r.u8().unwrap(), 23);
        assert_eq!(r.varint().unwrap(), ser_777::BLOCK_STATE);
        assert_eq!(r.varint().unwrap(), expected_state);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:enderman (33): 16=OptBlockState (absent and present).
        for (raw_state, exp) in [(0, 0), (state_767, expected_state)] {
            let mut src = Writer::new();
            src.varint(102);
            src.u8(16);
            src.varint(ser_767::OPTIONAL_BLOCK_STATE);
            src.varint(raw_state);
            src.u8(END_OF_DATA);
            let out =
                translate_set_entity_data_767_to_777(&src.data, Some(33), &remap, &reg).unwrap();
            let mut r = Reader::new(&out);
            assert_eq!(r.varint().unwrap(), 102);
            assert_eq!(r.u8().unwrap(), 16);
            assert_eq!(r.varint().unwrap(), ser_777::OPTIONAL_BLOCK_STATE);
            assert_eq!(r.varint().unwrap(), exp);
            assert_eq!(r.u8().unwrap(), END_OF_DATA);
            assert_eq!(r.remaining(), 0);
        }

        // minecraft:area_effect_cloud (1): 10=Particle (dragon_breath = 7 -> 15, adds float 1.0).
        let mut src = Writer::new();
        src.varint(103);
        src.u8(10);
        src.varint(ser_767::PARTICLE);
        src.varint(7);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(1), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 103);
        assert_eq!(r.u8().unwrap(), 10);
        assert_eq!(r.varint().unwrap(), ser_777::PARTICLE);
        assert_eq!(r.varint().unwrap(), 15);
        assert_eq!(r.f32().unwrap(), 1.0);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:zombie (124): 10=Particles (list of 2: block=1 + angry_villager=0).
        let mut src = Writer::new();
        src.varint(104);
        src.u8(10);
        src.varint(ser_767::PARTICLES);
        src.varint(2);
        src.varint(1); // block
        src.varint(state_767);
        src.varint(0); // angry_villager (0 -> 0)
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(124), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 104);
        assert_eq!(r.u8().unwrap(), 10);
        assert_eq!(r.varint().unwrap(), ser_777::PARTICLES);
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), expected_state);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn translates_variants_inline_painting_and_inline_wolf() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        // minecraft:cat (15, AgeableMob): 767 slot 19 -> 777 slot 20 CAT_VARIANT (22 -> 21).
        let mut src = Writer::new();
        src.varint(55);
        src.u8(19);
        src.varint(ser_767::CAT_VARIANT);
        src.varint(3);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(15), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 55);
        assert_eq!(r.u8().unwrap(), 20);
        assert_eq!(r.varint().unwrap(), ser_777::CAT_VARIANT);
        assert_eq!(r.varint().unwrap(), 8); // siamese: 767 id 3 -> 777 id 8
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:wolf (122): 767 slot 22 -> 777 slot 23 WOLF_VARIANT (ref kept, inline dropped).
        let mut src = Writer::new();
        src.varint(56);
        src.u8(22);
        src.varint(ser_767::WOLF_VARIANT);
        src.varint(4); // holder 4 -> 0-based id 3
        src.u8(END_OF_DATA);
        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(entity_767::WOLF), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 56);
        assert_eq!(r.u8().unwrap(), 23);
        assert_eq!(r.varint().unwrap(), ser_777::WOLF_VARIANT);
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        let mut src = Writer::new();
        src.varint(57);
        src.u8(22);
        src.varint(ser_767::WOLF_VARIANT);
        src.varint(0); // inline wolf variant -> consumed & dropped
        src.string("minecraft:entity/wolf/wolf");
        src.string("minecraft:entity/wolf/wolf_tame");
        src.string("minecraft:entity/wolf/wolf_angry");
        src.varint(0); // tag form
        src.string("minecraft:is_forest");
        src.u8(END_OF_DATA);
        let out =
            translate_set_entity_data_767_to_777(&src.data, Some(entity_767::WOLF), &remap, &reg)
                .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 57);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:frog (43, AgeableMob): 767 slot 17 -> 777 slot 18 FROG_VARIANT (24 -> 27).
        let mut src = Writer::new();
        src.varint(58);
        src.u8(17);
        src.varint(ser_767::FROG_VARIANT);
        src.varint(2);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(43), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 58);
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::FROG_VARIANT);
        assert_eq!(r.varint().unwrap(), 0); // cold: 767 id 2 -> 777 id 0
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:painting (73): 767 slot 8 -> 777 slot 9 PAINTING_VARIANT (inline + ref).
        let mut src = Writer::new();
        src.varint(59);
        src.u8(8);
        src.varint(ser_767::PAINTING_VARIANT);
        src.varint(0);
        src.varint(2);
        src.varint(1);
        src.string("minecraft:kebab");
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::PAINTING),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 59);
        assert_eq!(r.u8().unwrap(), 9);
        assert_eq!(r.varint().unwrap(), ser_777::PAINTING_VARIANT);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.string(64).unwrap(), "minecraft:kebab");
        assert!(!r.bool().unwrap()); // title
        assert!(!r.bool().unwrap()); // author
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        let mut src = Writer::new();
        src.varint(60);
        src.u8(8);
        src.varint(ser_767::PAINTING_VARIANT);
        src.varint(5);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::PAINTING),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 60);
        assert_eq!(r.u8().unwrap(), 9);
        assert_eq!(r.varint().unwrap(), ser_777::PAINTING_VARIANT);
        assert_eq!(r.varint().unwrap(), 5);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn terminates_safely_on_desynced_item_or_unknown_particle() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        // Unknown modded item component (id 999) inside ItemStack slot forces drain + 0xFF.
        let mut src = Writer::new();
        src.varint(77);
        src.u8(8);
        src.varint(ser_767::ITEM_STACK);
        src.varint(1); // count
        src.varint(1); // stone
        src.varint(1); // added count
        src.varint(0); // removed count
        src.varint(999); // unknown component
        src.bytes(&[0xDE, 0xAD]);
        src.u8(0);
        src.varint(ser_767::BYTE);
        src.i8(1);
        src.u8(END_OF_DATA);

        // Entity type 58 = minecraft:item (slot 8 is ITEM_STACK).
        let out = translate_set_entity_data_767_to_777(&src.data, Some(58), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 77);
        assert_eq!(r.u8().unwrap(), 8);
        assert_eq!(r.varint().unwrap(), ser_777::ITEM_STACK);
        assert_eq!(r.varint().unwrap(), 1);
        let _mapped_item = r.varint().unwrap();
        assert_eq!(r.varint().unwrap(), 0); // added stripped
        assert_eq!(r.varint().unwrap(), 0); // removed
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // Unknown particle stops before emitting incomplete entry and still terminates with 0xFF.
        let mut src = Writer::new();
        src.varint(78);
        src.u8(0);
        src.varint(ser_767::BYTE);
        src.i8(2);
        src.u8(10);
        src.varint(ser_767::PARTICLE);
        src.varint(9999);
        src.u8(END_OF_DATA);

        // Entity type 1 = minecraft:area_effect_cloud (slot 10 is PARTICLE).
        let out = translate_set_entity_data_767_to_777(&src.data, Some(1), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 78);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), ser_777::BYTE);
        assert_eq!(r.i8().unwrap(), 2);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn translates_set_equipment_and_clears_continuation_bit_on_desync() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        // Multi-slot normal equipment packet: MainHand (empty), OffHand (stone x1).
        let mut src = Writer::new();
        src.varint(12);
        src.u8(0 | EQUIPMENT_MORE_BIT);
        src.varint(0);
        src.u8(1);
        src.varint(1);
        src.varint(1);
        src.varint(0);
        src.varint(0);

        let out = translate_set_equipment_767_to_777(&src.data, &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 12);
        assert_eq!(r.u8().unwrap(), 0 | EQUIPMENT_MORE_BIT);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 1);
        let _item = r.varint().unwrap();
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.remaining(), 0);

        // Desynced first slot with continuation bit set: output must clear bit 0x80 on last entry.
        let mut src = Writer::new();
        src.varint(13);
        src.u8(0 | EQUIPMENT_MORE_BIT);
        src.varint(1);
        src.varint(1);
        src.varint(1);
        src.varint(0);
        src.varint(999); // unknown component triggers drain
        src.bytes(&[0x01, 0x02]);
        src.u8(5); // Head slot (never reached)
        src.varint(0);

        let out = translate_set_equipment_767_to_777(&src.data, &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 13);
        assert_eq!(r.u8().unwrap(), 0); // 0x80 cleared!
        assert_eq!(r.varint().unwrap(), 1);
        let _item = r.varint().unwrap();
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn sanitizes_placeholder_entity_metadata_and_counts_truncation_diagnostics() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        let mut src = Writer::new();
        src.varint(99);
        // idx 0 BYTE (valid base Entity field -> kept)
        src.u8(0);
        src.varint(ser_767::BYTE);
        src.i8(0x20);
        // idx 0 INT (mismatched serializer type for base Entity slot 0 -> stripped)
        src.u8(0);
        src.varint(ser_767::INT);
        src.varint(7);
        // idx 2 OPTIONAL_COMPONENT (valid base Entity field -> kept)
        src.u8(2);
        src.varint(ser_767::OPTIONAL_COMPONENT);
        src.bool(false);
        // idx 15 INT (modded entity subclass index >= 8 -> stripped)
        src.u8(15);
        src.varint(ser_767::INT);
        src.varint(42);
        src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777_with_placeholder(
            &src.data, None, true, &remap, &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 99);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), ser_777::BYTE);
        assert_eq!(r.i8().unwrap(), 0x20);
        assert_eq!(r.u8().unwrap(), 2);
        assert_eq!(r.varint().unwrap(), ser_777::OPTIONAL_COMPONENT);
        assert!(!r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // Unknown serializer logs diagnostic once.
        crate::diag::reset_key("unknown_entity_data_serializer", "unknown:serializer_77");
        let mut bad_ser = Writer::new();
        bad_ser.varint(100);
        bad_ser.u8(5);
        bad_ser.varint(77);
        bad_ser.u8(0);
        bad_ser.u8(END_OF_DATA);
        let _ = translate_set_entity_data_767_to_777(&bad_ser.data, None, &remap, &reg).unwrap();
        assert_eq!(
            crate::diag::count("unknown_entity_data_serializer", "unknown:serializer_77"),
            1
        );

        // Unknown particle truncates and increments diagnostic counter.
        crate::diag::reset_key("entity_data_particle_truncated", "particle_101");
        let mut bad_p = Writer::new();
        bad_p.varint(101);
        bad_p.u8(10);
        bad_p.varint(ser_767::PARTICLE);
        bad_p.varint(9999);
        bad_p.u8(END_OF_DATA);
        let _ = translate_set_entity_data_767_to_777(&bad_p.data, None, &remap, &reg).unwrap();
        assert_eq!(
            crate::diag::count("entity_data_particle_truncated", "particle_101"),
            1
        );
    }

    #[test]
    fn remaps_villager_data_and_drops_out_of_range_painting_variant() {
        let mut remap = RemapTable::new();
        remap.record_villager_type(50, "mymod:sky".into());
        remap.record_villager_profession(60, "minecraft:librarian".into());
        remap.record_synced_registry(
            "minecraft:painting_variant",
            vec!["minecraft:kebab".into(), "minecraft:aztec".into()],
        );
        let reg = BridgeRegistry::default();

        let mut src = Writer::new();
        src.varint(12);
        // VILLAGER_DATA: unknown modded type 50 -> plains(2), shifted librarian 60 -> 9, level 3.
        src.u8(18);
        src.varint(ser_767::VILLAGER_DATA);
        src.varint(50);
        src.varint(60);
        src.varint(3);
        // Out-of-range painting variant holder (5 > synced len 2) -> dropped.
        src.u8(8);
        src.varint(ser_767::PAINTING_VARIANT);
        src.varint(5);
        src.u8(END_OF_DATA);

        // Entity type 113 = minecraft:villager (AgeableMob: 767 slot 18 -> 777 slot 19 VILLAGER_DATA).
        let out = translate_set_entity_data_767_to_777(&src.data, Some(113), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 12);
        assert_eq!(r.u8().unwrap(), 19);
        assert_eq!(r.varint().unwrap(), ser_777::VILLAGER_DATA);
        assert_eq!(r.varint().unwrap(), 2); // plains fallback
        assert_eq!(
            r.varint().unwrap(),
            crate::vanilla_registries::vanilla_villager_profession_name_to_777("minecraft:librarian")
                .unwrap()
        );
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn villager_data_fallbacks_respect_runtime_registry_overrides() {
        let _guard = crate::vanilla_registries::RuntimeRegistriesTestGuard::new();
        diag::reset_key("villager_data_fallback", "type:mymod:sky");
        diag::reset_key("villager_data_fallback", "profession:mymod:alchemist");
        let json = r#"{
            "minecraft:villager_type": { "entries": { "minecraft:plains": { "protocol_id": 5 } } },
            "minecraft:villager_profession": { "entries": { "minecraft:none": { "protocol_id": 4 } } }
        }"#;
        crate::api::load_sunrise_registries_json_str(json).expect("valid registries json");

        let mut remap = RemapTable::new();
        remap.record_villager_type(50, "mymod:sky".into());
        remap.record_villager_profession(60, "mymod:alchemist".into());
        let reg = BridgeRegistry::default();

        let mut src = Writer::new();
        src.varint(19);
        src.u8(18);
        src.varint(ser_767::VILLAGER_DATA);
        src.varint(50);
        src.varint(60);
        src.varint(2);
        src.u8(END_OF_DATA);

        // Entity type 113 = minecraft:villager (AgeableMob: 767 slot 18 -> 777 slot 19 VILLAGER_DATA).
        let out = translate_set_entity_data_767_to_777(&src.data, Some(113), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 19);
        assert_eq!(r.u8().unwrap(), 19);
        assert_eq!(r.varint().unwrap(), ser_777::VILLAGER_DATA);
        assert_eq!(r.varint().unwrap(), 5); // runtime plains
        assert_eq!(r.varint().unwrap(), 4); // runtime none
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
        assert!(diag::count("villager_data_fallback", "type:mymod:sky") >= 1);
        assert!(diag::count("villager_data_fallback", "profession:mymod:alchemist") >= 1);
    }

    #[test]
    fn serializer_decoder_and_particle_decoder_preserve_trailing_metadata() {
        let mut remap = RemapTable::new();
        remap.record_entity_data_serializer(42, "mymod:vec2".into());
        remap.record_particle(200, "mymod:spark".into());

        let mut reg = BridgeRegistry::new();
        reg.register_entity_data_serializer_decoder(
            "mymod".into(),
            std::sync::Arc::new(|name, rest| {
                (name == "mymod:vec2" && rest.len() >= 2).then(|| {
                    crate::api::DecodedEntityDataSerializer::skip(2)
                })
            }),
        );
        reg.register_particle_option_decoder(
            "mymod".into(),
            std::sync::Arc::new(|name, rest| {
                (name == "mymod:spark" && rest.len() >= 3)
                    .then(|| crate::api::DecodedParticle::skip(3))
            }),
        );

        let mut src = Writer::new();
        src.varint(77); // entity_id
        // Modded serializer 42 (2-byte payload).
        src.u8(12);
        src.varint(42);
        src.bytes(&[0xAA, 0xBB]);
        // Modded particle 200 inside PARTICLE serializer (3-byte option payload).
        src.u8(10);
        src.varint(ser_767::PARTICLE);
        src.varint(200);
        src.bytes(&[0x11, 0x22, 0x33]);
        // Trailing vanilla entries (flags + no_gravity) must survive!
        src.u8(0);
        src.varint(ser_767::BYTE);
        src.i8(0x20);
        src.u8(5);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(END_OF_DATA);

        // Entity type 1 = minecraft:area_effect_cloud (slot 10 is PARTICLE).
        let out = translate_set_entity_data_767_to_777(&src.data, Some(1), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 77);
        // Particle fallback (poof) survived.
        assert_eq!(r.u8().unwrap(), 10);
        assert_eq!(r.varint().unwrap(), ser_777::PARTICLE);
        let _poof_id = r.varint().unwrap();
        // Trailing vanilla flags and no_gravity survived intact.
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), ser_777::BYTE);
        assert_eq!(r.i8().unwrap(), 0x20);
        assert_eq!(r.u8().unwrap(), 5);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn entity_metadata_translator_overrides_placeholder_and_drops_entry() {
        let mut remap = RemapTable::new();
        remap.record_entity(200, "mymod:drone".into());

        let mut reg = BridgeRegistry::new();
        reg.register_entity_metadata_translator(
            "mymod".into(),
            std::sync::Arc::new(|ctx| {
                if ctx.entity_resource_id == Some("mymod:drone") && ctx.is_placeholder {
                    match ctx.index_767 {
                        9 => EntityMetadataAction::Replace(vec![EntityMetadataEntry777::new(
                            3,
                            ser_777::BOOLEAN,
                            vec![1],
                        )]),
                        0 => EntityMetadataAction::Drop,
                        _ => EntityMetadataAction::Default,
                    }
                } else {
                    EntityMetadataAction::Default
                }
            }),
        );

        let mut src = Writer::new();
        src.varint(88);
        src.u8(0); // dropped by hook
        src.varint(ser_767::BYTE);
        src.i8(1);
        src.u8(9); // normally stripped on placeholder, overridden by hook to index 3 bool=true
        src.varint(ser_767::INT);
        src.varint(123);
        src.u8(5); // default kept
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777_with_placeholder(
            &src.data,
            Some(200),
            true,
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 88);
        assert_eq!(r.u8().unwrap(), 3);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), 5);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn horizon_779_shifts_zombie_villager_indices_19_to_21() {
        assert_eq!(
            crate::vanilla_registries::vanilla_entity_767_name(entity_767::ZOMBIE_VILLAGER),
            Some("minecraft:zombie_villager")
        );
        let reg = BridgeRegistry::new();
        let mut src = Writer::new();
        src.varint(7);
        // 19: converting (Bool), 20: villager_data (VillagerData), 21: flag (Bool)
        src.u8(19);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(20);
        src.varint(ser_767::VILLAGER_DATA);
        src.varint(2); // plains
        src.varint(0); // none
        src.varint(1); // level
        src.u8(21);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(END_OF_DATA);

        let remap_777 = RemapTable::new_for_target(TargetKind::Sunrise777);
        let out_777 = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::ZOMBIE_VILLAGER),
            &remap_777,
            &reg,
        )
        .unwrap();
        let mut r777 = Reader::new(&out_777);
        assert_eq!(r777.varint().unwrap(), 7);
        assert_eq!(r777.u8().unwrap(), 19);
        assert_eq!(r777.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r777.bool().unwrap());
        assert_eq!(r777.u8().unwrap(), 20);
        assert_eq!(r777.varint().unwrap(), ser_777::VILLAGER_DATA);
        let _ = (r777.varint().unwrap(), r777.varint().unwrap(), r777.varint().unwrap());
        assert_eq!(r777.u8().unwrap(), 21);
        assert_eq!(r777.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r777.bool().unwrap());
        assert_eq!(r777.u8().unwrap(), END_OF_DATA);

        let remap_779 = RemapTable::new_for_target(TargetKind::Horizon779);
        let out_779 = translate_set_entity_data_767_to_777(
            &src.data,
            Some(entity_767::ZOMBIE_VILLAGER),
            &remap_779,
            &reg,
        )
        .unwrap();
        let mut r779 = Reader::new(&out_779);
        assert_eq!(r779.varint().unwrap(), 7);
        assert_eq!(r779.u8().unwrap(), 20);
        assert_eq!(r779.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r779.bool().unwrap());
        assert_eq!(r779.u8().unwrap(), 21);
        assert_eq!(r779.varint().unwrap(), ser_777::VILLAGER_DATA);
        let _ = (r779.varint().unwrap(), r779.varint().unwrap(), r779.varint().unwrap());
        assert_eq!(r779.u8().unwrap(), 22);
        assert_eq!(r779.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r779.bool().unwrap());
        assert_eq!(r779.u8().unwrap(), END_OF_DATA);
    }
    #[test]
    fn resolves_shifted_vanilla_entity_wire_ids_before_classify_entry() {
        let mut remap = RemapTable::new();
        remap.record_entity(200, "minecraft:player".to_string());
        remap.record_entity(201, "minecraft:wolf".to_string());
        let reg = BridgeRegistry::default();

        // Shifted minecraft:player (wire id 200): absorption 15->17, main hand 18->15(HUMANOID_ARM).
        let mut player_src = Writer::new();
        player_src.varint(1);
        player_src.u8(15);
        player_src.varint(ser_767::FLOAT);
        player_src.f32(2.5);
        player_src.u8(18);
        player_src.varint(ser_767::BYTE);
        player_src.i8(1);
        player_src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777(&player_src.data, Some(200), &remap, &reg)
            .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.u8().unwrap(), 17);
        assert_eq!(r.varint().unwrap(), ser_777::FLOAT);
        assert_eq!(r.f32().unwrap(), 2.5);
        assert_eq!(r.u8().unwrap(), 15);
        assert_eq!(r.varint().unwrap(), ser_777::HUMANOID_ARM);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);

        // Shifted minecraft:wolf (wire id 201): anger time 21(INT)->22(LONG) when calm.
        let mut wolf_src = Writer::new();
        wolf_src.varint(2);
        wolf_src.u8(21);
        wolf_src.varint(ser_767::INT);
        wolf_src.varint(0);
        wolf_src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777(&wolf_src.data, Some(201), &remap, &reg)
            .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(r.u8().unwrap(), 22);
        assert_eq!(r.varint().unwrap(), ser_777::LONG);
        assert_eq!(r.varlong().unwrap(), -1);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
    }

    #[test]
    fn drops_mismatched_serializer_and_out_of_range_slot_against_777_schema() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        // On minecraft:player (len 21):
        // - index 0 with INT (mismatches expected BYTE=0) -> dropped
        // - index 25 with BOOLEAN (out of range for len 21, e.g. Mixin-injected slot) -> dropped
        // - index 9 with FLOAT (LivingEntity health, valid!) -> preserved
        let mut src = Writer::new();
        src.varint(5);
        src.u8(0);
        src.varint(ser_767::INT);
        src.varint(999);
        src.u8(25);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(9);
        src.varint(ser_767::FLOAT);
        src.f32(20.0);
        src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777(
            &src.data,
            Some(ENTITY_767_PLAYER),
            &remap,
            &reg,
        )
        .unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 5);
        assert_eq!(r.u8().unwrap(), 9);
        assert_eq!(r.varint().unwrap(), ser_777::FLOAT);
        assert_eq!(r.f32().unwrap(), 20.0);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }


    #[test]
    fn validates_post_1_21_1_minecraft_entities_against_full_777_schema() {
        let mut remap = RemapTable::new();
        remap.record_entity(200, "minecraft:happy_ghast".to_string());
        remap.record_entity(201, "minecraft:creaking".to_string());
        let reg = BridgeRegistry::default();

        // minecraft:happy_ghast (777 schema len 20: AGEABLE_BOOL2, slot 18=BOOL, 19=BOOL).
        // Send valid slot 0 (BYTE), valid slot 18 (BOOL), mismatched slot 19 (INT), and OOB slot 20 (BOOL).
        let mut src = Writer::new();
        src.varint(400);
        src.u8(0);
        src.varint(ser_767::BYTE);
        src.i8(0x20);
        src.u8(18);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(19);
        src.varint(ser_767::INT);
        src.varint(7);
        src.u8(20);
        src.varint(ser_767::BOOLEAN);
        src.bool(false);
        src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777(&src.data, Some(200), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 400);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), ser_777::BYTE);
        assert_eq!(r.i8().unwrap(), 0x20);
        assert_eq!(r.u8().unwrap(), 18);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);

        // minecraft:creaking (777 schema: [..16.. , 8, 8, 8, 11], len 20).
        // Slot 19 is OPTIONAL_BLOCK_POS (11); send INT at 19 -> must drop.
        let mut src = Writer::new();
        src.varint(401);
        src.u8(16);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        src.u8(19);
        src.varint(ser_767::INT);
        src.varint(123);
        src.u8(END_OF_DATA);
        let out = translate_set_entity_data_767_to_777(&src.data, Some(201), &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 401);
        assert_eq!(r.u8().unwrap(), 16);
        assert_eq!(r.varint().unwrap(), ser_777::BOOLEAN);
        assert!(r.bool().unwrap());
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn unknown_entity_clamps_fail_closed_to_base_entity_schema() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::default();

        let mut src = Writer::new();
        src.varint(500);
        // Valid base slot 0 (BYTE) -> kept.
        src.u8(0);
        src.varint(ser_767::BYTE);
        src.i8(0x01);
        // Mismatched base slot 1 (expected INT, sent BOOLEAN) -> dropped.
        src.u8(1);
        src.varint(ser_767::BOOLEAN);
        src.bool(true);
        // Out-of-range slot 8 (ITEM_STACK) -> dropped (clamped to 0..=7).
        src.u8(8);
        src.varint(ser_767::ITEM_STACK);
        src.varint(0);
        src.u8(END_OF_DATA);

        let out = translate_set_entity_data_767_to_777(&src.data, None, &remap, &reg).unwrap();
        let mut r = Reader::new(&out);
        assert_eq!(r.varint().unwrap(), 500);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), ser_777::BYTE);
        assert_eq!(r.i8().unwrap(), 0x01);
        assert_eq!(r.u8().unwrap(), END_OF_DATA);
        assert_eq!(r.remaining(), 0);
    }

}
