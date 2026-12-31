//! Full `ItemStack` / `DataComponentPatch` wire codec (`767 <-> 777`).
//!
//! Translates NeoForge `1.21.1` (protocol `767`) slots and all 57 vanilla data
//! components (`0..=56`) into Sunrise `26.3` (protocol `777`) wire format, plus
//! helpers for `ItemStackTemplate`, `HashedSlot`, and `DelimitedSlot`.
//!
//! Wire quirks verified directly against MC `1.21.1` `server.jar` (`javap`)
//! and Sunrise `26.3` (`sunrise-protocol/src/item.rs`, `skip.rs`, `hash/`):
//! - `food` (`20`) splits into `FOOD` (`23`), `CONSUMABLE` (`24`), and optional
//!   `USE_REMAINDER` (`25`); in 767 `using_converts_to` is `Option<NonEmptyItemStack>`
//!   and `effects` are `List<(MobEffectInstance, f32 probability)>`.
//! - `potion_contents` (`31 -> 53`) has no `custom_name` in 767; 777 appends
//!   `custom_name: Option<String>` (`false`).
//! - `trim` (`35 -> 58`) direct `TrimMaterial` includes `item_model_index: f32`
//!   and `override_armor_assets` in 767, dropped in 777 (`palette_id`, `description`).
//! - `fire_resistant` (`21`) maps to `DAMAGE_RESISTANT` (`27`) with holder-set
//!   tag `"minecraft:is_fire"` (no `#` prefix on the wire).
//! - `entity_data` (`37 -> 60`), `block_entity_data` (`39 -> 62`), and `bees`
//!   (`54 -> 79`) wrap compounds in `TypedEntityData` (`type_id: VarInt` + NBT
//!   with `"id"` stripped).
//! - `charged_projectiles` (`29 -> 51`), `bundle_contents` (`30 -> 52`), and
//!   `container` (`52 -> 77`) convert `Slot` to `ItemStackTemplate` (`item, count, patch`).
//!   `container` elements are `Option<ItemStackTemplate>` in 777.
//! - `pot_decorations` (`51 -> 76`) converts variable-length `List<ItemId>` to
//!   4 fixed `Option<ItemStackTemplate>` slots (`back, left, right, front`).
//! - `show_in_tooltip: false`, `hide_tooltip` (`15`), and `hide_additional_tooltip`
//!   (`14`) fold into a single synthesized `TOOLTIP_DISPLAY` (`18`) component.
//! - Unknown/modded component IDs (`>= 57`) drain the remaining buffer, preserve
//!   already-decoded components, and report `synced = false` so callers never hit
//!   fatal `UnexpectedEof`.

use std::collections::{BTreeMap, HashSet};

use crate::api::{BridgeRegistry, EquippableSlot};
use crate::diag;
use crate::remap::{ItemRemapOutcome, RemapTable};
use crate::target::TargetKind;
use crate::translate::{item_hash, text, v779_ids};
use crate::vanilla_registries::{
    vanilla_block_entity_type_name_to_777, vanilla_entity_name_to_777,
};
use crate::wire::{read_nbt_raw, read_nbt_value, write_nbt_value, NbtValue, Reader, WireError, WireResult, Writer};

/// Map a canonical Sunrise `777` `minecraft:data_component_type` ID to the target wire ID.
#[inline]
pub(crate) fn wire_component_id_up(id_777: i32, target: TargetKind) -> i32 {
    if target.is_horizon_779() {
        v779_ids::data_component_up(id_777)
    } else {
        id_777
    }
}

/// Map a target wire `minecraft:data_component_type` ID back to canonical Sunrise `777`.
/// Returns `None` for Horizon `779`-only component ID `45`.
#[inline]
pub(crate) fn wire_component_id_down(wire_id: i32, target: TargetKind) -> Option<i32> {
    if target.is_horizon_779() {
        if wire_id == 45 {
            None
        } else {
            Some(v779_ids::data_component_down(wire_id))
        }
    } else {
        Some(wire_id)
    }
}

/// Maximum nesting depth for recursive item containers (`use_remainder`,
/// `charged_projectiles`, `bundle_contents`, `container`, hidden mob effects).
const MAX_SLOT_DEPTH: usize = 16;

/// Sunrise `26.3` (`777`) `minecraft:data_component_type` IDs (`sunrise-world/src/component_value/component.rs`).
pub mod id_777 {
    pub const CUSTOM_DATA: i32 = 0;
    pub const MAX_STACK_SIZE: i32 = 1;
    pub const MAX_DAMAGE: i32 = 2;
    pub const DAMAGE: i32 = 3;
    pub const UNBREAKABLE: i32 = 4;
    pub const CUSTOM_NAME: i32 = 6;
    pub const ITEM_NAME: i32 = 9;
    pub const LORE: i32 = 11;
    pub const RARITY: i32 = 12;
    pub const ENCHANTMENTS: i32 = 13;
    pub const CAN_PLACE_ON: i32 = 14;
    pub const CAN_BREAK: i32 = 15;
    pub const ATTRIBUTE_MODIFIERS: i32 = 16;
    pub const CUSTOM_MODEL_DATA: i32 = 17;
    pub const TOOLTIP_DISPLAY: i32 = 18;
    pub const REPAIR_COST: i32 = 19;
    pub const CREATIVE_SLOT_LOCK: i32 = 20;
    pub const ENCHANTMENT_GLINT_OVERRIDE: i32 = 21;
    pub const INTANGIBLE_PROJECTILE: i32 = 22;
    pub const FOOD: i32 = 23;
    pub const CONSUMABLE: i32 = 24;
    pub const USE_REMAINDER: i32 = 25;
    pub const DAMAGE_RESISTANT: i32 = 27;
    pub const TOOL: i32 = 28;
    pub const EQUIPPABLE: i32 = 32;
    pub const STORED_ENCHANTMENTS: i32 = 45;
    pub const DYED_COLOR: i32 = 47;
    pub const MAP_ID: i32 = 48;
    pub const MAP_DECORATIONS: i32 = 49;
    pub const MAP_POST_PROCESSING: i32 = 50;
    pub const CHARGED_PROJECTILES: i32 = 51;
    pub const BUNDLE_CONTENTS: i32 = 52;
    pub const POTION_CONTENTS: i32 = 53;
    pub const SUSPICIOUS_STEW_EFFECTS: i32 = 55;
    pub const WRITABLE_BOOK_CONTENT: i32 = 56;
    pub const WRITTEN_BOOK_CONTENT: i32 = 57;
    pub const TRIM: i32 = 58;
    pub const DEBUG_STICK_STATE: i32 = 59;
    pub const ENTITY_DATA: i32 = 60;
    pub const BUCKET_ENTITY_DATA: i32 = 61;
    pub const BLOCK_ENTITY_DATA: i32 = 62;
    pub const INSTRUMENT: i32 = 63;
    pub const OMINOUS_BOTTLE_AMPLIFIER: i32 = 65;
    pub const JUKEBOX_PLAYABLE: i32 = 66;
    pub const RECIPES: i32 = 68;
    pub const LODESTONE_TRACKER: i32 = 69;
    pub const FIREWORK_EXPLOSION: i32 = 70;
    pub const FIREWORKS: i32 = 71;
    pub const PROFILE: i32 = 72;
    pub const NOTE_BLOCK_SOUND: i32 = 73;
    pub const BANNER_PATTERNS: i32 = 74;
    pub const BASE_COLOR: i32 = 75;
    pub const POT_DECORATIONS: i32 = 76;
    pub const CONTAINER: i32 = 77;
    pub const BLOCK_STATE: i32 = 78;
    pub const BEES: i32 = 79;
    pub const LOCK: i32 = 81;
    pub const CONTAINER_LOOT: i32 = 82;
    pub const TROPICAL_FISH_PATTERN: i32 = 95;
    pub const PAINTING_VARIANT: i32 = 109;
}

/// Official Mojang `25w04a` list of 777 component IDs formerly hidden by `hide_additional_tooltip`.
const HIDE_ADDITIONAL_TOOLTIP_777_IDS: &[i32] = &[
    id_777::BANNER_PATTERNS,
    id_777::BEES,
    id_777::BLOCK_ENTITY_DATA,
    id_777::BLOCK_STATE,
    id_777::BUNDLE_CONTENTS,
    id_777::CHARGED_PROJECTILES,
    id_777::CONTAINER,
    id_777::CONTAINER_LOOT,
    id_777::FIREWORK_EXPLOSION,
    id_777::FIREWORKS,
    id_777::INSTRUMENT,
    id_777::MAP_ID,
    id_777::PAINTING_VARIANT,
    id_777::POT_DECORATIONS,
    id_777::POTION_CONTENTS,
    id_777::TROPICAL_FISH_PATTERN,
    id_777::WRITTEN_BOOK_CONTENT,
];

/// Metadata returned by [`translate_slot_767_to_777_with_meta`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslatedSlot {
    /// Exact bytes read from the 767 stream if `synced`, or `[0]` (empty slot) if unaligned.
    pub raw_767: Vec<u8>,
    /// Exact bytes written to the 777/779 stream for defense-in-depth cache preservation.
    pub raw_777: Vec<u8>,
    /// `(item_id_777, count)` for non-empty items, or `None` for empty/air slots.
    pub item_777: Option<(i32, i32)>,
    /// `true` if the reader remained aligned at the next slot boundary.
    pub synced: bool,
    /// Persistent `777` component patch fingerprint for `HashedSlot` disambiguation.
    pub fingerprint: item_hash::ComponentFingerprint,
}

/// Parsed `HashedStack` sent by a Sunrise `777` client (e.g. `CONTAINER_CLICK`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub struct HashedSlot777 {
    pub item_id_777: i32,
    pub count: i32,
    pub added_hashes: Vec<(i32, i32)>,
    pub removed: Vec<i32>,
}

/// Map a vanilla `1.21.1` (`767`) `minecraft:data_component_type` ID to its Sunrise `26.3` (`777`) ID.
///
/// Returns `None` for removed/synthetic-only IDs (`hide_additional_tooltip`, `hide_tooltip`,
/// `map_color`) and unknown/modded component IDs (`>= 57`).
pub fn map_component_id_767_to_777(id_767: i32) -> Option<i32> {
    match id_767 {
        0 => Some(id_777::CUSTOM_DATA),
        1 => Some(id_777::MAX_STACK_SIZE),
        2 => Some(id_777::MAX_DAMAGE),
        3 => Some(id_777::DAMAGE),
        4 => Some(id_777::UNBREAKABLE),
        5 => Some(id_777::CUSTOM_NAME),
        6 => Some(id_777::ITEM_NAME),
        7 => Some(id_777::LORE),
        8 => Some(id_777::RARITY),
        9 => Some(id_777::ENCHANTMENTS),
        10 => Some(id_777::CAN_PLACE_ON),
        11 => Some(id_777::CAN_BREAK),
        12 => Some(id_777::ATTRIBUTE_MODIFIERS),
        13 => Some(id_777::CUSTOM_MODEL_DATA),
        14 | 15 => None, // hide_additional_tooltip / hide_tooltip fold into tooltip_display
        16 => Some(id_777::REPAIR_COST),
        17 => Some(id_777::CREATIVE_SLOT_LOCK),
        18 => Some(id_777::ENCHANTMENT_GLINT_OVERRIDE),
        19 => Some(id_777::INTANGIBLE_PROJECTILE),
        20 => Some(id_777::FOOD),
        21 => Some(id_777::DAMAGE_RESISTANT), // fire_resistant -> damage_resistant(#is_fire)
        22 => Some(id_777::TOOL),
        23 => Some(id_777::STORED_ENCHANTMENTS),
        24 => Some(id_777::DYED_COLOR),
        25 => None, // map_color dropped
        26 => Some(id_777::MAP_ID),
        27 => Some(id_777::MAP_DECORATIONS),
        28 => Some(id_777::MAP_POST_PROCESSING),
        29 => Some(id_777::CHARGED_PROJECTILES),
        30 => Some(id_777::BUNDLE_CONTENTS),
        31 => Some(id_777::POTION_CONTENTS),
        32 => Some(id_777::SUSPICIOUS_STEW_EFFECTS),
        33 => Some(id_777::WRITABLE_BOOK_CONTENT),
        34 => Some(id_777::WRITTEN_BOOK_CONTENT),
        35 => Some(id_777::TRIM),
        36 => Some(id_777::DEBUG_STICK_STATE),
        37 => Some(id_777::ENTITY_DATA),
        38 => Some(id_777::BUCKET_ENTITY_DATA),
        39 => Some(id_777::BLOCK_ENTITY_DATA),
        40 => Some(id_777::INSTRUMENT),
        41 => Some(id_777::OMINOUS_BOTTLE_AMPLIFIER),
        42 => Some(id_777::JUKEBOX_PLAYABLE),
        43 => Some(id_777::RECIPES),
        44 => Some(id_777::LODESTONE_TRACKER),
        45 => Some(id_777::FIREWORK_EXPLOSION),
        46 => Some(id_777::FIREWORKS),
        47 => Some(id_777::PROFILE),
        48 => Some(id_777::NOTE_BLOCK_SOUND),
        49 => Some(id_777::BANNER_PATTERNS),
        50 => Some(id_777::BASE_COLOR),
        51 => Some(id_777::POT_DECORATIONS),
        52 => Some(id_777::CONTAINER),
        53 => Some(id_777::BLOCK_STATE),
        54 => Some(id_777::BEES),
        55 => Some(id_777::LOCK),
        56 => Some(id_777::CONTAINER_LOOT),
        _ => None,
    }
}

const BRIDGE_SIG_NBT_KEY: &str = "__nf_bridge_sig";

/// Hash a `767` wire `ItemStack` without its leading `count` VarInt (FNV-1a 64-bit + SplitMix64)
/// so identical stacks with different counts share a signature while differing stripped modded
/// components produce distinct identities.
fn hash_767_stack_identity(raw_767: &[u8]) -> Option<i64> {
    let mut r = Reader::new(raw_767);
    let _count = r.varint().ok()?;
    let body = r.rest();
    if body.is_empty() {
        return None;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in body {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    Some(h as i64)
}

fn embed_bridge_signature_in_custom_data(
    added: &mut Vec<(i32, Vec<u8>)>,
    removed: &mut Vec<i32>,
    sig: i64,
) {
    let mut map = if let Some((_, existing)) = added.iter().find(|(k, _)| *k == id_777::CUSTOM_DATA)
    {
        let mut r = Reader::new(existing);
        match read_nbt_value(&mut r) {
            Ok(NbtValue::Compound(m)) if r.remaining() == 0 => m,
            _ => return,
        }
    } else {
        BTreeMap::new()
    };
    removed.retain(|&id| id != id_777::CUSTOM_DATA);
    map.insert(BRIDGE_SIG_NBT_KEY.to_owned(), NbtValue::Long(sig));
    let mut w = Writer::new();
    write_nbt_value(&mut w, &NbtValue::Compound(map));
    upsert_component(added, id_777::CUSTOM_DATA, w.data);
}

/// Translate one `767` `ItemStack.OPTIONAL_STREAM_CODEC` slot into `777` format.
///
/// Returns `Ok(true)` if the reader remains aligned at the next slot boundary, or `Ok(false)`
/// if an unknown/modded component forced draining the remaining buffer.
pub fn translate_slot_767_to_777(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<bool> {
    Ok(translate_slot_767_to_777_inner(r, w, remap, registry, false)?.synced)
}

/// Translate one `767` optional slot into `777` format and capture slot metadata for caching.
///
/// When modded components are stripped while staying aligned, embeds a count-independent
/// `__nf_bridge_sig` tag inside `CUSTOM_DATA` so distinct stacks (e.g. backpacks with different
/// `storage_uuid`s) remain distinguishable during Survival clicks and Creative moves.
pub fn translate_slot_767_to_777_with_meta(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<TranslatedSlot> {
    translate_slot_767_to_777_inner(r, w, remap, registry, true)
}

fn translate_slot_767_to_777_inner(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    embed_stripped_identity: bool,
) -> WireResult<TranslatedSlot> {
    let start_rest = r.rest();
    let out_start = w.data.len();
    let count = r.varint()?;
    if count <= 0 {
        w.varint(0);
        let consumed = start_rest.len() - r.remaining();
        return Ok(TranslatedSlot {
            raw_767: start_rest[..consumed].to_vec(),
            raw_777: w.data[out_start..].to_vec(),
            item_777: None,
            synced: true,
            fingerprint: item_hash::ComponentFingerprint::empty(),
        });
    }
    let item_id = r.varint()?;
    let outcome = remap.remap_item_detailed(item_id, registry);
    let (mut added, mut removed, synced, stripped_modded) =
        translate_patch_767_to_777(r, remap, registry, 0)?;

    // Capture raw 767 bytes BEFORE synthesizing display/equippable metadata or bridge signature.
    let raw_767 = if synced {
        let consumed = start_rest.len() - r.remaining();
        start_rest[..consumed].to_vec()
    } else {
        vec![0]
    };

    apply_mapped_item_metadata(&outcome, &mut added, remap);
    if embed_stripped_identity && synced && stripped_modded {
        if let Some(sig) = hash_767_stack_identity(&raw_767) {
            embed_bridge_signature_in_custom_data(&mut added, &mut removed, sig);
        }
    }
    // Compute fingerprint AFTER synthesizing metadata/signature so it matches what Sunrise/Horizon hashes back.
    let fingerprint = item_hash::fingerprint_777_patch(&added, &removed, remap);

    w.varint(count);
    w.varint(outcome.item_id_777);
    write_patch_for_target(w, &added, &removed, remap.target);

    Ok(TranslatedSlot {
        raw_767,
        raw_777: w.data[out_start..].to_vec(),
        item_777: Some((outcome.item_id_777, count)),
        synced,
        fingerprint,
    })
}

/// Translate a non-empty `767` `ItemStack` (`count, item, patch`) into a `777`/`779`
/// `ItemStackTemplate` (`item, count, patch`).
#[allow(dead_code)]
pub fn translate_slot_to_template_767_to_777(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<bool> {
    Ok(translate_slot_to_template_inner(r, w, remap, registry, 0)?.0)
}

fn translate_slot_to_template_inner(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> WireResult<(bool, bool)> {
    if depth >= MAX_SLOT_DEPTH {
        diag::warn_once(
            "slot_depth_exceeded",
            "item_stack_template",
            &format!(
                "nested ItemStackTemplate depth reached MAX_SLOT_DEPTH ({MAX_SLOT_DEPTH}); truncating item patch"
            ),
        );
        let _ = r.take_rest();
        return Ok((false, false));
    }
    let count = r.varint()?;
    if count <= 0 {
        return Err(WireError::LimitExceeded(
            "empty item cannot be encoded as ItemStackTemplate",
        ));
    }
    let item_id = r.varint()?;
    let outcome = remap.remap_item_detailed(item_id, registry);
    let (mut added, removed, synced, inner_stripped) =
        translate_patch_767_to_777(r, remap, registry, depth)?;
    apply_mapped_item_metadata(&outcome, &mut added, remap);

    w.varint(outcome.item_id_777);
    w.varint(count);
    write_patch_for_target(w, &added, &removed, remap.target);
    Ok((synced, inner_stripped || outcome.mapped_item.is_some()))
}

/// Decode a `777`/`779` `HashedStack` (`Option<HashedSlot>`), deduplicating keys per `HashedPatchMap`.
#[allow(dead_code)]
pub fn read_hashed_slot_777(r: &mut Reader<'_>) -> WireResult<Option<HashedSlot777>> {
    if !r.bool()? {
        return Ok(None);
    }
    let item_id_777 = r.varint()?;
    let count = r.varint()?;
    let added_len = r.count(256)?;
    let mut added_hashes: Vec<(i32, i32)> = Vec::with_capacity(added_len);
    for _ in 0..added_len {
        let id = r.varint()?;
        let hash = r.i32()?;
        if let Some((_, prev)) = added_hashes.iter_mut().find(|(k, _)| *k == id) {
            *prev = hash;
        } else {
            added_hashes.push((id, hash));
        }
    }
    let removed_len = r.count(256)?;
    let mut removed: Vec<i32> = Vec::with_capacity(removed_len);
    for _ in 0..removed_len {
        let id = r.varint()?;
        if !removed.contains(&id) {
            removed.push(id);
        }
    }
    Ok(Some(HashedSlot777 {
        item_id_777,
        count,
        added_hashes,
        removed,
    }))
}

/// Parsed Sunrise `777` / Horizon `779` `DelimitedSlot` used by `SET_CREATIVE_MODE_SLOT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDelimitedSlot777 {
    pub count: i32,
    pub item_id_777: i32,
    pub fingerprint: item_hash::ComponentFingerprint,
    /// Fallback `767` wire slot bytes produced by direct `777 -> 767` translation.
    pub fallback_767: Vec<u8>,
    /// Exact `777` non-delimited `Slot` wire bytes for caching if this is a freshly spawned item.
    pub raw_777: Vec<u8>,
}

/// Parse a Sunrise `777` or Horizon `779` `DelimitedSlot` (`ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`)
/// into its identity, persistent component fingerprint, non-delimited `777` bytes, and direct `767` fallback.
///
/// Returns `Ok(None)` for empty slots (`count <= 0`).
pub fn parse_delimited_slot_777_to_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    _registry: &BridgeRegistry,
) -> WireResult<Option<ParsedDelimitedSlot777>> {
    let count = r.varint()?;
    if count <= 0 {
        return Ok(None);
    }
    let item_id_777 = r.varint()?;
    let positive = r.count(65536)?;
    let negative = r.count(65536)?;

    let mut all_added_777: Vec<(i32, Vec<u8>)> = Vec::with_capacity(positive.min(64));
    let mut raw_added: Vec<(i32, &[u8])> = Vec::with_capacity(positive.min(64));
    let mut removed_777: Vec<i32> = Vec::with_capacity(negative.min(64));
    let mut hidden_777: HashSet<i32> = HashSet::new();
    let mut hide_tooltip = false;

    for _ in 0..positive {
        let kind_wire = r.varint()?;
        let len = r.count(r.remaining())?;
        let data = r.bytes(len)?;
        let Some(kind_777) = wire_component_id_down(kind_wire, remap.target) else {
            continue;
        };
        upsert_component(&mut all_added_777, kind_777, data.to_vec());
        if kind_777 == id_777::TOOLTIP_DISPLAY {
            if let Ok((hide, hidden)) = parse_tooltip_display_777(data, remap.target) {
                hide_tooltip = hide;
                hidden_777.extend(hidden);
            }
        } else {
            raw_added.push((kind_777, data));
        }
    }
    for _ in 0..negative {
        let kind_wire = r.varint()?;
        if let Some(kind_777) = wire_component_id_down(kind_wire, remap.target) {
            if !removed_777.contains(&kind_777) {
                removed_777.push(kind_777);
            }
        }
    }

    let fingerprint = item_hash::fingerprint_777_patch(&all_added_777, &removed_777, remap);
    let mut w777 = Writer::with_capacity(16 + all_added_777.len() * 8);
    w777.varint(count);
    w777.varint(item_id_777);
    write_patch_for_target(&mut w777, &all_added_777, &removed_777, remap.target);

    let fallback_767 = match remap.remap_item_777_to_767(item_id_777) {
        Some(item_767) if item_767 > 0 => {
            let mut out_added: Vec<(i32, Vec<u8>)> = Vec::new();
            for (kind_777, data) in raw_added {
                let show = !hidden_777.contains(&kind_777);
                if let Some((id_767, bytes)) = translate_component_777_to_767(kind_777, data, show)
                {
                    upsert_component(&mut out_added, id_767, bytes);
                }
            }
            if hide_tooltip {
                upsert_component(&mut out_added, 15, Vec::new());
            }
            let mut w767 = Writer::with_capacity(16 + out_added.len() * 8);
            w767.varint(count);
            w767.varint(item_767);
            write_patch_raw(&mut w767, &out_added, &[]);
            w767.data
        }
        _ => vec![0],
    };

    Ok(Some(ParsedDelimitedSlot777 {
        count,
        item_id_777,
        fingerprint,
        fallback_767,
        raw_777: w777.data,
    }))
}

/// Translate a Sunrise `777` or Horizon `779` `DelimitedSlot` (`ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`,
/// used by `SET_CREATIVE_MODE_SLOT`) back to a MC `1.21.1` (`767`) optional slot.
///
/// Unknown components are safely skipped via their length prefix; unmappable items emit an empty slot (`0`).
#[allow(dead_code)]
pub fn translate_delimited_slot_777_to_767(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<()> {
    match parse_delimited_slot_777_to_767(r, remap, registry)? {
        Some(parsed) => w.bytes(&parsed.fallback_767),
        None => w.varint(0),
    }
    Ok(())
}

#[allow(dead_code)]
fn parse_tooltip_display_777(data: &[u8], target: TargetKind) -> WireResult<(bool, Vec<i32>)> {
    let mut r = Reader::new(data);
    let hide = r.bool()?;
    let n = r.count(r.remaining())?;
    let mut hidden = Vec::with_capacity(n.min(64));
    for _ in 0..n {
        let wire_id = r.varint()?;
        if let Some(id_777) = wire_component_id_down(wire_id, target) {
            hidden.push(id_777);
        }
    }
    Ok((hide, hidden))
}

#[allow(dead_code)]
fn translate_component_777_to_767(
    kind_777: i32,
    data: &[u8],
    show_in_tooltip: bool,
) -> Option<(i32, Vec<u8>)> {
    match kind_777 {
        id_777::CUSTOM_DATA => {
            let mut r = Reader::new(data);
            if let Ok(NbtValue::Compound(mut map)) = read_nbt_value(&mut r) {
                if r.remaining() == 0 && map.remove(BRIDGE_SIG_NBT_KEY).is_some() {
                    if map.is_empty() {
                        return None;
                    }
                    let mut w = Writer::new();
                    write_nbt_value(&mut w, &NbtValue::Compound(map));
                    return Some((0, w.data));
                }
            }
            Some((0, data.to_vec()))
        }
        id_777::MAX_STACK_SIZE => Some((1, data.to_vec())),
        id_777::MAX_DAMAGE => Some((2, data.to_vec())),
        id_777::DAMAGE => Some((3, data.to_vec())),
        id_777::UNBREAKABLE => Some((4, vec![u8::from(show_in_tooltip)])),
        id_777::CUSTOM_NAME => Some((5, data.to_vec())),
        id_777::ITEM_NAME => Some((6, data.to_vec())),
        id_777::LORE => Some((7, data.to_vec())),
        id_777::RARITY => Some((8, data.to_vec())),
        id_777::ENCHANTMENTS => {
            let mut out = data.to_vec();
            out.push(u8::from(show_in_tooltip));
            Some((9, out))
        }
        id_777::REPAIR_COST => Some((16, data.to_vec())),
        id_777::CREATIVE_SLOT_LOCK => Some((17, Vec::new())),
        id_777::ENCHANTMENT_GLINT_OVERRIDE => Some((18, data.to_vec())),
        id_777::INTANGIBLE_PROJECTILE => Some((19, data.to_vec())),
        id_777::STORED_ENCHANTMENTS => {
            let mut out = data.to_vec();
            out.push(u8::from(show_in_tooltip));
            Some((23, out))
        }
        id_777::DYED_COLOR => {
            let mut out = data.to_vec();
            out.push(u8::from(show_in_tooltip));
            Some((24, out))
        }
        id_777::MAP_ID => Some((26, data.to_vec())),
        id_777::MAP_DECORATIONS => Some((27, data.to_vec())),
        id_777::MAP_POST_PROCESSING => Some((28, data.to_vec())),
        id_777::SUSPICIOUS_STEW_EFFECTS => None, // effect IDs differ across 777 -> 767; skip for safety
        id_777::WRITABLE_BOOK_CONTENT => Some((33, data.to_vec())),
        id_777::WRITTEN_BOOK_CONTENT => Some((34, data.to_vec())),
        id_777::DEBUG_STICK_STATE => Some((36, data.to_vec())),
        id_777::BUCKET_ENTITY_DATA => Some((38, data.to_vec())),
        id_777::OMINOUS_BOTTLE_AMPLIFIER => Some((41, data.to_vec())),
        id_777::RECIPES => Some((43, data.to_vec())),
        id_777::LODESTONE_TRACKER => Some((44, data.to_vec())),
        id_777::FIREWORK_EXPLOSION => Some((45, data.to_vec())),
        id_777::FIREWORKS => Some((46, data.to_vec())),
        id_777::NOTE_BLOCK_SOUND => Some((48, data.to_vec())),
        id_777::BASE_COLOR => Some((50, data.to_vec())),
        id_777::BLOCK_STATE => Some((53, data.to_vec())),
        id_777::LOCK => Some((55, data.to_vec())),
        id_777::CONTAINER_LOOT => Some((56, data.to_vec())),
        _ => None,
    }
}

fn write_patch_raw(w: &mut Writer, added: &[(i32, Vec<u8>)], removed: &[i32]) {
    w.varint(added.len() as i32);
    w.varint(removed.len() as i32);
    for (id, data) in added {
        w.varint(*id);
        w.bytes(data);
    }
    for id in removed {
        w.varint(*id);
    }
}

fn write_patch_for_target(
    w: &mut Writer,
    added: &[(i32, Vec<u8>)],
    removed: &[i32],
    target: TargetKind,
) {
    w.varint(added.len() as i32);
    w.varint(removed.len() as i32);
    for (id, data) in added {
        w.varint(wire_component_id_up(*id, target));
        w.bytes(data);
    }
    for id in removed {
        w.varint(wire_component_id_up(*id, target));
    }
}

fn upsert_component(added: &mut Vec<(i32, Vec<u8>)>, id_777: i32, bytes: Vec<u8>) {
    if let Some((_, existing)) = added.iter_mut().find(|(k, _)| *k == id_777) {
        *existing = bytes;
    } else {
        added.push((id_777, bytes));
    }
}

fn merge_nbt_compounds(dst: &mut BTreeMap<String, NbtValue>, src: BTreeMap<String, NbtValue>) {
    for (k, v) in src {
        match (dst.get_mut(&k), v) {
            (Some(NbtValue::Compound(dst_child)), NbtValue::Compound(src_child)) => {
                merge_nbt_compounds(dst_child, src_child);
            }
            (_, val) => {
                dst.insert(k, val);
            }
        }
    }
}

fn merge_or_upsert_component_777(
    added: &mut Vec<(i32, Vec<u8>)>,
    id_777: i32,
    bytes: Vec<u8>,
) {
    if id_777 == id_777::CUSTOM_DATA {
        if let Some((_, existing)) = added.iter_mut().find(|(k, _)| *k == id_777::CUSTOM_DATA) {
            let mut er = Reader::new(existing);
            let mut nr = Reader::new(&bytes);
            if let (Ok(NbtValue::Compound(mut dst)), Ok(NbtValue::Compound(src))) =
                (read_nbt_value(&mut er), read_nbt_value(&mut nr))
            {
                if er.remaining() == 0 && nr.remaining() == 0 {
                    merge_nbt_compounds(&mut dst, src);
                    let mut w = Writer::new();
                    write_nbt_value(&mut w, &NbtValue::Compound(dst));
                    *existing = w.data;
                    return;
                }
            }
            *existing = bytes;
            return;
        }
    }
    upsert_component(added, id_777, bytes);
}

fn push_hidden_unique(hidden: &mut Vec<i32>, id_777: i32) {
    if !hidden.contains(&id_777) {
        hidden.push(id_777);
    }
}

fn target_sound_holder(remap: &RemapTable, sound_name: &str, fallback_777: i32) -> i32 {
    remap.target_sound_name(sound_name).unwrap_or_else(|| {
        if remap.target.is_horizon_779() {
            v779_ids::sound_event_up(fallback_777)
        } else {
            fallback_777
        }
    }) + 1
}

fn eat_sound_holder_for_target(remap: &RemapTable) -> i32 {
    target_sound_holder(remap, "minecraft:entity.generic.eat", 702)
}

#[cfg(test)]
fn eat_sound_holder_777() -> i32 {
    crate::vanilla_registries::vanilla_sound_name_to_777("minecraft:entity.generic.eat")
        .unwrap_or(702)
        + 1
}

fn equippable_slot_wire_id(slot: EquippableSlot) -> i32 {
    match slot {
        EquippableSlot::MainHand => 0,
        EquippableSlot::Feet => 1,
        EquippableSlot::Legs => 2,
        EquippableSlot::Chest => 3,
        EquippableSlot::Head => 4,
        EquippableSlot::OffHand => 5,
        EquippableSlot::Body => 6,
        EquippableSlot::Saddle => 7,
    }
}

pub(crate) fn humanize_resource_id(res_id: &str) -> String {
    let path = res_id.split_once(':').map_or(res_id, |(_, p)| p);
    let path = path.rsplit_once('/').map_or(path, |(_, leaf)| leaf);
    path.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut word = first.to_uppercase().to_string();
                    word.push_str(chars.as_str());
                    word
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn encode_lore_list(lines: &[NbtValue]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(lines.len() as i32);
    for line in lines {
        write_nbt_value(&mut w, line);
    }
    w.data
}

fn decode_lore_list(bytes: &[u8]) -> Option<Vec<NbtValue>> {
    let mut r = Reader::new(bytes);
    let n = r.count(256).ok()?;
    let mut out = Vec::with_capacity(n.min(32));
    for _ in 0..n {
        out.push(read_nbt_value(&mut r).ok()?);
    }
    (r.remaining() == 0).then_some(out)
}

fn apply_mapped_item_metadata(
    outcome: &ItemRemapOutcome,
    added: &mut Vec<(i32, Vec<u8>)>,
    remap: &RemapTable,
) {
    let Some(mapped) = outcome.mapped_item.as_ref() else {
        return;
    };

    if !added
        .iter()
        .any(|(k, _)| *k == id_777::CUSTOM_NAME || *k == id_777::ITEM_NAME)
    {
        let name = mapped
            .item_name
            .clone()
            .or_else(|| {
                outcome
                    .via_fallback
                    .then(|| outcome.resource_id.as_deref().map(humanize_resource_id))
                    .flatten()
            })
            .filter(|s| !s.is_empty());
        if let Some(name) = name {
            let mut nw = Writer::new();
            write_nbt_value(&mut nw, &NbtValue::String(name));
            upsert_component(added, id_777::ITEM_NAME, nw.data);
        }
    }

    let extra_lore: Vec<String> = if !mapped.lore.is_empty() {
        mapped.lore.clone()
    } else if outcome.via_fallback {
        outcome.resource_id.clone().into_iter().collect()
    } else {
        Vec::new()
    };
    if !extra_lore.is_empty() {
        let mut lines = added
            .iter()
            .find(|(k, _)| *k == id_777::LORE)
            .and_then(|(_, data)| decode_lore_list(data))
            .unwrap_or_default();
        for line in extra_lore {
            lines.push(NbtValue::String(line));
        }
        upsert_component(added, id_777::LORE, encode_lore_list(&lines));
    }

    if let Some(slot) = mapped.equippable_slot {
        if !added.iter().any(|(k, _)| *k == id_777::EQUIPPABLE) {
            let equip_sound =
                target_sound_holder(remap, "minecraft:item.armor.equip_generic", 70);
            let shearing_sound = target_sound_holder(remap, "minecraft:item.shears.snip", 1447);
            let mut ew = Writer::with_capacity(20);
            ew.varint(equippable_slot_wire_id(slot));
            ew.varint(equip_sound);
            ew.bool(false); // asset_id
            ew.bool(false); // camera_overlay
            ew.bool(false); // allowed_entities
            ew.bool(true); // dispensable
            ew.bool(true); // swappable
            ew.bool(true); // damage_on_hurt
            ew.bool(false); // equip_on_interact
            ew.bool(false); // can_be_sheared
            ew.varint(shearing_sound);
            upsert_component(added, id_777::EQUIPPABLE, ew.data);
        }
    }
}

/// Translate `count` exact `767` data components (e.g. merchant `ItemCost` predicates) using
/// canonical ID mapping and registered [`crate::api::DataComponentDecoder`] hooks.
///
/// Returns `(translated_components, synced)` where `synced == false` indicates an unknown or
/// undecodable component drained the remaining reader (already logged via `diag::warn_once`).
pub fn translate_exact_components_767_to_777(
    r: &mut Reader<'_>,
    count: usize,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<(Vec<(i32, Vec<u8>)>, bool)> {
    let mut added_out: Vec<(i32, Vec<u8>)> = Vec::with_capacity(count.min(32));
    let mut hide_tooltip = false;
    let mut hidden_components: Vec<i32> = Vec::new();
    let mut synced = true;
    let mut stripped_modded = false;
    for _ in 0..count {
        let wire_comp_id = r.varint()?;
        if !translate_added_component_767_to_777(
            wire_comp_id,
            r,
            remap,
            registry,
            0,
            &mut added_out,
            &mut hide_tooltip,
            &mut hidden_components,
            &mut stripped_modded,
        )? {
            synced = false;
            break;
        }
    }
    finalize_tooltip_display(
        &mut added_out,
        hide_tooltip,
        &hidden_components,
        remap.target,
    );
    Ok((added_out, synced))
}

fn finalize_tooltip_display(
    added_out: &mut Vec<(i32, Vec<u8>)>,
    hide_tooltip: bool,
    hidden_components: &[i32],
    target: TargetKind,
) {
    if hide_tooltip || !hidden_components.is_empty() {
        let mut tw = Writer::with_capacity(8 + hidden_components.len() * 2);
        tw.bool(hide_tooltip);
        tw.varint(hidden_components.len() as i32);
        for id in hidden_components {
            tw.varint(wire_component_id_up(*id, target));
        }
        upsert_component(added_out, id_777::TOOLTIP_DISPLAY, tw.data);
    }
}

/// Read a `767` `DataComponentPatch` and return `(added_777, removed_777, synced, stripped_modded)`.
fn translate_patch_767_to_777(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> WireResult<(Vec<(i32, Vec<u8>)>, Vec<i32>, bool, bool)> {
    let added_count = r.count(256)?;
    let removed_count = r.count(256)?;

    let mut added_out: Vec<(i32, Vec<u8>)> = Vec::with_capacity(added_count.min(32));
    let mut hide_tooltip = false;
    let mut hidden_components: Vec<i32> = Vec::new();
    let mut synced = true;
    let mut stripped_modded = false;

    for _ in 0..added_count {
        let wire_comp_id = r.varint()?;
        if !translate_added_component_767_to_777(
            wire_comp_id,
            r,
            remap,
            registry,
            depth,
            &mut added_out,
            &mut hide_tooltip,
            &mut hidden_components,
            &mut stripped_modded,
        )? {
            synced = false;
            break;
        }
    }

    finalize_tooltip_display(
        &mut added_out,
        hide_tooltip,
        &hidden_components,
        remap.target,
    );

    let mut removed_out: Vec<i32> = Vec::new();
    if synced {
        for _ in 0..removed_count {
            let rem_wire = r.varint()?;
            match remap.canonical_vanilla_data_component_767(rem_wire) {
                Some(canonical) => {
                    if let Some(rem_777) = map_component_id_767_to_777(canonical) {
                        if !removed_out.contains(&rem_777) {
                            removed_out.push(rem_777);
                        }
                    }
                }
                None => {
                    stripped_modded = true;
                }
            }
        }
    }
    removed_out.retain(|id| !added_out.iter().any(|(k, _)| k == id));

    Ok((added_out, removed_out, synced, stripped_modded))
}

fn skip_i32_len(r: &mut Reader<'_>, max: usize) -> Option<usize> {
    let n = r.i32().ok()?;
    if n < 0 {
        return None;
    }
    let n = n as usize;
    if n > max || n > r.remaining() {
        return None;
    }
    Some(n)
}

fn skip_optional_item_stack_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> Option<()> {
    let count = r.varint().ok()?;
    if count <= 0 {
        return Some(());
    }
    if depth + 1 >= MAX_SLOT_DEPTH {
        return None;
    }
    let _item_id = r.varint().ok()?;
    let (_, _, synced, _) = translate_patch_767_to_777(r, remap, registry, depth + 1).ok()?;
    synced.then_some(())
}

fn skip_item_container_contents_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> Option<()> {
    let n = r.count(256).ok()?;
    for _ in 0..n {
        skip_optional_item_stack_767(r, remap, registry, depth)?;
    }
    Some(())
}

fn skip_optional_fluid_stack_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> Option<()> {
    let amount = r.varint().ok()?;
    if amount <= 0 {
        return Some(());
    }
    if depth + 1 >= MAX_SLOT_DEPTH {
        return None;
    }
    let _fluid_id = r.varint().ok()?;
    let (_, _, synced, _) = translate_patch_767_to_777(r, remap, registry, depth + 1).ok()?;
    synced.then_some(())
}

fn skip_clipboard_pages_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> Option<()> {
    let pages = r.count(4096).ok()?;
    for _ in 0..pages {
        let entries = r.count(4096).ok()?;
        for _ in 0..entries {
            let _checked = r.bool().ok()?;
            let _text = read_nbt_raw(r).ok()?;
            skip_optional_item_stack_767(r, remap, registry, depth)?;
            let _item_amount = r.i32().ok()?;
        }
    }
    Some(())
}

fn skip_package_order_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> Option<()> {
    let n = r.count(4096).ok()?;
    for _ in 0..n {
        skip_optional_item_stack_767(r, remap, registry, depth)?;
        let _big_count = r.varint().ok()?;
    }
    Some(())
}

fn skip_package_order_with_crafts_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> Option<()> {
    skip_package_order_767(r, remap, registry, depth)?;
    let crafts = r.count(4096).ok()?;
    for _ in 0..crafts {
        skip_package_order_767(r, remap, registry, depth)?;
        let _craft_count = r.varint().ok()?;
    }
    Some(())
}

/// Built-in wire skippers for common modded `1.21.1` data components with standard vanilla
/// `StreamCodec` or `javap`-verified mod codec payloads, so they are cleanly stripped without
/// truncating subsequent item slots.
///
/// Addon decoders registered via [`BridgeRegistry::decode_data_component`] always take precedence.
fn skip_builtin_modded_data_component(
    name: &str,
    rest: &[u8],
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
) -> Option<usize> {
    let mut sub = Reader::new(rest);
    match name {
        // VarInt / idMapper / Catnip `ofEnum` / NeoForge `enumCodec`
        "create:banktank_air"
        | "create:shaper_block_used"
        | "create:placement_pattern"
        | "create:shaper_brush"
        | "create:shaper_placement_options"
        | "create:shaper_tool"
        | "create:attribute_filter_whitelist_mode"
        | "create:schematic_rotation"
        | "create:schematic_mirror"
        | "create:potion_fluid_bottle_type"
        | "create:clipboard_type"
        | "sophisticatedcore:sort_by"
        | "sophisticatedcore:feed_at_hunger_level"
        | "sophisticatedcore:direction"
        | "sophisticatedcore:void_type"
        | "sophisticatedcore:automation_direction"
        | "sophisticatedcore:repeat_mode"
        | "sophisticatedcore:entity_match"
        | "sophisticatedbackpacks:inventory_order"
        | "sophisticatedbackpacks:tool_swap_mode" => {
            let _ = sub.varint().ok()?;
        }
        // `ByteBufCodecs.INT` (4-byte big-endian i32)
        "create:schematic_hash"
        | "create:chromatic_compound_collecting_light"
        | "create:clipboard_previously_opened_page"
        | "sophisticatedcore:number_of_inventory_slots"
        | "sophisticatedcore:number_of_upgrade_slots"
        | "sophisticatedcore:main_color"
        | "sophisticatedcore:accent_color"
        | "sophisticatedcore:open_tab_id"
        | "sophisticatedcore:energy_stored"
        | "sophisticatedcore:burn_time_total"
        | "sophisticatedcore:cook_time_total"
        | "sophisticatedcore:level"
        | "sophisticatedcore:levels_to_store"
        | "sophisticatedcore:levels_to_take"
        | "sophisticatedcore:disc_slot_active"
        | "sophisticatedbackpacks:sleeping_bag_color"
        | "sophisticatedbackpacks:columns_taken"
        | "sophisticatedbackpacks:tier_upgrade_source_columns"
        | "sophisticatedbackpacks:tier_upgrade_source_inventory_slots"
        | "sophisticatedbackpacks:tier_upgrade_source_upgrade_slots" => {
            let _ = sub.i32().ok()?;
        }
        // `ByteBufCodecs.VAR_LONG`
        "sophisticatedcore:linked_storage_render_revision"
        | "sophisticatedcore:burn_time_finish"
        | "sophisticatedcore:cook_time_finish"
        | "sophisticatedcore:disc_finish_time" => {
            let _ = sub.varlong().ok()?;
        }
        // `ByteBufCodecs.FLOAT` (4-byte big-endian f32)
        "sophisticatedcore:stored_xp"
        | "sophisticatedbackpacks:loot_factor"
        | "simulated:bounciness" => {
            let _ = sub.f32().ok()?;
        }
        // `ByteBufCodecs.BOOL` (1-byte bool)
        "create:inferred_from_recipe"
        | "create:shaper_swap"
        | "create:filter_items_respect_nbt"
        | "create:filter_items_blacklist"
        | "create:track_extend_curve"
        | "create:track_targeting_item_selected_direction"
        | "create:schematic_deployed"
        | "create:symmetry_wand_enable"
        | "create:symmetry_wand_simulate"
        | "sophisticatedcore:linked_storage_primary_endpoint"
        | "sophisticatedcore:shift_click_into_storage"
        | "sophisticatedcore:refill_crafting_grid"
        | "sophisticatedcore:refill_input"
        | "sophisticatedcore:compact_non_uncraftable"
        | "sophisticatedcore:should_work_in_gui"
        | "sophisticatedcore:is_cooking"
        | "sophisticatedcore:feed_immediately_when_hurt"
        | "sophisticatedcore:is_playing"
        | "sophisticatedcore:pickup_items"
        | "sophisticatedcore:pickup_xp"
        | "sophisticatedcore:is_input"
        | "sophisticatedcore:interact_with_hand"
        | "sophisticatedcore:interact_with_world"
        | "sophisticatedcore:interact_with_fluid_handler"
        | "sophisticatedcore:should_void_overflow"
        | "sophisticatedcore:mend_items"
        | "sophisticatedcore:enabled"
        | "sophisticatedcore:shuffle"
        | "sophisticatedcore:match_all_effects"
        | "sophisticatedcore:match_effect_duration"
        | "sophisticatedcore:match_effect_amplifier"
        | "sophisticatedbackpacks:sleeping_key_interaction"
        | "sophisticatedbackpacks:linked_mob_catcher"
        | "sophisticatedbackpacks:filter_by_inventory"
        | "sophisticatedbackpacks:should_swap_weapon" => {
            let _ = sub.bool().ok()?;
        }
        // `ByteBufCodecs.STRING_UTF8` / `ResourceLocation.STREAM_CODEC`
        "create:schematic_owner"
        | "create:schematic_file"
        | "create:shopping_list_address"
        | "create:package_address"
        | "sophisticatedcore:recipe_id"
        | "sophisticatedbackpacks:loot_table"
        | "sophisticatedbackpacks:item_name"
        | "sophisticatedbackpacks:template_location"
        | "simulated:target" => {
            let _ = sub.string(32767).ok()?;
        }
        // `BlockPos.STREAM_CODEC` (8-byte packed i64)
        "create:belt_first_shaft"
        | "create:shaper_brush_params"
        | "create:track_targeting_item_selected_pos"
        | "create:schematic_anchor"
        | "simulated:rope_first_connection" => {
            let _ = sub.i64().ok()?;
        }
        // `UUIDUtil.STREAM_CODEC` (16-byte UUID)
        "create:toolbox_uuid"
        | "sophisticatedcore:storage_uuid"
        | "sophisticatedbackpacks:tier_upgrade_operation_id" => {
            let _ = sub.uuid().ok()?;
        }
        // `COMPOUND_TAG`, `CustomData`, and `.persistent(CODEC)`-only (`fromCodecWithRegistries`)
        "create:shaper_block_data"
        | "create:minecart_contraption_data"
        | "create:train_schedule"
        | "create:clipboard_copied_values"
        | "sophisticatedcore:render_info_tag"
        | "aeronautics:levitating"
        | "aeronautics:converter"
        | "offroad:tire"
        | "simulated:lodestone_compass_tracker"
        | "simulated:compass_placer"
        | "simulated:last_player_death_location" => {
            let _ = read_nbt_raw(&mut sub).ok()?;
        }
        // `StreamCodec.unit(Unit.INSTANCE)` (0 bytes)
        "create:sand_paper_jei" | "create:clipboard_read_only" => {}
        // `ItemContainerContents.STREAM_CODEC`
        "create:filter_items"
        | "create:linked_controller_items"
        | "create:package_contents"
        | "sophisticatedcore:cooking_inventory"
        | "sophisticatedcore:lenient_container" => {
            skip_item_container_contents_767(&mut sub, remap, registry, depth)?;
        }
        // Single optional `ItemStack`
        "create:sand_paper_polishing"
        | "sophisticatedcore:input_item"
        | "sophisticatedcore:result_item" => {
            skip_optional_item_stack_767(&mut sub, remap, registry, depth)?;
        }
        // Create 6.0.x structured components
        "create:clipboard_content" => {
            let _clipboard_type = sub.varint().ok()?;
            skip_clipboard_pages_767(&mut sub, remap, registry, depth)?;
            let _read_only = sub.bool().ok()?;
            let _previously_opened_page = sub.varint().ok()?;
            if sub.bool().ok()? {
                let _copied = read_nbt_raw(&mut sub).ok()?;
            }
        }
        "create:clipboard_pages" => {
            skip_clipboard_pages_767(&mut sub, remap, registry, depth)?;
        }
        "create:attribute_filter_matched_attributes" => {
            let n = sub.count(4096).ok()?;
            if n != 0 {
                return None;
            }
        }
        "create:track_connecting_from" => {
            let _pos = sub.i64().ok()?;
            let _vecs = sub.bytes(72).ok()?;
        }
        "create:track_targeting_item_bezier" => {
            let _pos = sub.i64().ok()?;
            let _segment = sub.i32().ok()?;
        }
        "create:schematic_bounds" => {
            let _vec3i = sub.bytes(12).ok()?;
        }
        "create:toolbox_inventory" => {
            let map_len = sub.count(256).ok()?;
            for _ in 0..map_len {
                let _slot = sub.i32().ok()?;
                skip_optional_item_stack_767(&mut sub, remap, registry, depth)?;
            }
            let _size = sub.i32().ok()?;
            let filter_len = sub.count(256).ok()?;
            for _ in 0..filter_len {
                skip_optional_item_stack_767(&mut sub, remap, registry, depth)?;
            }
        }
        "create:sequenced_assembly" => {
            let _id = sub.string(32767).ok()?;
            let _step = sub.i32().ok()?;
            let _progress = sub.f32().ok()?;
        }
        "create:symmetry_wand" => {
            let _orientation = sub.i32().ok()?;
            let _pos = sub.bytes(24).ok()?;
            let _type_name = sub.string(32767).ok()?;
            let _enable = sub.bool().ok()?;
        }
        "create:schematicannon_options" => {
            let _replace_mode = sub.i32().ok()?;
            let _skip_missing = sub.bool().ok()?;
            let _replace_block_entities = sub.bool().ok()?;
        }
        "create:package_order_context" => {
            skip_package_order_with_crafts_767(&mut sub, remap, registry, depth)?;
        }
        "create:package_order_data" => {
            let _order_id = sub.i32().ok()?;
            let _link_index = sub.i32().ok()?;
            let _is_final = sub.bool().ok()?;
            let _fragment_index = sub.i32().ok()?;
            let _is_final_fragment = sub.bool().ok()?;
            if sub.bool().ok()? {
                skip_package_order_with_crafts_767(&mut sub, remap, registry, depth)?;
            }
        }
        "create:auto_request_data" => {
            skip_package_order_with_crafts_767(&mut sub, remap, registry, depth)?;
            let _encoded_address = sub.string(32767).ok()?;
            let _target_pos = sub.i64().ok()?;
            let _target_dim = sub.string(32767).ok()?;
            let _is_valid = sub.bool().ok()?;
        }
        "create:shopping_list" => {
            let n = sub.count(4096).ok()?;
            for _ in 0..n {
                let _amount = sub.i32().ok()?;
                let _pos = sub.i64().ok()?;
            }
            let _shop_owner = sub.uuid().ok()?;
            let _shop_network = sub.uuid().ok()?;
        }
        "create:click_to_link_data" => {
            let _pos = sub.i64().ok()?;
            let _dim = sub.string(32767).ok()?;
        }
        // Sophisticated Core 1.21.1 structured components
        "sophisticatedcore:fluid_contents" => {
            skip_optional_fluid_stack_767(&mut sub, remap, registry, depth)?;
        }
        "sophisticatedcore:fluid_filters" => {
            let n = sub.count(256).ok()?;
            for _ in 0..n {
                skip_optional_fluid_stack_767(&mut sub, remap, registry, depth)?;
            }
        }
        "sophisticatedcore:linked_storage_endpoint" => {
            let _network = sub.uuid().ok()?;
            let _endpoint = sub.uuid().ok()?;
        }
        "sophisticatedcore:ender_linker_target" => {
            let _uuid = sub.uuid().ok()?;
            let _name = read_nbt_raw(&mut sub).ok()?;
        }
        "sophisticatedcore:ender_link_pending_craft" => {
            let _plan = sub.string(32767).ok()?;
            if sub.bool().ok()? {
                let _target = sub.uuid().ok()?;
            }
        }
        "sophisticatedcore:filter_attributes"
        | "sophisticatedcore:input_filter_attributes"
        | "sophisticatedcore:fuel_filter_attributes" => {
            // `StreamCodecHelper.ofCollection` uses 4-byte big-endian i32 length.
            let tag_n = skip_i32_len(&mut sub, 4096)?;
            for _ in 0..tag_n {
                let _tag = sub.string(32767).ok()?;
            }
            let _match_all_tags = sub.bool().ok()?;
            let _ignore_durability = sub.bool().ok()?;
            let _ignore_mod_id = sub.bool().ok()?;
            let _primary_match = sub.varint().ok()?;
            let _is_allow_list = sub.bool().ok()?;
            skip_item_container_contents_767(&mut sub, remap, registry, depth)?;
            let _match_components = sub.bool().ok()?;
            let _match_any_tag = sub.bool().ok()?;
        }
        "sophisticatedcore:alchemy_filter_attributes" => {
            let n = sub.count(256).ok()?;
            for _ in 0..n {
                skip_optional_item_stack_767(&mut sub, remap, registry, depth)?;
                let _condition = sub.varint().ok()?;
                let _value = sub.f32().ok()?;
            }
        }
        "sophisticatedcore:recipes_used" => {
            let n = sub.count(4096).ok()?;
            for _ in 0..n {
                let _recipe = sub.string(32767).ok()?;
                let _count = sub.i32().ok()?;
            }
        }
        // Sophisticated Backpacks 1.21.1 structured components
        "sophisticatedbackpacks:sleeping_bag_deployment" => {
            let _dim = sub.string(32767).ok()?;
            let _pos = sub.i64().ok()?;
            let _head_pos = sub.i64().ok()?;
            let _facing = sub.varint().ok()?;
            let _bag_uuid = sub.uuid().ok()?;
        }
        "sophisticatedbackpacks:target_slots" => {
            // `StreamCodecHelper.ofMap` uses 4-byte big-endian i32 length.
            let n = skip_i32_len(&mut sub, 4096)?;
            for _ in 0..n {
                let _filter_slot = sub.i32().ok()?;
                let _target_slot = sub.varint().ok()?;
            }
        }
        _ => return None,
    }
    Some(rest.len() - sub.remaining())
}

#[allow(clippy::too_many_arguments)]
fn translate_added_component_767_to_777(
    wire_comp_id: i32,
    r: &mut Reader<'_>,
    remap: &RemapTable,
    registry: &BridgeRegistry,
    depth: usize,
    added_out: &mut Vec<(i32, Vec<u8>)>,
    hide_tooltip: &mut bool,
    hidden_components: &mut Vec<i32>,
    stripped_modded: &mut bool,
) -> WireResult<bool> {
    let Some(comp_id) = remap.canonical_vanilla_data_component_767(wire_comp_id) else {
        let name = remap
            .data_component_type_name(wire_comp_id)
            .unwrap_or_else(|| format!("unknown:component_{wire_comp_id}"));
        if let Some(decoded) = registry.decode_data_component(&name, r.rest()) {
            if decoded.consumed <= r.remaining() {
                let _ = r.bytes(decoded.consumed)?;
                *stripped_modded = true;
                for (id_777, bytes) in decoded.translated {
                    merge_or_upsert_component_777(added_out, id_777, bytes);
                }
                return Ok(true);
            }
        }
        if let Some(consumed) =
            skip_builtin_modded_data_component(&name, r.rest(), remap, registry, depth)
        {
            if consumed <= r.remaining() {
                let _ = r.bytes(consumed)?;
                *stripped_modded = true;
                return Ok(true);
            }
        }
        diag::warn_once(
            "unknown_data_component",
            &name,
            &format!(
                "unknown or undecodable data component '{name}' (wire id {wire_comp_id}); truncating item patch"
            ),
        );
        let _ = r.take_rest();
        return Ok(false);
    };
    match comp_id {
        // 0: custom_data (NBT pass-through)
        0 => {
            let raw = read_nbt_raw(r)?;
            merge_or_upsert_component_777(added_out, id_777::CUSTOM_DATA, raw.to_vec());
        }
        // 1: max_stack_size, 2: max_damage, 3: damage, 8: rarity, 16: repair_cost,
        // 26: map_id, 28: map_post_processing, 41: ominous_bottle_amplifier, 50: base_color
        1 | 2 | 3 | 8 | 16 | 26 | 28 | 41 | 50 => {
            let v = r.varint()?;
            let mut w = Writer::with_capacity(5);
            w.varint(v);
            let target = map_component_id_767_to_777(comp_id).expect("mapped varint component");
            upsert_component(added_out, target, w.data);
        }
        // 4: unbreakable { show_in_tooltip: bool } -> 4: Unit
        4 => {
            let show = r.bool()?;
            if !show {
                push_hidden_unique(hidden_components, id_777::UNBREAKABLE);
            }
            upsert_component(added_out, id_777::UNBREAKABLE, Vec::new());
        }
        // 5: custom_name -> 6, 6: item_name -> 9 (rewritten TextComponent)
        5 | 6 => {
            let mut w = Writer::new();
            text::translate_text_component_767_to_777(r, &mut w)?;
            let target = if comp_id == 5 {
                id_777::CUSTOM_NAME
            } else {
                id_777::ITEM_NAME
            };
            upsert_component(added_out, target, w.data);
        }
        // 7: lore -> 11 (List<TextComponent>)
        7 => {
            let n = r.count(256)?;
            let mut w = Writer::new();
            w.varint(n as i32);
            for _ in 0..n {
                text::translate_text_component_767_to_777(r, &mut w)?;
            }
            upsert_component(added_out, id_777::LORE, w.data);
        }
        // 9: enchantments -> 13, 23: stored_enchantments -> 45 (drop show_in_tooltip)
        9 | 23 => {
            let n = r.count(r.remaining())?;
            let mut w = Writer::with_capacity(5 + n * 4);
            w.varint(n as i32);
            for _ in 0..n {
                w.varint(r.varint()?);
                w.varint(r.varint()?);
            }
            let show = r.bool()?;
            let target = if comp_id == 9 {
                id_777::ENCHANTMENTS
            } else {
                id_777::STORED_ENCHANTMENTS
            };
            if !show {
                push_hidden_unique(hidden_components, target);
            }
            upsert_component(added_out, target, w.data);
        }
        // 10: can_place_on -> 14, 11: can_break -> 15 (AdventureModePredicate)
        10 | 11 => {
            let n = r.count(r.remaining())?;
            let mut w = Writer::new();
            w.varint(n as i32);
            for _ in 0..n {
                translate_block_predicate_767_to_777(r, &mut w, remap, registry)?;
            }
            let show = r.bool()?;
            let target = if comp_id == 10 {
                id_777::CAN_PLACE_ON
            } else {
                id_777::CAN_BREAK
            };
            if !show {
                push_hidden_unique(hidden_components, target);
            }
            upsert_component(added_out, target, w.data);
        }
        // 12: attribute_modifiers -> 16 (remap attribute ID, append display=0, drop show_in_tooltip)
        12 => {
            let n = r.count(r.remaining())?;
            let mut kept: Vec<(i32, String, f64, i32, i32)> = Vec::with_capacity(n.min(32));
            for _ in 0..n {
                let attr_767 = r.varint()?;
                let id = r.string(32767)?;
                let amount = r.f64()?;
                let op = r.varint()?;
                let slot = r.varint()?;
                if let Some(attr_777) = remap.remap_attribute(attr_767) {
                    kept.push((attr_777, id, amount, op, slot));
                } else {
                    let key = remap
                        .attribute_resource_name(attr_767)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("id_{attr_767}"));
                    diag::warn_once(
                        "dropped_item_attribute",
                        &key,
                        &format!(
                            "dropping unmapped ATTRIBUTE_MODIFIERS entry '{key}' (wire id {attr_767})"
                        ),
                    );
                }
            }
            let show = r.bool()?;
            if !show {
                push_hidden_unique(hidden_components, id_777::ATTRIBUTE_MODIFIERS);
            }
            let mut w = Writer::new();
            w.varint(kept.len() as i32);
            for (attr_777, id, amount, op, slot) in kept {
                w.varint(attr_777);
                w.string(&id);
                w.f64(amount);
                w.varint(op);
                w.varint(slot);
                w.varint(0); // Display.Default
            }
            upsert_component(added_out, id_777::ATTRIBUTE_MODIFIERS, w.data);
        }
        // 13: custom_model_data (VarInt) -> 17 (floats, flags, strings, colors)
        13 => {
            let v = r.varint()?;
            let mut w = Writer::with_capacity(9);
            w.varint(1);
            w.f32(v as f32);
            w.varint(0); // flags
            w.varint(0); // strings
            w.varint(0); // colors
            upsert_component(added_out, id_777::CUSTOM_MODEL_DATA, w.data);
        }
        // 14: hide_additional_tooltip (Unit) -> fold Mojang 25w04a list into tooltip_display
        14 => {
            for &id in HIDE_ADDITIONAL_TOOLTIP_777_IDS {
                push_hidden_unique(hidden_components, id);
            }
        }
        // 15: hide_tooltip (Unit) -> tooltip_display.hide_tooltip = true
        15 => {
            *hide_tooltip = true;
        }
        // 17: creative_slot_lock (Unit) -> 20
        17 => {
            upsert_component(added_out, id_777::CREATIVE_SLOT_LOCK, Vec::new());
        }
        // 18: enchantment_glint_override (bool) -> 21
        18 => {
            let v = r.bool()?;
            upsert_component(added_out, id_777::ENCHANTMENT_GLINT_OVERRIDE, vec![u8::from(v)]);
        }
        // 19: intangible_projectile, 27: map_decorations, 36: debug_stick_state,
        // 38: bucket_entity_data, 43: recipes, 55: lock, 56: container_loot (raw NBT)
        19 | 27 | 36 | 38 | 43 | 55 | 56 => {
            let raw = read_nbt_raw(r)?;
            let target = map_component_id_767_to_777(comp_id).expect("mapped nbt component");
            upsert_component(added_out, target, raw.to_vec());
        }
        // 20: food -> split into 23 (food), 24 (consumable), optional 25 (use_remainder)
        20 => {
            let nutrition = r.varint()?;
            let saturation = r.f32()?;
            let can_always_eat = r.bool()?;
            let eat_seconds = r.f32()?;

            let mut fw = Writer::with_capacity(12);
            fw.varint(nutrition);
            fw.f32(saturation);
            fw.bool(can_always_eat);
            upsert_component(added_out, id_777::FOOD, fw.data);

            let has_remainder = r.bool()?;
            let mut remainder_bytes: Option<Vec<u8>> = None;
            if has_remainder {
                let mut rw = Writer::new();
                let (rem_ok, rem_stripped) =
                    translate_slot_to_template_inner(r, &mut rw, remap, registry, depth + 1)?;
                if rem_stripped {
                    *stripped_modded = true;
                }
                if !rem_ok {
                    // Still emit consumable defaults from what we already parsed before desync.
                    let mut cw = Writer::with_capacity(16);
                    cw.f32(eat_seconds);
                    cw.varint(1); // animation = eat
                    cw.varint(eat_sound_holder_for_target(remap));
                    cw.bool(true); // has_consume_particles
                    cw.varint(0); // on_consume_effects
                    upsert_component(added_out, id_777::CONSUMABLE, cw.data);
                    return Ok(false);
                }
                remainder_bytes = Some(rw.data);
            }

            let eff_count = r.count(r.remaining())?;
            let mut consume_effects: Vec<(Vec<u8>, f32)> = Vec::with_capacity(eff_count.min(16));
            for _ in 0..eff_count {
                let eff = read_mob_effect_767(r, remap, depth + 1)?;
                let probability = r.f32()?;
                if let Some(eff_bytes) = eff {
                    consume_effects.push((eff_bytes, probability));
                }
            }

            let mut cw = Writer::new();
            cw.f32(eat_seconds);
            cw.varint(1); // ItemUseAnimation::Eat
            cw.varint(eat_sound_holder_for_target(remap));
            cw.bool(true); // has_consume_particles
            cw.varint(consume_effects.len() as i32);
            for (eff_bytes, probability) in consume_effects {
                cw.varint(0); // ConsumeEffect::ApplyEffects
                cw.varint(1); // 1 MobEffectInstance in list
                cw.bytes(&eff_bytes);
                cw.f32(probability);
            }
            upsert_component(added_out, id_777::CONSUMABLE, cw.data);

            if let Some(rem) = remainder_bytes {
                upsert_component(added_out, id_777::USE_REMAINDER, rem);
            }
        }
        // 21: fire_resistant (Unit) -> 27: damage_resistant(#minecraft:is_fire)
        21 => {
            let mut w = Writer::new();
            w.varint(0); // named tag holder set
            w.string("minecraft:is_fire"); // no '#' prefix on the wire
            upsert_component(added_out, id_777::DAMAGE_RESISTANT, w.data);
        }
        // 22: tool -> 28 (remap block HolderSets, append can_destroy_blocks_in_creative = true)
        22 => {
            let rule_count = r.count(r.remaining())?;
            let mut w = Writer::new();
            w.varint(rule_count as i32);
            for _ in 0..rule_count {
                translate_block_holder_set_767_to_777(r, &mut w, remap, registry)?;
                let has_speed = r.bool()?;
                w.bool(has_speed);
                if has_speed {
                    w.f32(r.f32()?);
                }
                let has_drops = r.bool()?;
                w.bool(has_drops);
                if has_drops {
                    w.bool(r.bool()?);
                }
            }
            w.f32(r.f32()?); // default_mining_speed
            w.varint(r.varint()?); // damage_per_block
            w.bool(true); // can_destroy_blocks_in_creative
            upsert_component(added_out, id_777::TOOL, w.data);
        }
        // 24: dyed_color (i32, bool show_in_tooltip) -> 47 (i32)
        24 => {
            let rgb = r.i32()?;
            let show = r.bool()?;
            if !show {
                push_hidden_unique(hidden_components, id_777::DYED_COLOR);
            }
            let mut w = Writer::with_capacity(4);
            w.i32(rgb);
            upsert_component(added_out, id_777::DYED_COLOR, w.data);
        }
        // 25: map_color (i32) -> dropped
        25 => {
            let _ = r.i32()?;
        }
        // 29: charged_projectiles -> 51, 30: bundle_contents -> 52 (List<Slot> -> List<ItemStackTemplate>)
        29 | 30 => {
            let n = r.count(r.remaining())?;
            let mut kept: Vec<Vec<u8>> = Vec::with_capacity(n.min(64));
            let mut ok = true;
            for _ in 0..n {
                let mut sw = Writer::new();
                let (inner_ok, inner_stripped) =
                    translate_slot_to_template_inner(r, &mut sw, remap, registry, depth + 1)?;
                if inner_stripped {
                    *stripped_modded = true;
                }
                if !inner_ok {
                    ok = false;
                    break;
                }
                kept.push(sw.data);
            }
            let mut w = Writer::new();
            w.varint(kept.len() as i32);
            for bytes in kept {
                w.bytes(&bytes);
            }
            let target = if comp_id == 29 {
                id_777::CHARGED_PROJECTILES
            } else {
                id_777::BUNDLE_CONTENTS
            };
            upsert_component(added_out, target, w.data);
            if !ok {
                return Ok(false);
            }
        }
        // 31: potion_contents -> 53 (remap potion & mob_effects, append custom_name = None)
        31 => {
            let has_potion = r.bool()?;
            let mapped_potion = if has_potion {
                let potion_767 = r.varint()?;
                match remap.remap_potion(potion_767) {
                    Some(p) => Some(p),
                    None => {
                        let key = remap
                            .potion_resource_name(potion_767)
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("id_{potion_767}"));
                        diag::warn_once(
                            "dropped_potion",
                            &key,
                            &format!(
                                "dropping unmapped POTION_CONTENTS potion '{key}' (wire id {potion_767})"
                            ),
                        );
                        None
                    }
                }
            } else {
                None
            };
            let has_color = r.bool()?;
            let color = if has_color { Some(r.i32()?) } else { None };
            let eff_count = r.count(r.remaining())?;
            let mut kept_effects: Vec<Vec<u8>> = Vec::with_capacity(eff_count.min(16));
            for _ in 0..eff_count {
                if let Some(eff_bytes) = read_mob_effect_767(r, remap, depth + 1)? {
                    kept_effects.push(eff_bytes);
                }
            }
            let mut w = Writer::new();
            w.bool(mapped_potion.is_some());
            if let Some(p) = mapped_potion {
                w.varint(p);
            }
            w.bool(color.is_some());
            if let Some(c) = color {
                w.i32(c);
            }
            w.varint(kept_effects.len() as i32);
            for eff in kept_effects {
                w.bytes(&eff);
            }
            w.bool(false); // custom_name = None (added in 1.21.2)
            upsert_component(added_out, id_777::POTION_CONTENTS, w.data);
        }
        // 32: suspicious_stew_effects -> 55 (remap mob_effect IDs)
        32 => {
            let n = r.count(r.remaining())?;
            let mut kept: Vec<(i32, i32)> = Vec::with_capacity(n.min(16));
            for _ in 0..n {
                let eff_767 = r.varint()?;
                let duration = r.varint()?;
                if let Some(eff_777) = remap.remap_mob_effect(eff_767) {
                    kept.push((eff_777, duration));
                } else {
                    let key = remap
                        .mob_effect_resource_name(eff_767)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("id_{eff_767}"));
                    diag::warn_once(
                        "dropped_stew_effect",
                        &key,
                        &format!(
                            "dropping unmapped SUSPICIOUS_STEW_EFFECTS entry '{key}' (wire id {eff_767})"
                        ),
                    );
                }
            }
            let mut w = Writer::new();
            w.varint(kept.len() as i32);
            for (eff_777, duration) in kept {
                w.varint(eff_777);
                w.varint(duration);
            }
            upsert_component(added_out, id_777::SUSPICIOUS_STEW_EFFECTS, w.data);
        }
        // 33: writable_book_content -> 56 (List<Filterable<String>>)
        33 => {
            let n = r.count(100)?;
            let mut w = Writer::new();
            w.varint(n as i32);
            for _ in 0..n {
                let raw = r.string(1024)?;
                w.string(&raw);
                let has_filtered = r.bool()?;
                w.bool(has_filtered);
                if has_filtered {
                    w.string(&r.string(1024)?);
                }
            }
            upsert_component(added_out, id_777::WRITABLE_BOOK_CONTENT, w.data);
        }
        // 34: written_book_content -> 57 (rewrite page TextComponents)
        34 => {
            let mut w = Writer::new();
            let title = r.string(32)?;
            w.string(&title);
            let has_filtered_title = r.bool()?;
            w.bool(has_filtered_title);
            if has_filtered_title {
                w.string(&r.string(32)?);
            }
            w.string(&r.string(32767)?); // author
            w.varint(r.varint()?); // generation
            let page_count = r.count(r.remaining())?;
            w.varint(page_count as i32);
            for _ in 0..page_count {
                text::translate_text_component_767_to_777(r, &mut w)?;
                let has_filtered = r.bool()?;
                w.bool(has_filtered);
                if has_filtered {
                    text::translate_text_component_767_to_777(r, &mut w)?;
                }
            }
            w.bool(r.bool()?); // resolved
            upsert_component(added_out, id_777::WRITTEN_BOOK_CONTENT, w.data);
        }
        // 35: trim -> 58 (drop show_in_tooltip; adapt direct TrimMaterial/TrimPattern)
        35 => {
            let mut w = Writer::new();
            translate_trim_material_holder_767_to_777(r, &mut w)?;
            translate_trim_pattern_holder_767_to_777(r, &mut w)?;
            let show = r.bool()?;
            if !show {
                push_hidden_unique(hidden_components, id_777::TRIM);
            }
            upsert_component(added_out, id_777::TRIM, w.data);
        }
        // 37: entity_data -> 60 (TypedEntityData<EntityType>)
        37 => {
            if let Some(bytes) = translate_typed_entity_data_767_to_777(r, true, None)? {
                upsert_component(added_out, id_777::ENTITY_DATA, bytes);
            }
        }
        // 39: block_entity_data -> 62 (TypedEntityData<BlockEntityType>)
        39 => {
            if let Some(bytes) = translate_typed_entity_data_767_to_777(r, false, None)? {
                upsert_component(added_out, id_777::BLOCK_ENTITY_DATA, bytes);
            }
        }
        // 40: instrument -> 63 (direct adds durability_damage: VarInt(0) before description)
        40 => {
            let mut w = Writer::new();
            match r.varint()? {
                0 => {
                    w.varint(0);
                    translate_sound_holder_767_to_777(r, &mut w, remap)?;
                    w.f32(r.f32()?); // use_duration
                    w.f32(r.f32()?); // range
                    w.varint(0); // durability_damage (added in 26.x)
                    text::translate_text_component_767_to_777(r, &mut w)?;
                }
                id if id > 0 => w.varint(id),
                _ => return Ok(false),
            }
            upsert_component(added_out, id_777::INSTRUMENT, w.data);
        }
        // 42: jukebox_playable -> 66 (unwrap EitherHolder<JukeboxSong>, drop show_in_tooltip)
        42 => {
            let has_holder = r.bool()?;
            let mut encoded: Option<Vec<u8>> = None;
            if has_holder {
                let mut w = Writer::new();
                match r.varint()? {
                    0 => {
                        w.varint(0);
                        translate_sound_holder_767_to_777(r, &mut w, remap)?;
                        text::translate_text_component_767_to_777(r, &mut w)?;
                        w.f32(r.f32()?); // length_in_seconds
                        w.varint(r.varint()?); // comparator_output
                    }
                    id if id > 0 => w.varint(id),
                    _ => return Ok(false),
                }
                encoded = Some(w.data);
            } else {
                // ResourceKey string has no direct 777 wire representation without dynamic name->id map.
                let _song_key = r.string(32767)?;
            }
            let show = r.bool()?;
            if !show {
                push_hidden_unique(hidden_components, id_777::JUKEBOX_PLAYABLE);
            }
            if let Some(bytes) = encoded {
                upsert_component(added_out, id_777::JUKEBOX_PLAYABLE, bytes);
            }
        }
        // 44: lodestone_tracker -> 69
        44 => {
            let mut w = Writer::new();
            let has_pos = r.bool()?;
            w.bool(has_pos);
            if has_pos {
                w.string(&r.string(32767)?);
                w.i64(r.i64()?);
            }
            w.bool(r.bool()?); // tracked
            upsert_component(added_out, id_777::LODESTONE_TRACKER, w.data);
        }
        // 45: firework_explosion -> 70
        45 => {
            let mut w = Writer::new();
            copy_firework_explosion(r, &mut w)?;
            upsert_component(added_out, id_777::FIREWORK_EXPLOSION, w.data);
        }
        // 46: fireworks -> 71
        46 => {
            let mut w = Writer::new();
            w.varint(r.varint()?); // flight_duration
            let n = r.count(256)?;
            w.varint(n as i32);
            for _ in 0..n {
                copy_firework_explosion(r, &mut w)?;
            }
            upsert_component(added_out, id_777::FIREWORKS, w.data);
        }
        // 47: profile -> 72 (Partial profile tag 0 + empty SkinPatch)
        47 => {
            let mut w = Writer::new();
            w.u8(0); // partial profile
            let has_name = r.bool()?;
            w.bool(has_name);
            if has_name {
                w.string(&r.string(64)?);
            }
            let has_uuid = r.bool()?;
            w.bool(has_uuid);
            if has_uuid {
                w.uuid(r.uuid()?);
            }
            let prop_count = r.count(1024)?;
            w.varint(prop_count as i32);
            for _ in 0..prop_count {
                w.string(&r.string(32767)?);
                w.string(&r.string(32767)?);
                let has_sig = r.bool()?;
                w.bool(has_sig);
                if has_sig {
                    w.string(&r.string(32767)?);
                }
            }
            // Empty SkinPatch: body, cape, elytra, slim all absent.
            w.bool(false);
            w.bool(false);
            w.bool(false);
            w.bool(false);
            upsert_component(added_out, id_777::PROFILE, w.data);
        }
        // 48: note_block_sound -> 73
        48 => {
            let mut w = Writer::new();
            w.string(&r.string(32767)?);
            upsert_component(added_out, id_777::NOTE_BLOCK_SOUND, w.data);
        }
        // 49: banner_patterns -> 74
        49 => {
            let n = r.count(r.remaining())?;
            let mut w = Writer::new();
            w.varint(n as i32);
            for _ in 0..n {
                match r.varint()? {
                    0 => {
                        w.varint(0);
                        w.string(&r.string(32767)?); // asset_id
                        w.string(&r.string(32767)?); // translation_key
                    }
                    id if id > 0 => w.varint(id),
                    _ => return Ok(false),
                }
                w.varint(r.varint()?); // dye color id
            }
            upsert_component(added_out, id_777::BANNER_PATTERNS, w.data);
        }
        // 51: pot_decorations (List<ItemId> <= 4) -> 76 (4 x Option<ItemStackTemplate>)
        51 => {
            let n = r.count(4)?;
            let mut ids = Vec::with_capacity(n);
            for _ in 0..n {
                ids.push(r.varint()?);
            }
            let mut w = Writer::new();
            for i in 0..4 {
                if let Some(&item_767) = ids.get(i) {
                    let outcome = remap.remap_item_detailed(item_767, registry);
                    if outcome.mapped_item.is_some() {
                        *stripped_modded = true;
                    }
                    let mapped = outcome.item_id_777;
                    if mapped > 0 {
                        w.bool(true);
                        w.varint(mapped);
                        w.varint(1);
                        w.varint(0);
                        w.varint(0);
                        continue;
                    }
                }
                w.bool(false);
            }
            upsert_component(added_out, id_777::POT_DECORATIONS, w.data);
        }
        // 52: container (List<OptionalItemStack>) -> 77 (List<Option<ItemStackTemplate>>)
        52 => {
            let n = r.count(256)?;
            let mut slots: Vec<Option<Vec<u8>>> = Vec::with_capacity(n.min(64));
            let mut ok = true;
            for _ in 0..n {
                let count = r.varint()?;
                if count <= 0 {
                    slots.push(None);
                    continue;
                }
                if depth + 1 >= MAX_SLOT_DEPTH {
                    diag::warn_once(
                        "slot_depth_exceeded",
                        "container_component",
                        &format!(
                            "nested CONTAINER component depth reached MAX_SLOT_DEPTH ({MAX_SLOT_DEPTH}); truncating item patch"
                        ),
                    );
                    let _ = r.take_rest();
                    ok = false;
                    break;
                }
                let item_id = r.varint()?;
                let outcome = remap.remap_item_detailed(item_id, registry);
                let (mut added, removed, inner_ok, inner_stripped) =
                    translate_patch_767_to_777(r, remap, registry, depth + 1)?;
                if inner_stripped || outcome.mapped_item.is_some() {
                    *stripped_modded = true;
                }
                apply_mapped_item_metadata(&outcome, &mut added, remap);
                let mut sw = Writer::new();
                sw.varint(outcome.item_id_777);
                sw.varint(count);
                write_patch_for_target(&mut sw, &added, &removed, remap.target);
                slots.push(Some(sw.data));
                if !inner_ok {
                    ok = false;
                    break;
                }
            }
            let mut w = Writer::new();
            w.varint(slots.len() as i32);
            for slot in slots {
                match slot {
                    Some(bytes) => {
                        w.bool(true);
                        w.bytes(&bytes);
                    }
                    None => w.bool(false),
                }
            }
            upsert_component(added_out, id_777::CONTAINER, w.data);
            if !ok {
                return Ok(false);
            }
        }
        // 53: block_state -> 78
        53 => {
            let n = r.count(r.remaining())?;
            let mut w = Writer::new();
            w.varint(n as i32);
            for _ in 0..n {
                w.string(&r.string(32767)?);
                w.string(&r.string(32767)?);
            }
            upsert_component(added_out, id_777::BLOCK_STATE, w.data);
        }
        // 54: bees -> 79 (TypedEntityData<EntityType> + ticks_in_hive + min_ticks_in_hive)
        54 => {
            let n = r.count(r.remaining())?;
            let default_bee = vanilla_entity_name_to_777("minecraft:bee");
            let mut kept: Vec<(Vec<u8>, i32, i32)> = Vec::with_capacity(n.min(16));
            for _ in 0..n {
                let data = translate_typed_entity_data_767_to_777(r, true, default_bee)?;
                let ticks_in_hive = r.varint()?;
                let min_ticks_in_hive = r.varint()?;
                if let Some(bytes) = data {
                    kept.push((bytes, ticks_in_hive, min_ticks_in_hive));
                }
            }
            let mut w = Writer::new();
            w.varint(kept.len() as i32);
            for (bytes, ticks, min_ticks) in kept {
                w.bytes(&bytes);
                w.varint(ticks);
                w.varint(min_ticks);
            }
            upsert_component(added_out, id_777::BEES, w.data);
        }
        _ => {
            let name = remap
                .data_component_type_name(wire_comp_id)
                .unwrap_or_else(|| format!("unknown:component_{wire_comp_id}"));
            diag::warn_once(
                "unknown_data_component",
                &name,
                &format!(
                    "unhandled canonical data component '{name}' (wire id {wire_comp_id}); truncating item patch"
                ),
            );
            let _ = r.take_rest();
            return Ok(false);
        }
    }
    Ok(true)
}

fn translate_block_holder_set_767_to_777(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<()> {
    let tag_or_len = r.varint()?;
    if tag_or_len < 0 {
        return Err(WireError::LimitExceeded("negative holder set size"));
    }
    if tag_or_len == 0 {
        w.varint(0);
        w.string(&r.string(32767)?);
        return Ok(());
    }
    let count = (tag_or_len - 1) as usize;
    if count > r.remaining() {
        return Err(WireError::UnexpectedEof);
    }
    let mut kept = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        let block_767 = r.varint()?;
        if block_767 >= 0 {
            if let Some(block_777) = remap.remap_block_registry_opt(block_767 as u32, registry) {
                kept.push(block_777 as i32);
            }
        }
    }
    w.varint((kept.len() + 1) as i32);
    for id in kept {
        w.varint(id);
    }
    Ok(())
}

fn translate_block_predicate_767_to_777(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<()> {
    let has_blocks = r.bool()?;
    w.bool(has_blocks);
    if has_blocks {
        translate_block_holder_set_767_to_777(r, w, remap, registry)?;
    }
    let has_props = r.bool()?;
    w.bool(has_props);
    if has_props {
        let n = r.count(r.remaining())?;
        w.varint(n as i32);
        for _ in 0..n {
            w.string(&r.string(32767)?);
            let is_exact = r.bool()?;
            w.bool(is_exact);
            if is_exact {
                w.string(&r.string(32767)?);
            } else {
                let has_min = r.bool()?;
                w.bool(has_min);
                if has_min {
                    w.string(&r.string(32767)?);
                }
                let has_max = r.bool()?;
                w.bool(has_max);
                if has_max {
                    w.string(&r.string(32767)?);
                }
            }
        }
    }
    let has_nbt = r.bool()?;
    w.bool(has_nbt);
    if has_nbt {
        w.bytes(read_nbt_raw(r)?);
    }
    // 777 appends DataComponentMatchers (exact_count = 0, partial_count = 0).
    w.varint(0);
    w.varint(0);
    Ok(())
}

fn read_mob_effect_767(
    r: &mut Reader<'_>,
    remap: &RemapTable,
    depth: usize,
) -> WireResult<Option<Vec<u8>>> {
    let effect_767 = r.varint()?;
    let mut details = Writer::new();
    read_effect_details(r, &mut details, depth)?;
    let Some(effect_777) = remap.remap_mob_effect(effect_767) else {
        let key = remap
            .mob_effect_resource_name(effect_767)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("id_{effect_767}"));
        diag::warn_once(
            "dropped_mob_effect",
            &key,
            &format!("dropping unmapped mob effect '{key}' (wire id {effect_767})"),
        );
        return Ok(None);
    };
    let mut w = Writer::with_capacity(details.data.len() + 5);
    w.varint(effect_777);
    w.bytes(&details.data);
    Ok(Some(w.data))
}

fn read_effect_details(r: &mut Reader<'_>, w: &mut Writer, depth: usize) -> WireResult<()> {
    if depth >= MAX_SLOT_DEPTH {
        return Err(WireError::LimitExceeded("mob effect nesting too deep"));
    }
    w.varint(r.varint()?); // amplifier
    w.varint(r.varint()?); // duration
    w.bool(r.bool()?); // ambient
    w.bool(r.bool()?); // show_particles
    w.bool(r.bool()?); // show_icon
    let has_hidden = r.bool()?;
    w.bool(has_hidden);
    if has_hidden {
        read_effect_details(r, w, depth + 1)?;
    }
    Ok(())
}

fn translate_sound_holder_767_to_777(
    r: &mut Reader<'_>,
    w: &mut Writer,
    remap: &RemapTable,
) -> WireResult<()> {
    match r.varint()? {
        0 => {
            w.varint(0);
            w.string(&r.string(32767)?);
            let has_range = r.bool()?;
            w.bool(has_range);
            if has_range {
                w.f32(r.f32()?);
            }
        }
        id if id > 0 => {
            let sound_767 = id - 1;
            if let Some(sound_777) = remap.remap_sound(sound_767) {
                w.varint(sound_777 + 1);
            } else if let Some(name) = remap.sound_resource_name(sound_767) {
                w.varint(0);
                w.string(&name);
                w.bool(false);
            } else {
                w.varint(eat_sound_holder_for_target(remap));
            }
        }
        _ => return Err(WireError::LimitExceeded("negative sound holder id")),
    }
    Ok(())
}

fn translate_trim_material_holder_767_to_777(
    r: &mut Reader<'_>,
    w: &mut Writer,
) -> WireResult<()> {
    match r.varint()? {
        0 => {
            let asset_name = r.string(32767)?;
            let _ingredient_item = r.varint()?;
            let _item_model_index = r.f32()?;
            let override_count = r.count(r.remaining())?;
            for _ in 0..override_count {
                let _armor_material_id = r.varint()?;
                let _override_asset = r.string(32767)?;
            }
            let desc = read_nbt_value(r)?;
            let palette_id = if asset_name.contains(':') {
                asset_name
            } else {
                format!("minecraft:{asset_name}")
            };
            w.varint(0);
            w.string(&palette_id);
            write_nbt_value(w, &text::rewrite_text_component_nbt(desc));
        }
        id if id > 0 => w.varint(id),
        _ => return Err(WireError::LimitExceeded("negative trim material holder id")),
    }
    Ok(())
}

fn translate_trim_pattern_holder_767_to_777(
    r: &mut Reader<'_>,
    w: &mut Writer,
) -> WireResult<()> {
    match r.varint()? {
        0 => {
            let asset_id = r.string(32767)?;
            let _template_item = r.varint()?;
            let desc = read_nbt_value(r)?;
            let decal = r.bool()?;
            w.varint(0);
            w.string(&asset_id);
            write_nbt_value(w, &text::rewrite_text_component_nbt(desc));
            w.bool(decal);
        }
        id if id > 0 => w.varint(id),
        _ => return Err(WireError::LimitExceeded("negative trim pattern holder id")),
    }
    Ok(())
}

fn translate_typed_entity_data_767_to_777(
    r: &mut Reader<'_>,
    is_entity: bool,
    default_type_id: Option<i32>,
) -> WireResult<Option<Vec<u8>>> {
    let val = read_nbt_value(r)?;
    let NbtValue::Compound(mut map) = val else {
        return Ok(None);
    };
    let explicit_id = match map.remove("id") {
        Some(NbtValue::String(s)) => Some(s),
        _ => None,
    };
    let type_id = match explicit_id {
        Some(ref s) if is_entity => vanilla_entity_name_to_777(s),
        Some(ref s) => vanilla_block_entity_type_name_to_777(s),
        None => default_type_id,
    };
    let Some(type_id) = type_id else {
        let kind = if is_entity { "entity" } else { "block_entity" };
        let id_label = explicit_id.as_deref().unwrap_or("missing_id");
        diag::warn_once(
            "dropped_typed_entity_data",
            &format!("{kind}:{id_label}"),
            &format!("dropping typed {kind} NBT data for unmapped id '{id_label}'"),
        );
        return Ok(None);
    };
    let mut w = Writer::new();
    w.varint(type_id);
    write_nbt_value(&mut w, &NbtValue::Compound(map));
    Ok(Some(w.data))
}

fn copy_firework_explosion(r: &mut Reader<'_>, w: &mut Writer) -> WireResult<()> {
    w.varint(r.varint()?); // shape
    let colors = r.count(1024)?;
    w.varint(colors as i32);
    for _ in 0..colors {
        w.i32(r.i32()?);
    }
    let fades = r.count(1024)?;
    w.varint(fades as i32);
    for _ in 0..fades {
        w.i32(r.i32()?);
    }
    w.bool(r.bool()?); // has_trail
    w.bool(r.bool()?); // has_twinkle
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_registries::{
        map_vanilla_attribute_767_to_777, map_vanilla_block_767_to_777,
        map_vanilla_mob_effect_767_to_777, map_vanilla_potion_767_to_777,
    };
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn read_patch_777(r: &mut Reader<'_>) -> (Vec<(i32, Vec<u8>)>, Vec<i32>) {
        // Not length-prefixed; helper used when tests inspect single-component slots.
        let added = r.count(256).unwrap();
        let removed = r.count(256).unwrap();
        let mut out_added = Vec::new();
        for _ in 0..added {
            let id = r.varint().unwrap();
            out_added.push((id, r.take_rest().to_vec()));
        }
        let mut out_removed = Vec::new();
        for _ in 0..removed {
            out_removed.push(r.varint().unwrap());
        }
        (out_added, out_removed)
    }

    fn make_slot_bytes(item_id: i32, added: &[(i32, &[u8])], removed: &[i32]) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(1);
        w.varint(item_id);
        w.varint(added.len() as i32);
        w.varint(removed.len() as i32);
        for (id, data) in added {
            w.varint(*id);
            w.bytes(data);
        }
        for id in removed {
            w.varint(*id);
        }
        w.data
    }

    fn make_legacy_click_text(label: &str) -> Vec<u8> {
        let mut click = BTreeMap::new();
        click.insert("action".to_owned(), NbtValue::String("run_command".to_owned()));
        click.insert("value".to_owned(), NbtValue::String("/say hi".to_owned()));
        let mut m = BTreeMap::new();
        m.insert("text".to_owned(), NbtValue::String(label.to_owned()));
        m.insert("clickEvent".to_owned(), NbtValue::Compound(click));
        let mut w = Writer::new();
        write_nbt_value(&mut w, &NbtValue::Compound(m));
        w.data
    }

    fn assert_rewritten_click_text(r: &mut Reader<'_>, expected_label: &str) {
        let NbtValue::Compound(m) = read_nbt_value(r).unwrap() else {
            panic!("expected compound text component");
        };
        assert_eq!(m.get("text"), Some(&NbtValue::String(expected_label.to_owned())));
        assert!(!m.contains_key("clickEvent"));
        let Some(NbtValue::Compound(click)) = m.get("click_event") else {
            panic!("expected click_event");
        };
        assert_eq!(click.get("command"), Some(&NbtValue::String("/say hi".to_owned())));
    }

    #[test]
    fn unbreakable_custom_name_item_name_lore_and_tooltip_display_fold() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();

        let name_bytes = make_legacy_click_text("Blade");
        let item_name_bytes = make_legacy_click_text("Excalibur");
        let mut lore_w = Writer::new();
        lore_w.varint(1);
        lore_w.bytes(&make_legacy_click_text("Line 1"));

        let mut ench_w = Writer::new();
        ench_w.varint(1);
        ench_w.varint(5);
        ench_w.varint(3);
        ench_w.bool(false); // show_in_tooltip = false -> fold 13

        let slot = make_slot_bytes(
            42,
            &[
                (4, &[0]), // unbreakable, show=false -> fold 4
                (5, &name_bytes),
                (6, &item_name_bytes),
                (7, &lore_w.data),
                (9, &ench_w.data),
                (15, &[]), // hide_tooltip
            ],
            &[],
        );

        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());
        assert_eq!(r.remaining(), 0);

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 69); // item 42 -> 69 in 26.3
        assert_eq!(or.varint().unwrap(), 6); // 4, 6, 9, 11, 13, 18
        assert_eq!(or.varint().unwrap(), 0);

        // 4: unbreakable (Unit)
        assert_eq!(or.varint().unwrap(), id_777::UNBREAKABLE);
        // 6: custom_name
        assert_eq!(or.varint().unwrap(), id_777::CUSTOM_NAME);
        assert_rewritten_click_text(&mut or, "Blade");
        // 9: item_name
        assert_eq!(or.varint().unwrap(), id_777::ITEM_NAME);
        assert_rewritten_click_text(&mut or, "Excalibur");
        // 11: lore
        assert_eq!(or.varint().unwrap(), id_777::LORE);
        assert_eq!(or.varint().unwrap(), 1);
        assert_rewritten_click_text(&mut or, "Line 1");
        // 13: enchantments (no trailing show_in_tooltip)
        assert_eq!(or.varint().unwrap(), id_777::ENCHANTMENTS);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 5);
        assert_eq!(or.varint().unwrap(), 3);
        // 18: synthesized tooltip_display (single entry, hide=true, hidden=[4, 13])
        assert_eq!(or.varint().unwrap(), id_777::TOOLTIP_DISPLAY);
        assert!(or.bool().unwrap());
        assert_eq!(or.varint().unwrap(), 2);
        assert_eq!(or.varint().unwrap(), id_777::UNBREAKABLE);
        assert_eq!(or.varint().unwrap(), id_777::ENCHANTMENTS);
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn hide_additional_tooltip_and_map_color_and_removed_remapping() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();
        let slot = make_slot_bytes(
            10,
            &[(14, &[]), (25, &0x00FF_00AA_i32.to_be_bytes())], // hide_additional + map_color
            &[12, 15, 25, 21, 99], // attr->16, hide->drop, map_color->drop, fire_res->27, unknown->drop
        );
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());
        assert_eq!(r.remaining(), 0);

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 10);
        assert_eq!(or.varint().unwrap(), 1); // only tooltip_display (map_color dropped!)
        assert_eq!(or.varint().unwrap(), 2); // removed: [16, 27]
        assert_eq!(or.varint().unwrap(), id_777::TOOLTIP_DISPLAY);
        assert!(!or.bool().unwrap());
        let hlen = or.varint().unwrap() as usize;
        assert_eq!(hlen, HIDE_ADDITIONAL_TOOLTIP_777_IDS.len());
        let mut hidden = Vec::new();
        for _ in 0..hlen {
            hidden.push(or.varint().unwrap());
        }
        assert_eq!(hidden, HIDE_ADDITIONAL_TOOLTIP_777_IDS);
        assert_eq!(or.varint().unwrap(), id_777::ATTRIBUTE_MODIFIERS);
        assert_eq!(or.varint().unwrap(), id_777::DAMAGE_RESISTANT);
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn attribute_modifiers_and_custom_model_data_translate() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();

        // In 767: attribute_id 0 = armor (wait, verify via map_vanilla_attribute_767_to_777).
        let attr_767 = 0;
        let expected_attr_777 = map_vanilla_attribute_767_to_777(attr_767).unwrap();
        let mut attr_w = Writer::new();
        attr_w.varint(1);
        attr_w.varint(attr_767);
        attr_w.string("minecraft:base_armor");
        attr_w.f64(6.0);
        attr_w.varint(0);
        attr_w.varint(6); // chest
        attr_w.bool(true);

        let mut cmd_w = Writer::new();
        cmd_w.varint(42);

        let slot = make_slot_bytes(10, &[(12, &attr_w.data), (13, &cmd_w.data)], &[]);
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 10);
        assert_eq!(or.varint().unwrap(), 2);
        assert_eq!(or.varint().unwrap(), 0);
        // attribute_modifiers
        assert_eq!(or.varint().unwrap(), id_777::ATTRIBUTE_MODIFIERS);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), expected_attr_777);
        assert_eq!(or.string(256).unwrap(), "minecraft:base_armor");
        assert_eq!(or.f64().unwrap(), 6.0);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 6);
        assert_eq!(or.varint().unwrap(), 0); // Display.Default
        // custom_model_data
        assert_eq!(or.varint().unwrap(), id_777::CUSTOM_MODEL_DATA);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.f32().unwrap(), 42.0);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn food_splits_into_food_consumable_and_use_remainder_and_fire_resistant() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();

        let mut food_w = Writer::new();
        food_w.varint(6); // nutrition
        food_w.f32(0.6); // saturation
        food_w.bool(true); // can_always_eat
        food_w.f32(1.6); // eat_seconds
        // using_converts_to = Some(bowl) (item 42 -> 69)
        food_w.bool(true);
        food_w.varint(1); // count
        food_w.varint(42); // item
        food_w.varint(0);
        food_w.varint(0);
        // 1 effect (id=0, amp=1, dur=200, ambient=false, particles=true, icon=true, hidden=None, prob=0.5)
        food_w.varint(1);
        food_w.varint(0);
        food_w.varint(1);
        food_w.varint(200);
        food_w.bool(false);
        food_w.bool(true);
        food_w.bool(true);
        food_w.bool(false);
        food_w.f32(0.5);

        let slot = make_slot_bytes(10, &[(20, &food_w.data), (21, &[])], &[]);
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 10);
        assert_eq!(or.varint().unwrap(), 4); // FOOD, CONSUMABLE, USE_REMAINDER, DAMAGE_RESISTANT
        assert_eq!(or.varint().unwrap(), 0);
        // FOOD
        assert_eq!(or.varint().unwrap(), id_777::FOOD);
        assert_eq!(or.varint().unwrap(), 6);
        assert_eq!(or.f32().unwrap(), 0.6);
        assert!(or.bool().unwrap());
        // CONSUMABLE
        assert_eq!(or.varint().unwrap(), id_777::CONSUMABLE);
        assert_eq!(or.f32().unwrap(), 1.6);
        assert_eq!(or.varint().unwrap(), 1); // eat
        assert_eq!(or.varint().unwrap(), eat_sound_holder_777());
        assert!(or.bool().unwrap()); // particles
        assert_eq!(or.varint().unwrap(), 1); // 1 consume effect
        assert_eq!(or.varint().unwrap(), 0); // apply_effects
        assert_eq!(or.varint().unwrap(), 1); // 1 effect
        assert_eq!(
            or.varint().unwrap(),
            map_vanilla_mob_effect_767_to_777(0).unwrap()
        );
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 200);
        assert!(!or.bool().unwrap());
        assert!(or.bool().unwrap());
        assert!(or.bool().unwrap());
        assert!(!or.bool().unwrap());
        assert_eq!(or.f32().unwrap(), 0.5);
        // USE_REMAINDER (ItemStackTemplate: item before count!)
        assert_eq!(or.varint().unwrap(), id_777::USE_REMAINDER);
        assert_eq!(or.varint().unwrap(), 69);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0);
        // DAMAGE_RESISTANT
        assert_eq!(or.varint().unwrap(), id_777::DAMAGE_RESISTANT);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.string(64).unwrap(), "minecraft:is_fire");
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn tool_remaps_blocks_and_appends_creative_bool() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();
        let mut tw = Writer::new();
        tw.varint(1); // 1 rule
        tw.varint(2); // list of 1 block (len + 1)
        tw.varint(1); // stone (767 id 1)
        tw.bool(true);
        tw.f32(8.0);
        tw.bool(true);
        tw.bool(true);
        tw.f32(1.0); // default speed
        tw.varint(1); // damage_per_block

        let slot = make_slot_bytes(10, &[(22, &tw.data)], &[]);
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 10);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), id_777::TOOL);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 2);
        assert_eq!(or.varint().unwrap(), map_vanilla_block_767_to_777(1).unwrap() as i32);
        assert!(or.bool().unwrap());
        assert_eq!(or.f32().unwrap(), 8.0);
        assert!(or.bool().unwrap());
        assert!(or.bool().unwrap());
        assert_eq!(or.f32().unwrap(), 1.0);
        assert_eq!(or.varint().unwrap(), 1);
        assert!(or.bool().unwrap()); // can_destroy_blocks_in_creative
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn nested_charged_projectiles_bundle_contents_and_container_convert_to_templates() {
        let mut reg = BridgeRegistry::new();
        reg.register_item_mapper("create".into(), Arc::new(|_| Some(888)));
        let mut remap = RemapTable::new();
        remap.record_item(2_000, "create:bolt".into());

        // charged_projectiles: 1 modded bolt
        let mut cp = Writer::new();
        cp.varint(1);
        cp.varint(3);
        cp.varint(2_000);
        cp.varint(0);
        cp.varint(0);

        // bundle_contents: 1 vanilla item 42 -> 69
        let mut bc = Writer::new();
        bc.varint(1);
        bc.varint(2);
        bc.varint(42);
        bc.varint(0);
        bc.varint(0);

        // container: [empty, item 42]
        let mut ct = Writer::new();
        ct.varint(2);
        ct.varint(0);
        ct.varint(5);
        ct.varint(42);
        ct.varint(0);
        ct.varint(0);

        let slot = make_slot_bytes(10, &[(29, &cp.data), (30, &bc.data), (52, &ct.data)], &[]);
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 10);
        assert_eq!(or.varint().unwrap(), 3);
        assert_eq!(or.varint().unwrap(), 0);
        // charged_projectiles (item before count!)
        assert_eq!(or.varint().unwrap(), id_777::CHARGED_PROJECTILES);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 888);
        assert_eq!(or.varint().unwrap(), 3);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0);
        // bundle_contents
        assert_eq!(or.varint().unwrap(), id_777::BUNDLE_CONTENTS);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 69);
        assert_eq!(or.varint().unwrap(), 2);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0);
        // container (Option<ItemStackTemplate>)
        assert_eq!(or.varint().unwrap(), id_777::CONTAINER);
        assert_eq!(or.varint().unwrap(), 2);
        assert!(!or.bool().unwrap());
        assert!(or.bool().unwrap());
        assert_eq!(or.varint().unwrap(), 69);
        assert_eq!(or.varint().unwrap(), 5);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn potion_contents_stew_effects_and_written_book_translate() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();

        // potion_contents (767 has NO custom_name!)
        let mut pot = Writer::new();
        pot.bool(true);
        pot.varint(5); // potion 5
        pot.bool(true);
        pot.i32(0x112233);
        pot.varint(0); // 0 custom effects

        // suspicious_stew_effects
        let mut stew = Writer::new();
        stew.varint(1);
        stew.varint(0); // speed
        stew.varint(160);

        // written_book_content
        let mut book = Writer::new();
        book.string("Guide");
        book.bool(false);
        book.string("Capy");
        book.varint(0);
        book.varint(1);
        book.bytes(&make_legacy_click_text("Page 1"));
        book.bool(true);
        book.bytes(&make_legacy_click_text("Filtered 1"));
        book.bool(true);

        let slot = make_slot_bytes(
            10,
            &[(31, &pot.data), (32, &stew.data), (34, &book.data)],
            &[],
        );
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 10);
        assert_eq!(or.varint().unwrap(), 3);
        assert_eq!(or.varint().unwrap(), 0);
        // potion_contents
        assert_eq!(or.varint().unwrap(), id_777::POTION_CONTENTS);
        assert!(or.bool().unwrap());
        assert_eq!(or.varint().unwrap(), map_vanilla_potion_767_to_777(5).unwrap());
        assert!(or.bool().unwrap());
        assert_eq!(or.i32().unwrap(), 0x112233);
        assert_eq!(or.varint().unwrap(), 0);
        assert!(!or.bool().unwrap()); // custom_name = None appended!
        // suspicious_stew_effects
        assert_eq!(or.varint().unwrap(), id_777::SUSPICIOUS_STEW_EFFECTS);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), map_vanilla_mob_effect_767_to_777(0).unwrap());
        assert_eq!(or.varint().unwrap(), 160);
        // written_book_content
        assert_eq!(or.varint().unwrap(), id_777::WRITTEN_BOOK_CONTENT);
        assert_eq!(or.string(32).unwrap(), "Guide");
        assert!(!or.bool().unwrap());
        assert_eq!(or.string(64).unwrap(), "Capy");
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 1);
        assert_rewritten_click_text(&mut or, "Page 1");
        assert!(or.bool().unwrap());
        assert_rewritten_click_text(&mut or, "Filtered 1");
        assert!(or.bool().unwrap());
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn entity_data_block_entity_data_profile_pot_decorations_and_trim_translate() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();

        // entity_data: zombie
        let mut em = BTreeMap::new();
        em.insert("id".to_owned(), NbtValue::String("minecraft:zombie".to_owned()));
        em.insert("CustomNameVisible".to_owned(), NbtValue::Byte(1));
        let mut ed = Writer::new();
        write_nbt_value(&mut ed, &NbtValue::Compound(em));

        // block_entity_data: chest
        let mut bem = BTreeMap::new();
        bem.insert("id".to_owned(), NbtValue::String("minecraft:chest".to_owned()));
        bem.insert("CustomName".to_owned(), NbtValue::String("Stash".to_owned()));
        let mut bed = Writer::new();
        write_nbt_value(&mut bed, &NbtValue::Compound(bem));

        // profile
        let mut prof = Writer::new();
        prof.bool(true);
        prof.string("Notch");
        prof.bool(true);
        prof.uuid(0x0102_0304_0506_0708_090A_0B0C_0D0E_0F10);
        prof.varint(1);
        prof.string("textures");
        prof.string("abc");
        prof.bool(false);

        // pot_decorations: 2 items (item 42 -> 69, item 42 -> 69)
        let mut pd = Writer::new();
        pd.varint(2);
        pd.varint(42);
        pd.varint(42);

        // trim: direct material (with item_model_index + 1 override) and ref pattern 2, show=false
        let mut tr = Writer::new();
        tr.varint(0); // direct material
        tr.string("gold");
        tr.varint(1); // ingredient
        tr.f32(0.5); // item_model_index
        tr.varint(1); // 1 override
        tr.varint(0);
        tr.string("gold_darker");
        write_nbt_value(&mut tr, &NbtValue::String("Gold".to_owned()));
        tr.varint(2); // pattern ref
        tr.bool(false); // show_in_tooltip = false

        let slot = make_slot_bytes(
            10,
            &[
                (35, &tr.data),
                (37, &ed.data),
                (39, &bed.data),
                (47, &prof.data),
                (51, &pd.data),
            ],
            &[],
        );
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut out, &remap, &reg).unwrap());

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 10);
        assert_eq!(or.varint().unwrap(), 6); // 58, 60, 62, 72, 76, 18
        assert_eq!(or.varint().unwrap(), 0);
        // trim
        assert_eq!(or.varint().unwrap(), id_777::TRIM);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.string(64).unwrap(), "minecraft:gold");
        assert_eq!(read_nbt_value(&mut or).unwrap(), NbtValue::String("Gold".to_owned()));
        assert_eq!(or.varint().unwrap(), 2);
        // entity_data
        assert_eq!(or.varint().unwrap(), id_777::ENTITY_DATA);
        assert_eq!(or.varint().unwrap(), vanilla_entity_name_to_777("minecraft:zombie").unwrap());
        let NbtValue::Compound(em_out) = read_nbt_value(&mut or).unwrap() else {
            panic!("expected entity compound");
        };
        assert!(!em_out.contains_key("id"));
        assert_eq!(em_out.get("CustomNameVisible"), Some(&NbtValue::Byte(1)));
        // block_entity_data
        assert_eq!(or.varint().unwrap(), id_777::BLOCK_ENTITY_DATA);
        assert_eq!(
            or.varint().unwrap(),
            vanilla_block_entity_type_name_to_777("minecraft:chest").unwrap()
        );
        let NbtValue::Compound(bem_out) = read_nbt_value(&mut or).unwrap() else {
            panic!("expected block entity compound");
        };
        assert!(!bem_out.contains_key("id"));
        // profile
        assert_eq!(or.varint().unwrap(), id_777::PROFILE);
        assert_eq!(or.u8().unwrap(), 0); // partial
        assert!(or.bool().unwrap());
        assert_eq!(or.string(64).unwrap(), "Notch");
        assert!(or.bool().unwrap());
        assert_eq!(or.uuid().unwrap(), 0x0102_0304_0506_0708_090A_0B0C_0D0E_0F10);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.string(64).unwrap(), "textures");
        assert_eq!(or.string(64).unwrap(), "abc");
        assert!(!or.bool().unwrap());
        assert!(!or.bool().unwrap());
        assert!(!or.bool().unwrap());
        assert!(!or.bool().unwrap());
        assert!(!or.bool().unwrap());
        // pot_decorations (4 options)
        assert_eq!(or.varint().unwrap(), id_777::POT_DECORATIONS);
        for _ in 0..2 {
            assert!(or.bool().unwrap());
            assert_eq!(or.varint().unwrap(), 69);
            assert_eq!(or.varint().unwrap(), 1);
            assert_eq!(or.varint().unwrap(), 0);
            assert_eq!(or.varint().unwrap(), 0);
        }
        assert!(!or.bool().unwrap());
        assert!(!or.bool().unwrap());
        // tooltip_display
        assert_eq!(or.varint().unwrap(), id_777::TOOLTIP_DISPLAY);
        assert!(!or.bool().unwrap());
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), id_777::TRIM);
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn hashed_slot_and_delimited_slot_round_trip() {
        let mut hw = Writer::new();
        hw.bool(true);
        hw.varint(69);
        hw.varint(4);
        hw.varint(3);
        hw.varint(3);
        hw.i32(11);
        hw.varint(6);
        hw.i32(99);
        hw.varint(3);
        hw.i32(-7); // overwrites id 3
        hw.varint(3);
        hw.varint(13);
        hw.varint(19);
        hw.varint(13); // duplicate

        let mut hr = Reader::new(&hw.data);
        let parsed = read_hashed_slot_777(&mut hr).unwrap().unwrap();
        assert_eq!(hr.remaining(), 0);
        assert_eq!(
            parsed,
            HashedSlot777 {
                item_id_777: 69,
                count: 4,
                added_hashes: vec![(3, -7), (6, 99)],
                removed: vec![13, 19],
            }
        );

        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();
        let mut dw = Writer::new();
        dw.varint(2); // count
        dw.varint(69); // 777 item -> 767 item 42
        dw.varint(3); // 3 length-prefixed components: damage, tooltip_display(hide=true, [4]), unknown(120)
        dw.varint(0);
        // damage = 9
        dw.varint(id_777::DAMAGE);
        dw.byte_array(&[9]);
        // tooltip_display: hide=true, hidden=[4]
        dw.varint(id_777::TOOLTIP_DISPLAY);
        dw.byte_array(&[1, 1, 4]);
        // unknown 26.3 component 120
        dw.varint(120);
        dw.byte_array(&[0xDE, 0xAD, 0xBE, 0xEF]);

        let mut dr = Reader::new(&dw.data);
        let mut out = Writer::new();
        translate_delimited_slot_777_to_767(&mut dr, &mut out, &remap, &reg).unwrap();
        assert_eq!(dr.remaining(), 0);

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 2);
        assert_eq!(or.varint().unwrap(), 42);
        assert_eq!(or.varint().unwrap(), 2); // damage + hide_tooltip
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 3);
        assert_eq!(or.varint().unwrap(), 9);
        assert_eq!(or.varint().unwrap(), 15);
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn unknown_modded_component_preserves_prior_components_and_drains() {
        let reg = BridgeRegistry::new();
        let remap = RemapTable::new();
        let mut slot = make_slot_bytes(
            42,
            &[
                (3, &[7]), // valid damage = 7
                (99, &[0xDE, 0xAD, 0xBE, 0xEF]), // unknown modded component
            ],
            &[],
        );
        slot.extend_from_slice(&[1, 10, 0, 0]); // trailing next slot

        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        let meta = translate_slot_767_to_777_with_meta(&mut r, &mut out, &remap, &reg).unwrap();
        assert!(!meta.synced);
        assert_eq!(meta.raw_767, vec![0]);
        assert_eq!(meta.item_777, Some((69, 1)));
        assert_eq!(r.remaining(), 0);

        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 69);
        let (added, removed) = read_patch_777(&mut or);
        assert_eq!(removed.len(), 0);
        assert_eq!(added, vec![(id_777::DAMAGE, vec![7])]);
    }

    #[test]
    fn remaps_shifted_data_components_invokes_decoder_and_handles_item_cost() {
        let mut remap = RemapTable::new();
        // Shift vanilla minecraft:damage from canonical id 3 -> wire id 80.
        remap.record_data_component_type(80, "minecraft:damage".into());
        // Register modded component at wire id 95.
        remap.record_data_component_type(95, "modx:charge".into());

        let mut reg = BridgeRegistry::new();
        reg.register_data_component_decoder(
            "modx".to_owned(),
            Arc::new(|name, rest| {
                if name == "modx:charge" && rest.len() >= 2 {
                    Some(crate::api::DecodedComponent::translate(
                        2,
                        id_777::CUSTOM_MODEL_DATA,
                        vec![0, 0, 0, 0],
                    ))
                } else {
                    None
                }
            }),
        );

        let mut slot = make_slot_bytes(42, &[(80, &[12]), (95, &[0x11, 0x22])], &[]);
        slot.extend_from_slice(&[1, 10, 0, 0]);
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        let meta = translate_slot_767_to_777_with_meta(&mut r, &mut out, &remap, &reg).unwrap();
        assert!(meta.synced);
        let mut or = Reader::new(&out.data);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 69);
        assert_eq!(or.varint().unwrap(), 3); // DAMAGE, CUSTOM_MODEL_DATA, CUSTOM_DATA (__nf_bridge_sig)
        assert_eq!(or.varint().unwrap(), 0); // removed count
        assert_eq!(or.varint().unwrap(), id_777::DAMAGE);
        assert_eq!(or.varint().unwrap(), 12);
        assert_eq!(or.varint().unwrap(), id_777::CUSTOM_MODEL_DATA);
        assert_eq!(or.bytes(4).unwrap(), &[0, 0, 0, 0]);
        assert_eq!(or.varint().unwrap(), id_777::CUSTOM_DATA);
        let sig1 = match read_nbt_value(&mut or).unwrap() {
            NbtValue::Compound(map) => match map.get(BRIDGE_SIG_NBT_KEY) {
                Some(NbtValue::Long(sig)) => *sig,
                other => panic!("expected Long __nf_bridge_sig, got {other:?}"),
            },
            other => panic!("expected CUSTOM_DATA compound, got {other:?}"),
        };
        assert_eq!(or.remaining(), 0);

        // Distinct raw charge bytes mapped to the same CUSTOM_MODEL_DATA get distinct signatures.
        let slot2 = make_slot_bytes(42, &[(80, &[12]), (95, &[0x33, 0x44])], &[]);
        let mut out2 = Writer::new();
        let meta2 =
            translate_slot_767_to_777_with_meta(&mut Reader::new(&slot2), &mut out2, &remap, &reg)
                .unwrap();
        assert!(meta2.synced);
        let mut or2 = Reader::new(&out2.data);
        let _ = or2.varint().unwrap();
        let _ = or2.varint().unwrap();
        assert_eq!(or2.varint().unwrap(), 3);
        assert_eq!(or2.varint().unwrap(), 0);
        let _ = or2.varint().unwrap();
        let _ = or2.varint().unwrap();
        let _ = or2.varint().unwrap();
        let _ = or2.bytes(4).unwrap();
        assert_eq!(or2.varint().unwrap(), id_777::CUSTOM_DATA);
        let sig2 = match read_nbt_value(&mut or2).unwrap() {
            NbtValue::Compound(map) => match map.get(BRIDGE_SIG_NBT_KEY) {
                Some(NbtValue::Long(sig)) => *sig,
                other => panic!("expected Long __nf_bridge_sig, got {other:?}"),
            },
            other => panic!("expected CUSTOM_DATA compound, got {other:?}"),
        };
        assert_ne!(sig1, sig2);
        assert!(!meta.fingerprint.matches_fingerprint(&meta2.fingerprint));

        // Merchant ItemCost exact components path uses canonical mapping + decoder too.
        let mut cost = Writer::new();
        cost.varint(80);
        cost.varint(7);
        cost.varint(95);
        cost.bytes(&[0x33, 0x44]);
        let mut cr = Reader::new(&cost.data);
        let (exact, synced) =
            translate_exact_components_767_to_777(&mut cr, 2, &remap, &reg).unwrap();
        assert!(synced);
        assert_eq!(cr.remaining(), 0);
        assert_eq!(exact.len(), 2);
        assert_eq!(exact[0], (id_777::DAMAGE, vec![7]));
        assert_eq!(exact[1], (id_777::CUSTOM_MODEL_DATA, vec![0, 0, 0, 0]));
    }

    #[test]
    fn mapped_item_metadata_handles_fallback_namespace_and_equippable_slots() {
        let mut remap = RemapTable::new();
        remap.record_item(2_000, "mymod:fancy_blade".into());
        remap.record_item(2_001, "ext:royal_crown".into());
        remap.record_item(2_002, "ext:offhand_orb".into());
        remap.record_item(2_003, "ns:plain_item".into());

        let mut reg = BridgeRegistry::new();
        reg.register_item_mapper("ns".to_owned(), Arc::new(|_| Some(888)));
        reg.register_fallback_item_mapper(Arc::new(|_| Some(555)));
        reg.register_extended_item_mapper(
            "ext".to_owned(),
            Arc::new(|id| match id {
                "ext:royal_crown" => Some(
                    crate::api::MappedItem::new(777)
                        .with_item_name("Royal Crown")
                        .with_lore_line("Worn by kings")
                        .with_equippable_slot(crate::api::EquippableSlot::Head),
                ),
                "ext:offhand_orb" => Some(
                    crate::api::MappedItem::new(778)
                        .with_equippable_slot(crate::api::EquippableSlot::OffHand),
                ),
                _ => None,
            }),
        );

        // 1. Fallback mapper synthesizes ITEM_NAME and appends resource_id lore while preserving existing lore & raw_767.
        let mut lore_767 = Writer::new();
        lore_767.varint(1);
        write_nbt_value(&mut lore_767, &NbtValue::String("Server line".to_owned()));
        let fb_raw = make_slot_bytes(2_000, &[(7, &lore_767.data)], &[]);
        let mut fr = Reader::new(&fb_raw);
        let mut fout = Writer::new();
        let fb_meta = translate_slot_767_to_777_with_meta(&mut fr, &mut fout, &remap, &reg).unwrap();
        assert!(fb_meta.synced);
        assert_eq!(fb_meta.raw_767, fb_raw);
        let mut f_or = Reader::new(&fout.data);
        assert_eq!(f_or.varint().unwrap(), 1);
        assert_eq!(f_or.varint().unwrap(), 555);
        assert_eq!(f_or.varint().unwrap(), 2); // LORE + ITEM_NAME
        assert_eq!(f_or.varint().unwrap(), 0);
        // LORE (existing line + appended resource_id)
        assert_eq!(f_or.varint().unwrap(), id_777::LORE);
        assert_eq!(f_or.varint().unwrap(), 2);
        assert_eq!(
            read_nbt_value(&mut f_or).unwrap(),
            NbtValue::String("Server line".to_owned())
        );
        assert_eq!(
            read_nbt_value(&mut f_or).unwrap(),
            NbtValue::String("mymod:fancy_blade".to_owned())
        );
        // ITEM_NAME synthesized from resource_id
        assert_eq!(f_or.varint().unwrap(), id_777::ITEM_NAME);
        assert_eq!(
            read_nbt_value(&mut f_or).unwrap(),
            NbtValue::String("Fancy Blade".to_owned())
        );
        assert_eq!(f_or.remaining(), 0);

        // 2. Fallback mapper does NOT overwrite existing CUSTOM_NAME.
        let mut cname = Writer::new();
        write_nbt_value(&mut cname, &NbtValue::String("Custom".to_owned()));
        let fb_named = make_slot_bytes(2_000, &[(5, &cname.data)], &[]);
        let mut fnr = Reader::new(&fb_named);
        let mut fnout = Writer::new();
        let _ = translate_slot_767_to_777_with_meta(&mut fnr, &mut fnout, &remap, &reg).unwrap();
        let mut fnor = Reader::new(&fnout.data);
        let _ = (fnor.varint().unwrap(), fnor.varint().unwrap());
        assert_eq!(fnor.varint().unwrap(), 2); // CUSTOM_NAME + LORE (no ITEM_NAME!)
        assert_eq!(fnor.varint().unwrap(), 0);
        assert_eq!(fnor.varint().unwrap(), id_777::CUSTOM_NAME);
        assert_eq!(
            read_nbt_value(&mut fnor).unwrap(),
            NbtValue::String("Custom".to_owned())
        );
        assert_eq!(fnor.varint().unwrap(), id_777::LORE);
        assert_eq!(fnor.varint().unwrap(), 1);
        assert_eq!(
            read_nbt_value(&mut fnor).unwrap(),
            NbtValue::String("mymod:fancy_blade".to_owned())
        );
        assert_eq!(fnor.remaining(), 0);

        // 3. Namespace-specific legacy ItemMapper does NOT auto-synthesize ITEM_NAME or LORE.
        let ns_raw = make_slot_bytes(2_003, &[], &[]);
        let mut nsr = Reader::new(&ns_raw);
        let mut nsout = Writer::new();
        let _ = translate_slot_767_to_777_with_meta(&mut nsr, &mut nsout, &remap, &reg).unwrap();
        let mut nsor = Reader::new(&nsout.data);
        assert_eq!(nsor.varint().unwrap(), 1);
        assert_eq!(nsor.varint().unwrap(), 888);
        assert_eq!(nsor.varint().unwrap(), 0);
        assert_eq!(nsor.varint().unwrap(), 0);
        assert_eq!(nsor.remaining(), 0);

        // 4. ExtendedItemMapper synthesizes EQUIPPABLE with exact wire ordinal (Head=4, OffHand=5).
        let ext_crown = make_slot_bytes(2_001, &[], &[]);
        let mut ecr = Reader::new(&ext_crown);
        let mut ecout = Writer::new();
        let _ = translate_slot_767_to_777_with_meta(&mut ecr, &mut ecout, &remap, &reg).unwrap();
        let mut ecor = Reader::new(&ecout.data);
        assert_eq!(ecor.varint().unwrap(), 1);
        assert_eq!(ecor.varint().unwrap(), 777);
        assert_eq!(ecor.varint().unwrap(), 3); // ITEM_NAME + LORE + EQUIPPABLE
        assert_eq!(ecor.varint().unwrap(), 0);
        let mut found_head = false;
        assert_eq!(ecor.varint().unwrap(), id_777::ITEM_NAME);
        assert_eq!(
            read_nbt_value(&mut ecor).unwrap(),
            NbtValue::String("Royal Crown".to_owned())
        );
        assert_eq!(ecor.varint().unwrap(), id_777::LORE);
        assert_eq!(ecor.varint().unwrap(), 1);
        assert_eq!(
            read_nbt_value(&mut ecor).unwrap(),
            NbtValue::String("Worn by kings".to_owned())
        );
        if ecor.varint().unwrap() == id_777::EQUIPPABLE && ecor.varint().unwrap() == 4 {
            found_head = true;
        }
        assert!(found_head);

        let ext_orb = make_slot_bytes(2_002, &[], &[]);
        let mut eor_in = Reader::new(&ext_orb);
        let mut eoout = Writer::new();
        let _ = translate_slot_767_to_777_with_meta(&mut eor_in, &mut eoout, &remap, &reg).unwrap();
        let mut eoor = Reader::new(&eoout.data);
        assert_eq!(eoor.varint().unwrap(), 1);
        assert_eq!(eoor.varint().unwrap(), 778);
        assert_eq!(eoor.varint().unwrap(), 1); // EQUIPPABLE only (namespace mapper, no auto name/lore)
        assert_eq!(eoor.varint().unwrap(), 0);
        assert_eq!(eoor.varint().unwrap(), id_777::EQUIPPABLE);
        assert_eq!(eoor.varint().unwrap(), 5); // OffHand
    }

    #[test]
    fn item_components_consult_remap_table_for_shifted_registries() {
        let mut remap = RemapTable::new();
        remap.record_attribute(70, "minecraft:generic.max_health".into());
        remap.record_potion(71, "minecraft:healing".into());
        remap.record_mob_effect(72, "minecraft:speed".into());
        remap.record_sound(73, "minecraft:entity.experience_orb.pickup".into());
        remap.record_block_registry(74, "minecraft:stone".into());
        let reg = BridgeRegistry::new();

        // attribute_modifiers (12)
        let mut am = Writer::new();
        am.varint(1);
        am.varint(70);
        am.string("minecraft:bonus");
        am.f64(2.0);
        am.varint(0);
        am.varint(0);
        am.bool(true);
        // potion_contents (31)
        let mut pc = Writer::new();
        pc.bool(true);
        pc.varint(71);
        pc.bool(false);
        pc.varint(1);
        pc.varint(72);
        pc.varint(0);
        pc.varint(20);
        pc.bool(false); // ambient
        pc.bool(true); // show_particles
        pc.bool(false); // show_icon
        pc.bool(false); // hidden_effect absent
        // tool (22) block holder set with shifted block 74
        let mut tool = Writer::new();
        tool.varint(1);
        tool.varint(2); // 1 inline holder id + 1
        tool.varint(74);
        tool.bool(false);
        tool.bool(false);
        tool.f32(1.0);
        tool.varint(1);
        // instrument (40) inline with shifted sound holder 73+1 and trailing description NBT
        let mut inst_ref = Writer::new();
        inst_ref.varint(0);
        inst_ref.varint(74); // holder_id 73 + 1
        inst_ref.f32(1.0);
        inst_ref.f32(256.0);
        write_nbt_value(&mut inst_ref, &NbtValue::String("Horn".to_owned()));

        let slot = make_slot_bytes(
            10,
            &[
                (12, &am.data),
                (31, &pc.data),
                (22, &tool.data),
                (40, &inst_ref.data),
            ],
            &[],
        );
        let mut r = Reader::new(&slot);
        let mut out = Writer::new();
        let meta = translate_slot_767_to_777_with_meta(&mut r, &mut out, &remap, &reg).unwrap();
        assert!(meta.synced);
        let mut or = Reader::new(&out.data);
        let _ = (or.varint().unwrap(), or.varint().unwrap());
        assert_eq!(or.varint().unwrap(), 4);
        assert_eq!(or.varint().unwrap(), 0);

        // 1. attribute_modifiers
        assert_eq!(or.varint().unwrap(), id_777::ATTRIBUTE_MODIFIERS);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(
            or.varint().unwrap(),
            crate::vanilla_registries::vanilla_attribute_name_to_777("minecraft:max_health").unwrap()
        );
        assert_eq!(or.string(64).unwrap(), "minecraft:bonus");
        assert_eq!(or.f64().unwrap(), 2.0);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 0); // display mode (default)

        // 2. potion_contents
        assert_eq!(or.varint().unwrap(), id_777::POTION_CONTENTS);
        assert!(or.bool().unwrap());
        assert_eq!(
            or.varint().unwrap(),
            crate::vanilla_registries::vanilla_potion_name_to_777("minecraft:healing").unwrap()
        );
        assert!(!or.bool().unwrap());
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(
            or.varint().unwrap(),
            crate::vanilla_registries::vanilla_mob_effect_name_to_777("minecraft:speed").unwrap()
        );
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(or.varint().unwrap(), 20);
        assert!(!or.bool().unwrap()); // ambient
        assert!(or.bool().unwrap()); // show_particles
        assert!(!or.bool().unwrap()); // show_icon
        assert!(!or.bool().unwrap()); // hidden_effect absent
        assert!(!or.bool().unwrap()); // custom_name absent

        // 3. tool
        assert_eq!(or.varint().unwrap(), id_777::TOOL);
        assert_eq!(or.varint().unwrap(), 1);
        assert_eq!(or.varint().unwrap(), 2);
        assert_eq!(
            or.varint().unwrap(),
            crate::vanilla_registries::vanilla_block_name_to_777("minecraft:stone").unwrap() as i32
        );
        assert!(!or.bool().unwrap());
        assert!(!or.bool().unwrap());
        assert_eq!(or.f32().unwrap(), 1.0);
        assert_eq!(or.varint().unwrap(), 1);
        assert!(or.bool().unwrap()); // can_destroy_blocks_in_creative

        // 4. instrument
        assert_eq!(or.varint().unwrap(), id_777::INSTRUMENT);
        assert_eq!(or.varint().unwrap(), 0);
        assert_eq!(
            or.varint().unwrap(),
            crate::vanilla_registries::vanilla_sound_name_to_777(
                "minecraft:entity.experience_orb.pickup"
            )
            .unwrap()
                + 1
        );
        assert_eq!(or.f32().unwrap(), 1.0);
        assert_eq!(or.f32().unwrap(), 256.0);
        assert_eq!(or.varint().unwrap(), 0); // durability_damage
        assert_eq!(
            read_nbt_value(&mut or).unwrap(),
            NbtValue::String("Horn".to_owned())
        );
        assert_eq!(or.remaining(), 0);
    }

    #[test]
    fn logs_slot_depth_exceeded_warnings_for_bundle_and_container() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::new();

        // Build deeply nested bundle_contents (comp 30) exceeding MAX_SLOT_DEPTH (32).
        diag::reset_key("slot_depth_exceeded", "item_stack_template");
        let mut inner = Writer::new();
        inner.varint(1); // count
        inner.varint(1); // stone
        inner.varint(0);
        inner.varint(0);
        for _ in 0..=MAX_SLOT_DEPTH {
            let mut outer = Writer::new();
            outer.varint(1); // count
            outer.varint(1); // item
            outer.varint(1); // added: bundle_contents
            outer.varint(0); // removed
            outer.varint(30); // BUNDLE_CONTENTS
            outer.varint(1); // 1 nested ItemStackTemplate
            outer.bytes(&inner.data);
            inner = outer;
        }
        let mut br = Reader::new(&inner.data);
        let mut bw = Writer::new();
        assert!(!translate_slot_767_to_777(&mut br, &mut bw, &remap, &reg).unwrap());
        assert!(diag::count("slot_depth_exceeded", "item_stack_template") >= 1);

        // Build deeply nested container (comp 52) exceeding MAX_SLOT_DEPTH (32).
        diag::reset_key("slot_depth_exceeded", "container_component");
        let mut cinner = Writer::new();
        cinner.varint(1);
        cinner.varint(1);
        cinner.varint(0);
        cinner.varint(0);
        for _ in 0..=MAX_SLOT_DEPTH {
            let mut outer = Writer::new();
            outer.varint(1);
            outer.varint(1);
            outer.varint(1);
            outer.varint(0);
            outer.varint(52); // CONTAINER
            outer.varint(1); // 1 slot
            outer.bytes(&cinner.data);
            cinner = outer;
        }
        let mut cr = Reader::new(&cinner.data);
        let mut cw = Writer::new();
        assert!(!translate_slot_767_to_777(&mut cr, &mut cw, &remap, &reg).unwrap());
        assert!(diag::count("slot_depth_exceeded", "container_component") >= 1);
    }

    #[test]
    fn logs_warn_once_on_dropped_item_attributes_potions_effects_and_typed_entity_data() {
        diag::reset_key("dropped_item_attribute", "mymod:mana");
        diag::reset_key("dropped_potion", "mymod:elixir");
        diag::reset_key("dropped_stew_effect", "mymod:glow");
        diag::reset_key("dropped_mob_effect", "mymod:chill");
        diag::reset_key("dropped_typed_entity_data", "entity:mymod:firefly");

        let mut remap = RemapTable::new();
        remap.record_attribute(90, "mymod:mana".into());
        remap.record_potion(91, "mymod:elixir".into());
        remap.record_mob_effect(92, "mymod:glow".into());
        remap.record_mob_effect(93, "mymod:chill".into());
        let reg = BridgeRegistry::new();

        // 1. ATTRIBUTE_MODIFIERS (12)
        let mut attr = Writer::new();
        attr.varint(1); // 1 modifier
        attr.varint(90); // unmapped
        attr.string("mymod:bonus");
        attr.f64(2.0);
        attr.varint(0);
        attr.varint(0);
        attr.bool(true);

        // 2. POTION_CONTENTS (31) with unmapped potion + unmapped mob effect
        let mut pot = Writer::new();
        pot.bool(true);
        pot.varint(91); // unmapped potion
        pot.bool(false); // color
        pot.varint(1); // 1 effect
        pot.varint(93); // unmapped mob effect
        pot.varint(0); // amp
        pot.varint(20); // duration
        pot.bool(false); // ambient
        pot.bool(true); // particles
        pot.bool(true); // icon
        pot.bool(false); // hidden

        // 3. SUSPICIOUS_STEW_EFFECTS (32)
        let mut stew = Writer::new();
        stew.varint(1);
        stew.varint(92); // unmapped
        stew.varint(40);

        // 4. BEES (54) with modded entity id
        let mut bee_map = BTreeMap::new();
        bee_map.insert("id".to_owned(), NbtValue::String("mymod:firefly".to_owned()));
        let mut bees = Writer::new();
        bees.varint(1);
        write_nbt_value(&mut bees, &NbtValue::Compound(bee_map));
        bees.varint(10);
        bees.varint(20);

        let slot = make_slot_bytes(
            1,
            &[(12, &attr.data), (31, &pot.data), (32, &stew.data), (54, &bees.data)],
            &[],
        );
        let mut r = Reader::new(&slot);
        let mut w = Writer::new();
        assert!(translate_slot_767_to_777(&mut r, &mut w, &remap, &reg).unwrap());
        assert_eq!(r.remaining(), 0);

        assert!(diag::count("dropped_item_attribute", "mymod:mana") >= 1);
        assert!(diag::count("dropped_potion", "mymod:elixir") >= 1);
        assert!(diag::count("dropped_stew_effect", "mymod:glow") >= 1);
        assert!(diag::count("dropped_mob_effect", "mymod:chill") >= 1);
        assert!(diag::count("dropped_typed_entity_data", "entity:mymod:firefly") >= 1);
    }

    #[test]
    fn horizon_779_shifts_components_above_44_and_matches_fingerprints() {
        let remap = RemapTable::new_for_target(TargetKind::Horizon779);
        let reg = BridgeRegistry::new();

        // 767 STORED_ENCHANTMENTS(23)->777(45)->779(46), DYED_COLOR(24)->777(47)->779(48),
        // with show_in_tooltip=false -> TOOLTIP_DISPLAY(18) listing 779 wire IDs 46 & 48.
        let mut dye = Writer::new();
        dye.i32(0x00FF00);
        dye.bool(false);
        let mut dmg = Writer::new();
        dmg.varint(5);
        let slot = make_slot_bytes(1, &[(3, &dmg.data), (24, &dye.data)], &[23]);

        let mut r = Reader::new(&slot);
        let mut w = Writer::new();
        let translated = translate_slot_767_to_777_with_meta(&mut r, &mut w, &remap, &reg).unwrap();
        assert!(translated.synced);

        let mut or = Reader::new(&w.data);
        assert_eq!(or.varint().unwrap(), 1); // count
        let _item_779 = or.varint().unwrap();
        let added_count = or.varint().unwrap();
        let removed_count = or.varint().unwrap();
        assert_eq!(added_count, 3);
        assert_eq!(removed_count, 1);
        let mut added = Vec::new();
        for _ in 0..added_count {
            let id = or.varint().unwrap();
            let payload = match id {
                id_777::DAMAGE => {
                    let start = or.rest();
                    let _ = or.varint().unwrap();
                    start[..start.len() - or.rest().len()].to_vec()
                }
                48 => {
                    let start = or.rest();
                    let _ = or.i32().unwrap();
                    start[..start.len() - or.rest().len()].to_vec()
                }
                id_777::TOOLTIP_DISPLAY => {
                    let start = or.rest();
                    let _ = or.bool().unwrap();
                    let n = or.varint().unwrap();
                    for _ in 0..n {
                        let _ = or.varint().unwrap();
                    }
                    start[..start.len() - or.rest().len()].to_vec()
                }
                other => panic!("unexpected component wire id {other}"),
            };
            added.push((id, payload));
        }
        let mut removed = Vec::new();
        for _ in 0..removed_count {
            removed.push(or.varint().unwrap());
        }
        assert!(or.rest().is_empty());
        assert_eq!(removed, vec![46]); // 45 -> 46
        assert!(added.iter().any(|(id, _)| *id == id_777::DAMAGE));
        assert!(added.iter().any(|(id, _)| *id == 48)); // DYED_COLOR 47 -> 48
        let td = added
            .iter()
            .find(|(id, _)| *id == id_777::TOOLTIP_DISPLAY)
            .expect("tooltip_display");
        let mut tdr = Reader::new(&td.1);
        assert!(!tdr.bool().unwrap());
        assert_eq!(tdr.varint().unwrap(), 1);
        assert_eq!(tdr.varint().unwrap(), 48); // hidden DYED_COLOR in 779 space

        // Fingerprint stores 779 wire IDs so HashedSlot777 matches directly.
        assert!(translated.fingerprint.removed.contains(&46));
        assert!(translated.fingerprint.added.iter().any(|(id, _)| *id == 48));
        let hashed = HashedSlot777 {
            item_id_777: _item_779,
            count: 1,
            added_hashes: translated
                .fingerprint
                .added
                .iter()
                .map(|(id, h)| (*id, h.unwrap_or(0)))
                .collect(),
            removed: translated.fingerprint.removed.clone(),
        };
        assert!(translated.fingerprint.matches_hashed(&hashed));

        // C2S delimited slot maps 779 wire ID 48 -> 777(47) -> 767(24), and drops 779-only ID 45.
        let mut dw = Writer::new();
        dw.varint(1); // count
        dw.varint(1); // stone (1 in 777 and 779)
        dw.varint(2); // positive
        dw.varint(0); // negative
        dw.varint(45); // 779-only component -> skipped
        dw.varint(0);
        dw.varint(48); // DYED_COLOR in 779 -> 767(24)
        dw.varint(4);
        dw.i32(0x112233);
        let mut dr = Reader::new(&dw.data);
        let mut out_767 = Writer::new();
        translate_delimited_slot_777_to_767(&mut dr, &mut out_767, &remap, &reg).unwrap();
        let mut out_r = Reader::new(&out_767.data);
        assert_eq!(out_r.varint().unwrap(), 1);
        assert_eq!(out_r.varint().unwrap(), 1);
        let (out_added, out_removed) = read_patch_777(&mut out_r);
        assert!(out_removed.is_empty());
        assert_eq!(out_added.len(), 1);
        assert_eq!(out_added[0].0, 24);
    }
    #[test]
    fn skips_create_banktank_air_without_truncating_subsequent_slots() {
        let mut remap = RemapTable::new();
        remap.record_data_component_type(174, "create:banktank_air".to_string());
        remap.record_data_component_type(175, "create:inferred_from_recipe".to_string());
        remap.record_data_component_type(176, "create:schematic_file".to_string());
        remap.record_data_component_type(177, "create:belt_first_shaft".to_string());
        remap.record_data_component_type(178, "create:sand_paper_jei".to_string());
        let reg = BridgeRegistry::new();

        // Encode two consecutive slots in one buffer (simulating CONTAINER_SET_CONTENT):
        // Slot 0: item_id=1 (stone), count=1, 6 added components (5 Create + 1 vanilla damage=3)
        // Slot 1: item_id=2 (granite), count=7, 0 components
        let mut src = Writer::new();
        // Slot 0
        src.varint(1); // count
        src.varint(1); // item_id
        src.varint(6); // added_count
        src.varint(0); // removed_count
        // 174: create:banktank_air (VarInt)
        src.varint(174);
        src.varint(900);
        // 175: create:inferred_from_recipe (Bool)
        src.varint(175);
        src.bool(true);
        // 176: create:schematic_file (String)
        src.varint(176);
        src.string("factory.nbt");
        // 177: create:belt_first_shaft (BlockPos i64)
        src.varint(177);
        src.i64(0x0102030405060708);
        // 178: create:sand_paper_jei (Unit, 0 bytes)
        src.varint(178);
        // 3: vanilla minecraft:damage (VarInt)
        src.varint(3);
        src.varint(12);
        // Slot 1
        src.varint(7); // count
        src.varint(2); // item_id
        src.varint(0); // added
        src.varint(0); // removed

        let mut r = Reader::new(&src.data);
        let mut out0 = Writer::new();
        let synced0 = translate_slot_767_to_777(&mut r, &mut out0, &remap, &reg).unwrap();
        assert!(synced0, "slot 0 must stay synced after skipping Create components");

        let mut out1 = Writer::new();
        let synced1 = translate_slot_767_to_777(&mut r, &mut out1, &remap, &reg).unwrap();
        assert!(synced1, "slot 1 must decode cleanly after slot 0");
        assert_eq!(r.remaining(), 0);

        // Verify slot 0 retained only the vanilla damage component (id_777::DAMAGE = 3, value = 12).
        let mut r0 = Reader::new(&out0.data);
        assert_eq!(r0.varint().unwrap(), 1); // count
        let _ = r0.varint().unwrap(); // mapped item_id
        assert_eq!(r0.varint().unwrap(), 1); // added_count (only damage)
        assert_eq!(r0.varint().unwrap(), 0); // removed_count
        assert_eq!(r0.varint().unwrap(), id_777::DAMAGE);
        assert_eq!(r0.varint().unwrap(), 12);
        assert_eq!(r0.remaining(), 0);

        // Verify slot 1 survived intact.
        let mut r1 = Reader::new(&out1.data);
        assert_eq!(r1.varint().unwrap(), 7);
        let _ = r1.varint().unwrap();
        assert_eq!(r1.varint().unwrap(), 0);
        assert_eq!(r1.varint().unwrap(), 0);
        assert_eq!(r1.remaining(), 0);
    }


    #[test]
    fn skips_sophisticatedcore_render_info_tag_and_primitives_without_truncating_slots() {
        let mut remap = RemapTable::new();
        remap.record_data_component_type(84, "sophisticatedcore:render_info_tag".to_string());
        remap.record_data_component_type(85, "sophisticatedcore:storage_uuid".to_string());
        remap.record_data_component_type(
            86,
            "sophisticatedcore:number_of_inventory_slots".to_string(),
        );
        let reg = BridgeRegistry::default();

        // Slot 0: stone with sophisticatedcore:render_info_tag (NBT), storage_uuid (UUID),
        // and number_of_inventory_slots (i32). Slot 1: second item that must NOT be truncated!
        let mut src = Writer::new();
        src.varint(1); // count
        src.varint(1); // minecraft:stone
        src.varint(3); // 3 added components
        src.varint(0); // 0 removed
        // 84: render_info_tag (nameless network compound: TAG_Compound(10), TAG_End(0))
        src.varint(84);
        src.u8(10);
        src.u8(0);
        // 85: storage_uuid (16-byte UUID)
        src.varint(85);
        src.uuid(0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210);
        // 86: number_of_inventory_slots (4-byte i32)
        src.varint(86);
        src.i32(27);
        // Slot 1: stone x2
        src.varint(2);
        src.varint(1);
        src.varint(0);
        src.varint(0);

        let mut r = Reader::new(&src.data);
        let mut out0 = Writer::new();
        let ok0 = translate_slot_767_to_777(&mut r, &mut out0, &remap, &reg).unwrap();
        assert!(ok0);

        let mut out1 = Writer::new();
        let ok1 = translate_slot_767_to_777(&mut r, &mut out1, &remap, &reg).unwrap();
        assert!(ok1);
        assert_eq!(r.remaining(), 0);

        let mut r1 = Reader::new(&out1.data);
        assert_eq!(r1.varint().unwrap(), 2); // count preserved on subsequent slot
    }

    #[test]
    fn skips_structured_modded_data_components_preserving_alignment() {
        let mut remap = RemapTable::new();
        let comps = [
            (162, "create:clipboard_content"),
            (163, "create:filter_items"),
            (164, "create:toolbox_inventory"),
            (165, "create:package_order_data"),
            (166, "sophisticatedcore:filter_attributes"),
            (167, "sophisticatedcore:fluid_contents"),
            (168, "sophisticatedbackpacks:target_slots"),
            (169, "sophisticatedbackpacks:sleeping_bag_deployment"),
            (170, "aeronautics:levitating"),
            (171, "simulated:bounciness"),
            (172, "simulated:target"),
            (173, "create:clipboard_type"),
            (174, "sophisticatedcore:ender_link_pending_craft"),
        ];
        for (id, name) in comps {
            remap.record_data_component_type(id, name.to_string());
        }
        let reg = BridgeRegistry::default();

        let mut src = Writer::new();
        // Slot 0 with all 13 modded components + vanilla damage=9
        src.varint(1); // count
        src.varint(1); // minecraft:stone
        src.varint(14); // added
        src.varint(0); // removed

        // 162: create:clipboard_content (ClipboardType + pages + readOnly + prevPage + opt NBT)
        src.varint(162);
        src.varint(1); // WRITTEN
        src.varint(1); // 1 page
        src.varint(1); // 1 entry
        src.bool(true); // checked
        src.u8(8); // TAG_String "Hello"
        src.u16(5);
        src.bytes(b"Hello");
        // icon ItemStack (non-empty stone with nested bounciness!)
        src.varint(1);
        src.varint(1);
        src.varint(1);
        src.varint(0);
        src.varint(171);
        src.f32(0.5);
        src.i32(4); // itemAmount
        src.bool(false); // readOnly
        src.varint(0); // prevPage
        src.bool(true); // has copiedValues
        src.u8(10); // TAG_Compound {}
        src.u8(0);

        // 163: create:filter_items (ItemContainerContents: 2 slots, 1 empty + 1 stone)
        src.varint(163);
        src.varint(2);
        src.varint(0);
        src.varint(3);
        src.varint(1);
        src.varint(0);
        src.varint(0);

        // 164: create:toolbox_inventory (map + size + filter list)
        src.varint(164);
        src.varint(1); // 1 map entry
        src.i32(0); // slot 0
        src.varint(2); // count 2
        src.varint(1); // stone
        src.varint(0);
        src.varint(0);
        src.i32(8); // size
        src.varint(1); // 1 filter
        src.varint(0); // empty

        // 165: create:package_order_data (with PackageOrderWithCrafts)
        src.varint(165);
        src.i32(1); // orderId
        src.i32(2); // linkIndex
        src.bool(true); // isFinal
        src.i32(0); // fragmentIndex
        src.bool(true); // isFinalFragment
        src.bool(true); // has orderContext
        src.varint(1); // 1 BigItemStack
        src.varint(1); // stack count
        src.varint(1); // stone
        src.varint(0);
        src.varint(0);
        src.varint(64); // big count
        src.varint(1); // 1 craft
        src.varint(0); // empty craft pattern
        src.varint(2); // craft count

        // 166: sophisticatedcore:filter_attributes (4-byte i32 collection len!)
        src.varint(166);
        src.i32(1); // 1 tag
        src.string("minecraft:logs");
        src.bool(false);
        src.bool(true);
        src.bool(false);
        src.varint(0); // PrimaryMatch::ITEM
        src.bool(true);
        src.varint(1); // ItemContainerContents len 1
        src.varint(0); // empty slot
        src.bool(false);
        src.bool(true);

        // 167: sophisticatedcore:fluid_contents (non-empty FluidStack with nested patch)
        src.varint(167);
        src.varint(1000); // amount
        src.varint(1); // fluid id
        src.varint(1); // 1 added component on fluid
        src.varint(0); // 0 removed
        src.varint(171); // simulated:bounciness
        src.f32(1.0);

        // 168: sophisticatedbackpacks:target_slots (4-byte i32 map len!)
        src.varint(168);
        src.i32(2); // 2 entries
        src.i32(0);
        src.varint(1); // MAIN_HAND
        src.i32(1);
        src.varint(3); // TOOLBAR_1

        // 169: sophisticatedbackpacks:sleeping_bag_deployment
        src.varint(169);
        src.string("minecraft:overworld");
        src.i64(42);
        src.i64(43);
        src.varint(2);
        src.uuid(0xAABB_CCDD_EEFF_0011_2233_4455_6677_8899);

        // 170: aeronautics:levitating (rootless NBT tag)
        src.varint(170);
        src.u8(10);
        src.u8(0);

        // 171: simulated:bounciness (f32)
        src.varint(171);
        src.f32(0.75);

        // 172: simulated:target (string)
        src.varint(172);
        src.string("simulated:origin");

        // 173: create:clipboard_type (VarInt enum)
        src.varint(173);
        src.varint(2);

        // 174: sophisticatedcore:ender_link_pending_craft (string + opt UUID)
        src.varint(174);
        src.string("create_primary");
        src.bool(true);
        src.uuid(0x1122_3344_5566_7788_99AA_BBCC_DDEE_FF00);

        // 3: vanilla minecraft:damage = 9
        src.varint(3);
        src.varint(9);

        // Slot 1: stone x5 (must decode identically after skipping all 13 modded components)
        src.varint(5);
        src.varint(1);
        src.varint(0);
        src.varint(0);

        let mut r = Reader::new(&src.data);
        let mut out0 = Writer::new();
        let meta0 = translate_slot_767_to_777_with_meta(&mut r, &mut out0, &remap, &reg).unwrap();
        assert!(meta0.synced, "slot 0 must stay synced across all structured modded components");
        assert_eq!(meta0.raw_777, out0.data);

        let mut out1 = Writer::new();
        let meta1 = translate_slot_767_to_777_with_meta(&mut r, &mut out1, &remap, &reg).unwrap();
        assert!(meta1.synced);
        assert_eq!(r.remaining(), 0);

        let mut r0 = Reader::new(&out0.data);
        assert_eq!(r0.varint().unwrap(), 1);
        let _ = r0.varint().unwrap();
        assert_eq!(r0.varint().unwrap(), 2); // DAMAGE + synthesized CUSTOM_DATA (__nf_bridge_sig)
        assert_eq!(r0.varint().unwrap(), 0);
        assert_eq!(r0.varint().unwrap(), id_777::DAMAGE);
        assert_eq!(r0.varint().unwrap(), 9);
        assert_eq!(r0.varint().unwrap(), id_777::CUSTOM_DATA);
        match read_nbt_value(&mut r0).unwrap() {
            NbtValue::Compound(map) => {
                assert!(matches!(map.get(BRIDGE_SIG_NBT_KEY), Some(NbtValue::Long(_))));
                assert_eq!(map.len(), 1);
            }
            other => panic!("expected CUSTOM_DATA compound with signature, got {other:?}"),
        }
        assert_eq!(r0.remaining(), 0);

        let mut r1 = Reader::new(&out1.data);
        assert_eq!(r1.varint().unwrap(), 5);
        let _ = r1.varint().unwrap();
        assert_eq!(r1.varint().unwrap(), 0);
        assert_eq!(r1.varint().unwrap(), 0);
        assert_eq!(r1.remaining(), 0);
    }

    #[test]
    fn bridge_signature_distinguishes_stripped_components_and_strips_on_fallback() {
        let mut remap = RemapTable::new();
        remap.record_data_component_type(85, "sophisticatedcore:storage_uuid".to_string());
        let reg = BridgeRegistry::new();

        let make_slot_with_uuid = |count: i32, uuid: u128, extra_custom: Option<&str>| {
            let mut w = Writer::new();
            w.varint(count);
            w.varint(1); // stone
            let added = if extra_custom.is_some() { 2 } else { 1 };
            w.varint(added);
            w.varint(0);
            if let Some(tag) = extra_custom {
                w.varint(0); // custom_data
                let mut m = BTreeMap::new();
                m.insert("owner".to_owned(), NbtValue::String(tag.to_owned()));
                write_nbt_value(&mut w, &NbtValue::Compound(m));
            }
            w.varint(85);
            w.uuid(uuid);
            w.data
        };

        let a1 = make_slot_with_uuid(1, 0x1111_1111_1111_1111_1111_1111_1111_1111, None);
        let a4 = make_slot_with_uuid(4, 0x1111_1111_1111_1111_1111_1111_1111_1111, None);
        let b1 = make_slot_with_uuid(1, 0x2222_2222_2222_2222_2222_2222_2222_2222, None);

        let mut out_a1 = Writer::new();
        let meta_a1 =
            translate_slot_767_to_777_with_meta(&mut Reader::new(&a1), &mut out_a1, &remap, &reg)
                .unwrap();
        let mut out_a4 = Writer::new();
        let meta_a4 =
            translate_slot_767_to_777_with_meta(&mut Reader::new(&a4), &mut out_a4, &remap, &reg)
                .unwrap();
        let mut out_b1 = Writer::new();
        let meta_b1 =
            translate_slot_767_to_777_with_meta(&mut Reader::new(&b1), &mut out_b1, &remap, &reg)
                .unwrap();

        assert!(meta_a1.fingerprint.matches_fingerprint(&meta_a4.fingerprint));
        assert!(!meta_a1.fingerprint.matches_fingerprint(&meta_b1.fingerprint));

        // Verify fallback_767 strips __nf_bridge_sig when sole key.
        let mut sig_only_nbt = BTreeMap::new();
        sig_only_nbt.insert(BRIDGE_SIG_NBT_KEY.to_owned(), NbtValue::Long(42));
        let mut cd_only = Writer::new();
        write_nbt_value(&mut cd_only, &NbtValue::Compound(sig_only_nbt));

        let mut delim = Writer::new();
        delim.varint(1);
        delim.varint(1); // stone
        delim.varint(1);
        delim.varint(0);
        delim.varint(id_777::CUSTOM_DATA);
        delim.varint(cd_only.data.len() as i32);
        delim.bytes(&cd_only.data);
        let mut fb_only = Writer::new();
        translate_delimited_slot_777_to_767(&mut Reader::new(&delim.data), &mut fb_only, &remap, &reg)
            .unwrap();
        let mut r_only = Reader::new(&fb_only.data);
        assert_eq!(r_only.varint().unwrap(), 1);
        assert_eq!(r_only.varint().unwrap(), 1);
        assert_eq!(r_only.varint().unwrap(), 0); // CUSTOM_DATA omitted
        assert_eq!(r_only.varint().unwrap(), 0);
        assert_eq!(r_only.remaining(), 0);

        // Verify fallback_767 strips __nf_bridge_sig while preserving coexisting custom_data keys.
        let a_coexist = make_slot_with_uuid(1, 0x3333_3333_3333_3333_3333_3333_3333_3333, Some("alex"));
        let mut out_coexist = Writer::new();
        let _ = translate_slot_767_to_777_with_meta(
            &mut Reader::new(&a_coexist),
            &mut out_coexist,
            &remap,
            &reg,
        )
        .unwrap();
        let mut rc = Reader::new(&out_coexist.data);
        let _ = rc.varint().unwrap();
        let _ = rc.varint().unwrap();
        assert_eq!(rc.varint().unwrap(), 1);
        assert_eq!(rc.varint().unwrap(), 0);
        assert_eq!(rc.varint().unwrap(), id_777::CUSTOM_DATA);
        let cd_bytes = rc.rest().to_vec();
        let mut delim2 = Writer::new();
        delim2.varint(1);
        delim2.varint(1);
        delim2.varint(1);
        delim2.varint(0);
        delim2.varint(id_777::CUSTOM_DATA);
        delim2.varint(cd_bytes.len() as i32);
        delim2.bytes(&cd_bytes);
        let mut fb_coexist = Writer::new();
        translate_delimited_slot_777_to_767(&mut Reader::new(&delim2.data), &mut fb_coexist, &remap, &reg)
            .unwrap();
        let mut r_co = Reader::new(&fb_coexist.data);
        assert_eq!(r_co.varint().unwrap(), 1);
        assert_eq!(r_co.varint().unwrap(), 1);
        assert_eq!(r_co.varint().unwrap(), 1);
        assert_eq!(r_co.varint().unwrap(), 0);
        assert_eq!(r_co.varint().unwrap(), 0); // 767 custom_data
        match read_nbt_value(&mut r_co).unwrap() {
            NbtValue::Compound(map) => {
                assert!(!map.contains_key(BRIDGE_SIG_NBT_KEY));
                assert_eq!(map.get("owner"), Some(&NbtValue::String("alex".to_owned())));
            }
            other => panic!("expected Compound with owner preserved, got {other:?}"),
        }
        assert_eq!(r_co.remaining(), 0);
    }

    #[test]
    fn nested_container_and_bundle_propagate_stripped_identity_to_parent() {
        let mut remap = RemapTable::new();
        remap.record_item(2010, "sophisticatedbackpacks:backpack".to_string());
        remap.record_data_component_type(85, "sophisticatedcore:storage_uuid".to_string());
        let reg = BridgeRegistry::new();

        let make_parent = |comp_767: i32, uuid: u128| {
            let mut inner = Writer::new();
            inner.varint(1);
            inner.varint(2010);
            inner.varint(1);
            inner.varint(0);
            inner.varint(85);
            inner.uuid(uuid);

            let mut list = Writer::new();
            list.varint(1);
            list.bytes(&inner.data);

            let mut outer = Writer::new();
            outer.varint(1);
            outer.varint(1); // stone parent
            outer.varint(1);
            outer.varint(0);
            outer.varint(comp_767);
            outer.bytes(&list.data);
            outer.data
        };

        let extract_sig = |encoded: &[u8]| -> i64 {
            let mut r = Reader::new(encoded);
            let _ = r.varint().unwrap(); // count
            let _ = r.varint().unwrap(); // item_id
            let added = r.varint().unwrap();
            assert_eq!(r.varint().unwrap(), 0);
            let mut found = None;
            for _ in 0..added {
                let comp = r.varint().unwrap();
                match comp {
                    id_777::CONTAINER | id_777::BUNDLE_CONTENTS => {
                        // Skip the single nested template payload using remaining length isn't framed,
                        // so check CUSTOM_DATA is appended last when we stop on it.
                        let _ = r.take_rest();
                        break;
                    }
                    id_777::CUSTOM_DATA => {
                        if let NbtValue::Compound(m) = read_nbt_value(&mut r).unwrap() {
                            if let Some(NbtValue::Long(sig)) = m.get(BRIDGE_SIG_NBT_KEY) {
                                found = Some(*sig);
                            }
                        }
                    }
                    _ => panic!("unexpected component {comp}"),
                }
            }
            if found.is_none() {
                // CUSTOM_DATA sits at the tail right after the nested list (1 tag byte 0x0A + key + Long + 0x00).
                let needle = BRIDGE_SIG_NBT_KEY.as_bytes();
                let pos = encoded
                    .windows(needle.len())
                    .rposition(|w| w == needle)
                    .expect("parent must contain __nf_bridge_sig in CUSTOM_DATA");
                let start = pos + needle.len();
                let sig = i64::from_be_bytes(encoded[start..start + 8].try_into().unwrap());
                found = Some(sig);
            }
            found.unwrap()
        };

        let u1 = 0x1111_1111_1111_1111_1111_1111_1111_1111;
        let u2 = 0x2222_2222_2222_2222_2222_2222_2222_2222;

        for comp_767 in [52, 30] {
            let p1 = make_parent(comp_767, u1);
            let p2 = make_parent(comp_767, u2);
            let mut o1 = Writer::new();
            let mut o2 = Writer::new();
            let m1 =
                translate_slot_767_to_777_with_meta(&mut Reader::new(&p1), &mut o1, &remap, &reg)
                    .unwrap();
            let m2 =
                translate_slot_767_to_777_with_meta(&mut Reader::new(&p2), &mut o2, &remap, &reg)
                    .unwrap();
            assert!(m1.synced && m2.synced);
            assert_ne!(extract_sig(&o1.data), extract_sig(&o2.data));
            assert!(!m1.fingerprint.matches_fingerprint(&m2.fingerprint));
        }
    }

    #[test]
    fn custom_data_merges_vanilla_and_modded_component_decoders_recursively() {
        use crate::api::DecodedComponent;

        let mut remap = RemapTable::new();
        remap.record_item(2010, "sophisticatedbackpacks:backpack".to_string());
        remap.record_data_component_type(0, "minecraft:custom_data".to_string());
        remap.record_data_component_type(80, "sophisticatedcore:main_color".to_string());
        remap.record_data_component_type(81, "sophisticatedcore:accent_color".to_string());

        let mut reg = BridgeRegistry::new();
        reg.register_data_component_decoder(
            "sophisticatedcore".to_owned(),
            Arc::new(|name, bytes| {
                let key = match name {
                    "sophisticatedcore:main_color" => "main_color",
                    "sophisticatedcore:accent_color" => "accent_color",
                    _ => return None,
                };
                if bytes.len() < 4 {
                    return None;
                }
                let val = i32::from_be_bytes(bytes[..4].try_into().unwrap());
                let mut inner = BTreeMap::new();
                inner.insert(key.to_owned(), NbtValue::Int(val));
                let mut root = BTreeMap::new();
                root.insert("__sophisticatedcore".to_owned(), NbtValue::Compound(inner));
                let mut nw = Writer::new();
                write_nbt_value(&mut nw, &NbtValue::Compound(root));
                Some(DecodedComponent::translate(4, id_777::CUSTOM_DATA, nw.data))
            }),
        );

        let encode_vanilla_cd = |w: &mut Writer, key: &str, val: &str| {
            let mut m = BTreeMap::new();
            m.insert(key.to_owned(), NbtValue::String(val.to_owned()));
            w.varint(0); // vanilla custom_data
            write_nbt_value(w, &NbtValue::Compound(m));
        };

        let parse_custom_data = |encoded: &[u8]| -> (BTreeMap<String, NbtValue>, Vec<i32>) {
            let mut r = Reader::new(encoded);
            assert_eq!(r.varint().unwrap(), 1); // count
            let _ = r.varint().unwrap(); // item_id
            let added = r.varint().unwrap();
            let removed = r.varint().unwrap();
            assert_eq!(added, 1);
            assert_eq!(r.varint().unwrap(), id_777::CUSTOM_DATA);
            let cd = match read_nbt_value(&mut r).unwrap() {
                NbtValue::Compound(m) => m,
                other => panic!("expected CompoundTag, got {other:?}"),
            };
            let mut rem_ids = Vec::new();
            for _ in 0..removed {
                rem_ids.push(r.varint().unwrap());
            }
            assert_eq!(r.remaining(), 0);
            (cd, rem_ids)
        };

        // 1. Vanilla custom_data BEFORE two modded decoders + bridge signature.
        let mut slot1 = Writer::new();
        slot1.varint(1);
        slot1.varint(2010);
        slot1.varint(3);
        slot1.varint(0);
        encode_vanilla_cd(&mut slot1, "owner", "alex");
        slot1.varint(80);
        slot1.i32(0x112233);
        slot1.varint(81);
        slot1.i32(0x445566);

        let mut out1 = Writer::new();
        let meta1 =
            translate_slot_767_to_777_with_meta(&mut Reader::new(&slot1.data), &mut out1, &remap, &reg)
                .unwrap();
        assert!(meta1.synced);
        let (cd1, rem1) = parse_custom_data(&out1.data);
        assert!(rem1.is_empty());
        assert_eq!(cd1.get("owner"), Some(&NbtValue::String("alex".to_owned())));
        assert!(cd1.contains_key(BRIDGE_SIG_NBT_KEY));
        match cd1.get("__sophisticatedcore") {
            Some(NbtValue::Compound(sc)) => {
                assert_eq!(sc.get("main_color"), Some(&NbtValue::Int(0x112233)));
                assert_eq!(sc.get("accent_color"), Some(&NbtValue::Int(0x445566)));
            }
            other => panic!("expected merged __sophisticatedcore compound, got {other:?}"),
        }

        // 2. Modded decoder BEFORE vanilla custom_data + vanilla custom_data also in removed list.
        let mut slot2 = Writer::new();
        slot2.varint(1);
        slot2.varint(2010);
        slot2.varint(2);
        slot2.varint(1);
        slot2.varint(80);
        slot2.i32(0xABCDEF);
        encode_vanilla_cd(&mut slot2, "note", "keep");
        slot2.varint(0); // removed vanilla custom_data

        let mut out2 = Writer::new();
        let meta2 =
            translate_slot_767_to_777_with_meta(&mut Reader::new(&slot2.data), &mut out2, &remap, &reg)
                .unwrap();
        assert!(meta2.synced);
        let (cd2, rem2) = parse_custom_data(&out2.data);
        assert!(!rem2.contains(&id_777::CUSTOM_DATA));
        assert_eq!(cd2.get("note"), Some(&NbtValue::String("keep".to_owned())));
        match cd2.get("__sophisticatedcore") {
            Some(NbtValue::Compound(sc)) => {
                assert_eq!(sc.get("main_color"), Some(&NbtValue::Int(0xABCDEF)));
            }
            other => panic!("expected __sophisticatedcore compound, got {other:?}"),
        }

        // 3. Modded decoder emitting CUSTOM_DATA when vanilla custom_data is in removed list only.
        let mut slot3 = Writer::new();
        slot3.varint(1);
        slot3.varint(2010);
        slot3.varint(1);
        slot3.varint(1);
        slot3.varint(80);
        slot3.i32(0x010203);
        slot3.varint(0); // removed vanilla custom_data

        let mut out3 = Writer::new();
        let meta3 =
            translate_slot_767_to_777_with_meta(&mut Reader::new(&slot3.data), &mut out3, &remap, &reg)
                .unwrap();
        assert!(meta3.synced);
        let (cd3, rem3) = parse_custom_data(&out3.data);
        assert!(rem3.is_empty());
        match cd3.get("__sophisticatedcore") {
            Some(NbtValue::Compound(sc)) => {
                assert_eq!(sc.get("main_color"), Some(&NbtValue::Int(0x010203)));
            }
            other => panic!("expected __sophisticatedcore compound, got {other:?}"),
        }
    }
}
