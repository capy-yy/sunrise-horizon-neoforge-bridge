//! `UPDATE_TAGS` (`767 -> 777`) payload translator shared by Configuration (`13 -> 14`)
//! and Play (`120 -> 137`).
//!
//! Wire layout (identical in MC `1.21.1` / `767` and Sunrise `26.3` / `777`):
//! `List<(registry_id: String, tags: List<(tag_name: String, ids: List<VarInt>)>)>`.

use crate::api::BridgeRegistry;
use crate::diag;
use crate::remap::RemapTable;
use crate::wire::{Reader, WireResult, Writer};

/// Translate an `UPDATE_TAGS` payload (`767 -> 777`), remapping numeric IDs for built-in
/// registries tracked by [`RemapTable`] (dropping unmappable entries with deduplicated warnings),
/// while passing `REGISTRY_DATA`-synced dynamic registries through verbatim.
pub fn translate_update_tags_767_to_777(
    payload: &[u8],
    remap: &RemapTable,
    registry: &BridgeRegistry,
) -> WireResult<Vec<u8>> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());

    let reg_count = r.count(r.remaining())?;
    w.varint(reg_count as i32);

    for _ in 0..reg_count {
        let reg_name = r.string(32767)?;
        let normalized = reg_name.strip_prefix("minecraft:").unwrap_or(&reg_name);
        w.string(&reg_name);

        let tag_count = r.count(r.remaining())?;
        w.varint(tag_count as i32);

        for _ in 0..tag_count {
            let tag_name = r.string(32767)?;
            let id_count = r.count(r.remaining())?;
            let mut remapped_ids = Vec::with_capacity(id_count.min(4096));

            for _ in 0..id_count {
                let id = r.varint()?;
                let mapped_opt = match normalized {
                    "block" => {
                        if id >= 0 {
                            remap
                                .remap_block_registry_opt(id as u32, registry)
                                .map(|mapped| mapped as i32)
                        } else {
                            None
                        }
                    }
                    "item" => {
                        let outcome = remap.remap_item_detailed(id, registry);
                        outcome.is_mapped.then_some(outcome.item_id_777)
                    }
                    "entity_type" => {
                        let outcome = remap.remap_entity_with_context(id, None, None, registry);
                        outcome.is_mapped.then_some(outcome.id_777)
                    }
                    "fluid" => remap.remap_fluid(id),
                    "mob_effect" => remap.remap_mob_effect(id),
                    "attribute" => remap.remap_attribute(id),
                    "block_entity_type" => remap.remap_block_entity_type(id),
                    "potion" => remap.remap_potion(id),
                    "menu" => remap.remap_menu(id),
                    "sound_event" => remap.remap_sound(id),
                    "particle_type" => remap.remap_particle(id),
                    "villager_type" => remap.remap_villager_type(id),
                    "villager_profession" => remap.remap_villager_profession(id),
                    "command_argument_type" => remap.remap_command_arg(id),
                    "game_event" => remap.remap_game_event(id),
                    "stat_type" => remap.remap_stat_type(id),
                    "consume_effect_type" => remap.remap_consume_effect_type(id),
                    // `REGISTRY_DATA`-synced dynamic registries (`enchantment`, `painting_variant`,
                    // `worldgen/biome`, `damage_type`, `banner_pattern`, `trim_material`,
                    // `trim_pattern`, etc.) must pass through verbatim.
                    _ => {
                        remapped_ids.push(id);
                        continue;
                    }
                };
                if let Some(mapped) = mapped_opt {
                    remapped_ids.push(mapped);
                } else {
                    diag::warn_once(
                        "dropped_tag_entry",
                        &format!("{normalized}:{id}"),
                        &format!(
                            "dropping unmappable {reg_name} tag entry (wire id {id}) from tag '{tag_name}'"
                        ),
                    );
                }
            }

            w.string(&tag_name);
            w.varint(remapped_ids.len() as i32);
            for mapped in remapped_ids {
                w.varint(mapped);
            }
        }
    }

    Ok(w.data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn write_registry_tags(w: &mut Writer, registry: &str, tags: &[(&str, &[i32])]) {
        w.string(registry);
        w.varint(tags.len() as i32);
        for &(tag, ids) in tags {
            w.string(tag);
            w.varint(ids.len() as i32);
            for &id in ids {
                w.varint(id);
            }
        }
    }

    fn read_all_tags(bytes: &[u8]) -> Vec<(String, Vec<(String, Vec<i32>)>)> {
        let mut r = Reader::new(bytes);
        let reg_count = r.count(r.remaining()).unwrap();
        let mut out = Vec::with_capacity(reg_count);
        for _ in 0..reg_count {
            let reg = r.string(32767).unwrap();
            let tag_count = r.count(r.remaining()).unwrap();
            let mut tags = Vec::with_capacity(tag_count);
            for _ in 0..tag_count {
                let tag = r.string(32767).unwrap();
                let id_count = r.count(r.remaining()).unwrap();
                let mut ids = Vec::with_capacity(id_count);
                for _ in 0..id_count {
                    ids.push(r.varint().unwrap());
                }
                tags.push((tag, ids));
            }
            out.push((reg, tags));
        }
        assert_eq!(r.remaining(), 0);
        out
    }

    #[test]
    fn remaps_supported_registries_drops_bed_and_passes_through_biome() {
        let mut remap = RemapTable::new();
        remap.record_block_registry(1_060, "create:cogwheel".into());
        remap.record_item(557, "minecraft:diamond".into()); // shifted diamond
        remap.record_entity(3, "minecraft:zombie".into()); // shifted zombie
        remap.record_fluid(10, "minecraft:lava".into());
        remap.record_mob_effect(40, "minecraft:poison".into());
        remap.record_attribute(50, "minecraft:generic.max_health".into());
        remap.record_block_entity_type(90, "minecraft:bed".into());

        let mut reg = BridgeRegistry::new();
        reg.register_block_mapper("create".into(), Arc::new(|_| Some(500)));

        let mut input = Writer::new();
        input.varint(8);
        write_registry_tags(&mut input, "minecraft:block", &[("minecraft:mineable/pickaxe", &[147, 1_060])]);
        write_registry_tags(&mut input, "minecraft:item", &[("minecraft:gems", &[557, 356])]);
        write_registry_tags(&mut input, "minecraft:entity_type", &[("minecraft:undead", &[3, 124])]);
        write_registry_tags(&mut input, "minecraft:fluid", &[("minecraft:hot", &[10, 2])]);
        write_registry_tags(&mut input, "minecraft:mob_effect", &[("minecraft:bad", &[40, 0])]);
        write_registry_tags(&mut input, "minecraft:attribute", &[("minecraft:core", &[50, 0])]);
        write_registry_tags(
            &mut input,
            "minecraft:block_entity_type",
            &[("minecraft:containers", &[1, 24, 90, 39])],
        );
        write_registry_tags(
            &mut input,
            "minecraft:worldgen/biome",
            &[("minecraft:is_overworld", &[12, 34])],
        );

        let out = translate_update_tags_767_to_777(&input.data, &remap, &reg).unwrap();
        let parsed = read_all_tags(&out);

        assert_eq!(
            parsed,
            vec![
                (
                    "minecraft:block".to_owned(),
                    vec![("minecraft:mineable/pickaxe".to_owned(), vec![200, 500])],
                ),
                (
                    "minecraft:item".to_owned(),
                    vec![("minecraft:gems".to_owned(), vec![1_012, 473])],
                ),
                (
                    "minecraft:entity_type".to_owned(),
                    vec![("minecraft:undead".to_owned(), vec![154, 154])],
                ),
                (
                    "minecraft:fluid".to_owned(),
                    vec![("minecraft:hot".to_owned(), vec![4, 2])],
                ),
                (
                    "minecraft:mob_effect".to_owned(),
                    vec![("minecraft:bad".to_owned(), vec![18, 0])],
                ),
                (
                    "minecraft:attribute".to_owned(),
                    vec![("minecraft:core".to_owned(), vec![23, 1])],
                ),
                (
                    "minecraft:block_entity_type".to_owned(),
                    vec![("minecraft:containers".to_owned(), vec![1, 40])],
                ),
                (
                    "minecraft:worldgen/biome".to_owned(),
                    vec![("minecraft:is_overworld".to_owned(), vec![12, 34])],
                ),
            ]
        );
    }

    #[test]
    fn empty_update_tags_round_trips() {
        let remap = RemapTable::new();
        let reg = BridgeRegistry::new();
        let out = translate_update_tags_767_to_777(&[0], &remap, &reg).unwrap();
        assert_eq!(out, vec![0]);
    }

    #[test]
    fn drops_unmapped_modded_and_unknown_vanilla_tag_entries() {
        let mut remap = RemapTable::new();
        remap.record_item(500, "mymod:unclaimed".into());
        remap.record_item(501, "minecraft:not_a_real_item".into());
        remap.record_fluid(70, "mymod:oil".into());
        remap.record_mob_effect(80, "minecraft:fake_effect".into());
        remap.record_attribute(90, "mymod:mana".into());
        let reg = BridgeRegistry::new();

        let mut w = Writer::new();
        w.varint(4);
        for (registry, ids) in [
            ("minecraft:item", vec![500, 501, 1]),
            ("minecraft:fluid", vec![70, 1]),
            ("minecraft:mob_effect", vec![80, 0]),
            ("minecraft:attribute", vec![90]),
        ] {
            w.string(registry);
            w.varint(1);
            w.string("test:tag");
            w.varint(ids.len() as i32);
            for id in ids {
                w.varint(id);
            }
        }
        let out = translate_update_tags_767_to_777(&w.data, &remap, &reg).unwrap();
        let parsed = read_all_tags(&out);
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].1[0].1, vec![1]); // stone kept; 500 & 501 dropped
        assert_eq!(parsed[1].1[0].1, vec![1]); // water kept; 70 dropped
        assert_eq!(parsed[2].1[0].1, vec![0]); // speed kept; 80 dropped
        assert!(parsed[3].1[0].1.is_empty()); // 90 dropped
    }

    #[test]
    fn remaps_additional_builtin_registries_and_preserves_dynamic_registries() {
        diag::reset_key("dropped_tag_entry", "potion:90");
        diag::reset_key("dropped_tag_entry", "sound_event:1555");
        diag::reset_key("dropped_tag_entry", "particle_type:200");
        diag::reset_key("dropped_tag_entry", "game_event:12");

        let mut remap = RemapTable::new();
        remap.record_potion(77, "minecraft:healing".into());
        remap.record_potion(90, "mymod:elixir".into());
        remap.record_sound(80, "minecraft:ambient.cave".into());
        remap.record_particle(70, "minecraft:flame".into());
        remap.record_particle(200, "mymod:spark".into());
        remap.record_menu(60, "minecraft:furnace".into());
        remap.record_villager_type(50, "minecraft:plains".into());
        remap.record_villager_profession(40, "minecraft:farmer".into());
        remap.record_command_argument_type(120, "minecraft:color".into());
        remap.record_game_event(12, "mymod:pulse".into());
        let reg = BridgeRegistry::new();

        let mut input = Writer::new();
        input.varint(11);
        write_registry_tags(&mut input, "minecraft:potion", &[("test:potions", &[77, 90])]);
        write_registry_tags(
            &mut input,
            "minecraft:sound_event",
            &[("test:sounds", &[80, 1555])],
        );
        write_registry_tags(
            &mut input,
            "minecraft:particle_type",
            &[("test:particles", &[70, 200])],
        );
        write_registry_tags(&mut input, "minecraft:menu", &[("test:menus", &[60])]);
        write_registry_tags(
            &mut input,
            "minecraft:villager_type",
            &[("test:vtypes", &[50])],
        );
        write_registry_tags(
            &mut input,
            "minecraft:villager_profession",
            &[("test:vprofs", &[40])],
        );
        write_registry_tags(
            &mut input,
            "minecraft:command_argument_type",
            &[("test:args", &[120])],
        );
        write_registry_tags(
            &mut input,
            "minecraft:game_event",
            &[("test:events", &[5, 12])],
        );
        // REGISTRY_DATA-synced dynamic registries must stay verbatim.
        write_registry_tags(
            &mut input,
            "minecraft:enchantment",
            &[("minecraft:in_enchanting_table", &[4, 17, 99])],
        );
        write_registry_tags(
            &mut input,
            "minecraft:painting_variant",
            &[("minecraft:placeable", &[3, 19])],
        );
        write_registry_tags(
            &mut input,
            "minecraft:damage_type",
            &[("minecraft:is_fire", &[1, 2])],
        );

        let out = translate_update_tags_767_to_777(&input.data, &remap, &reg).unwrap();
        let parsed = read_all_tags(&out);
        assert_eq!(parsed[0].1[0].1, vec![24]); // healing; mymod:elixir dropped
        assert_eq!(parsed[1].1[0].1, vec![7]); // ambient.cave; removed wolf.howl dropped
        assert_eq!(parsed[2].1[0].1, vec![39]); // flame; mymod:spark dropped
        assert_eq!(parsed[3].1[0].1, vec![14]); // furnace
        assert_eq!(parsed[4].1[0].1, vec![2]); // plains
        assert_eq!(parsed[5].1[0].1, vec![5]); // farmer
        assert_eq!(parsed[6].1[0].1, vec![16]); // color -> team_color
        assert_eq!(parsed[7].1[0].1, vec![5]); // unrecorded game_event kept; mymod:pulse dropped
        assert_eq!(parsed[8].1[0].1, vec![4, 17, 99]); // enchantment verbatim
        assert_eq!(parsed[9].1[0].1, vec![3, 19]); // painting_variant verbatim
        assert_eq!(parsed[10].1[0].1, vec![1, 2]); // damage_type verbatim

        assert!(diag::count("dropped_tag_entry", "potion:90") >= 1);
        assert!(diag::count("dropped_tag_entry", "sound_event:1555") >= 1);
        assert!(diag::count("dropped_tag_entry", "particle_type:200") >= 1);
        assert!(diag::count("dropped_tag_entry", "game_event:12") >= 1);
    }
}
