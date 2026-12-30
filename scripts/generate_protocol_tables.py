#!/usr/bin/env python3
"""Generate vanilla 767 <-> 777 <-> 779 protocol tables, entity metadata schemas,
and 779 ID override tables from official Mojang data reports and pinned Sunrise/Horizon
source definitions.

Usage:
    python3 scripts/generate_protocol_tables.py
    python3 scripts/generate_protocol_tables.py --check
"""

from __future__ import annotations

import argparse
import difflib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import urllib.request
from pathlib import Path
from typing import Any

USER_AGENT = "sunrise-horizon-neoforge-bridge-codegen/1.0"
MOJANG_MANIFEST_URL = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"

SRC_GAME_VERSION = "1.21.1"

BLOCK_RENAMES_767_TO_777: dict[str, str] = {
    "minecraft:chain": "minecraft:iron_chain",
}
ITEM_RENAMES_767_TO_777: dict[str, str] = {
    "minecraft:chain": "minecraft:iron_chain",
}
ENTITY_RENAMES_767_TO_777: dict[str, str] = {
    "minecraft:boat": "minecraft:oak_boat",
    "minecraft:chest_boat": "minecraft:oak_chest_boat",
    "minecraft:potion": "minecraft:splash_potion",
}

ALWAYS_FLUID_BLOCKS: set[str] = {
    "minecraft:water",
    "minecraft:lava",
    "minecraft:bubble_column",
    "minecraft:kelp",
    "minecraft:kelp_plant",
    "minecraft:seagrass",
    "minecraft:tall_seagrass",
}

ZOMBIE_779_OVERRIDE_NAMES = (
    "minecraft:drowned",
    "minecraft:husk",
    "minecraft:zombie",
    "minecraft:zombified_piglin",
)
ZOMBIE_VILLAGER_779_NAME = "minecraft:zombie_villager"
BOOLEAN_SERIALIZER_ID = 8


def read_pinned_revs(repo_root: Path) -> dict[str, str]:
    sunrise_toml = (repo_root / "sunrise-mod.toml").read_text(encoding="utf-8")
    horizon_toml = (repo_root / "horizon" / "horizon-mod.toml").read_text(encoding="utf-8")

    def extract(text: str, key: str, path: str) -> str:
        m = re.search(rf'^{re.escape(key)}\s*=\s*"([^"]+)"', text, flags=re.MULTILINE)
        if not m:
            raise RuntimeError(f"Could not find `{key}` in {path}")
        return m.group(1)

    return {
        "sunrise_game": extract(sunrise_toml, "game", "sunrise-mod.toml"),
        "sunrise_rev": extract(sunrise_toml, "sunrise", "sunrise-mod.toml"),
        "horizon_game": extract(horizon_toml, "game", "horizon/horizon-mod.toml"),
        "horizon_rev": extract(horizon_toml, "horizon", "horizon/horizon-mod.toml"),
    }


def download_bytes(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=120) as resp:
        return resp.read()


def fetch_cached_text(url: str, cache_path: Path) -> str:
    if cache_path.is_file():
        return cache_path.read_text(encoding="utf-8")
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    data = download_bytes(url)
    text = data.decode("utf-8")
    cache_path.write_text(text, encoding="utf-8")
    return text


def ensure_mojang_reports(version: str, cache_dir: Path, java_bin: str) -> Path:
    ver_dir = cache_dir / "mojang" / version
    reports_dir = ver_dir / "generated" / "reports"
    if (reports_dir / "registries.json").is_file() and (reports_dir / "blocks.json").is_file():
        return reports_dir

    ver_dir.mkdir(parents=True, exist_ok=True)
    def _find_version_url(manifest_data: dict[str, Any]) -> str | None:
        for entry in manifest_data.get("versions", []):
            if entry.get("id") == version:
                return entry.get("url")
        return None

    manifest_cache = cache_dir / "mojang" / "version_manifest_v2.json"
    ver_url = None
    if manifest_cache.is_file():
        manifest = json.loads(manifest_cache.read_text(encoding="utf-8"))
        ver_url = _find_version_url(manifest)

    if not ver_url:
        manifest = json.loads(download_bytes(MOJANG_MANIFEST_URL).decode("utf-8"))
        manifest_cache.parent.mkdir(parents=True, exist_ok=True)
        manifest_cache.write_text(json.dumps(manifest), encoding="utf-8")
        ver_url = _find_version_url(manifest)

    if not ver_url:
        raise RuntimeError(f"Minecraft version {version!r} not found in Mojang manifest")

    ver_meta = json.loads(download_bytes(ver_url).decode("utf-8"))
    server_url = ver_meta["downloads"]["server"]["url"]
    jar_path = ver_dir / "server.jar"
    if not jar_path.is_file():
        jar_path.write_bytes(download_bytes(server_url))

    cmd = [
        java_bin,
        "-DbundlerMainClass=net.minecraft.data.Main",
        "-jar",
        str(jar_path),
        "--reports",
    ]
    res = subprocess.run(cmd, cwd=ver_dir, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(
            f"Mojang --reports failed for {version} (exit {res.returncode}):\n"
            f"{res.stdout[-2000:]}\n{res.stderr[-2000:]}"
        )
    if not (reports_dir / "registries.json").is_file() or not (reports_dir / "blocks.json").is_file():
        raise RuntimeError(f"Expected registries.json and blocks.json under {reports_dir}")
    return reports_dir


def strip_minecraft_ns(name: str) -> str:
    return name[len("minecraft:") :] if name.startswith("minecraft:") else name


def rle_encode(pairs: list[tuple[int, int]]) -> list[tuple[int, int, int]]:
    if not pairs:
        return []
    pairs = sorted(pairs, key=lambda p: p[0])
    runs: list[tuple[int, int, int]] = []
    start_src, start_dst = pairs[0]
    length = 1
    for src, dst in pairs[1:]:
        if src == start_src + length and dst == start_dst + length:
            length += 1
        else:
            runs.append((start_src, length, start_dst))
            start_src, start_dst = src, dst
            length = 1
    runs.append((start_src, length, start_dst))
    return runs


def collapse_ranges(values: list[int]) -> list[tuple[int, int]]:
    if not values:
        return []
    vals = sorted(set(values))
    out: list[tuple[int, int]] = []
    lo = hi = vals[0]
    for v in vals[1:]:
        if v == hi + 1:
            hi = v
        else:
            out.append((lo, hi))
            lo = hi = v
    out.append((lo, hi))
    return out


def format_runs(runs: list[tuple[int, int, int]], per_line: int = 4) -> str:
    lines: list[str] = []
    for i in range(0, len(runs), per_line):
        chunk = ", ".join(f"({s}, {n}, {d})" for s, n, d in runs[i : i + per_line])
        lines.append(f"    {chunk},")
    return "\n".join(lines)


def format_str_list(items: list[str], per_line: int = 4) -> str:
    lines: list[str] = []
    for i in range(0, len(items), per_line):
        chunk = ", ".join(json.dumps(s) for s in items[i : i + per_line])
        lines.append(f"    {chunk},")
    return "\n".join(lines)


def format_name_id_pairs(pairs: list[tuple[str, int]], per_line: int = 3) -> str:
    lines: list[str] = []
    for i in range(0, len(pairs), per_line):
        chunk = ", ".join(f"({json.dumps(k)}, {v})" for k, v in pairs[i : i + per_line])
        lines.append(f"    {chunk},")
    return "\n".join(lines)


def format_block_state_info(items: list[tuple[str, int, int]], per_line: int = 2) -> str:
    lines: list[str] = []
    for i in range(0, len(items), per_line):
        chunk = ", ".join(
            f"({json.dumps(k)}, {lo}, {cnt})" for k, lo, cnt in items[i : i + per_line]
        )
        lines.append(f"    {chunk},")
    return "\n".join(lines)


def format_ranges(ranges: list[tuple[int, int]], per_line: int = 5) -> str:
    lines: list[str] = []
    for i in range(0, len(ranges), per_line):
        chunk = ", ".join(f"({lo}, {hi})" for lo, hi in ranges[i : i + per_line])
        lines.append(f"    {chunk},")
    return "\n".join(lines)


def load_registry_entries(registries: dict[str, Any], key: str) -> dict[str, int]:
    entries = registries[key]["entries"]
    return {name: int(info["protocol_id"]) for name, info in entries.items()}


def id_ordered_names(entries: dict[str, int]) -> list[str]:
    ordered = sorted(entries.items(), key=lambda kv: kv[1])
    for idx, (name, pid) in enumerate(ordered):
        if pid != idx:
            raise RuntimeError(f"Non-contiguous protocol_id {pid} != {idx} for {name}")
    return [name for name, _ in ordered]


def build_block_state_pairs(
    blocks_767: dict[str, Any], blocks_777: dict[str, Any]
) -> tuple[list[tuple[int, int]], int, int]:
    index_777: dict[tuple[str, tuple[tuple[str, str], ...]], int] = {}
    max_777 = -1
    for bname, binfo in blocks_777.items():
        for st in binfo["states"]:
            sid = int(st["id"])
            if sid > max_777:
                max_777 = sid
            props = tuple(sorted((st.get("properties") or {}).items()))
            index_777[(bname, props)] = sid

    pairs: list[tuple[int, int]] = []
    max_767 = -1
    for bname, binfo in blocks_767.items():
        target_bname = BLOCK_RENAMES_767_TO_777.get(bname, bname)
        for st in binfo["states"]:
            sid_767 = int(st["id"])
            if sid_767 > max_767:
                max_767 = sid_767
            props = tuple(sorted((st.get("properties") or {}).items()))
            key = (target_bname, props)
            if key not in index_777:
                raise RuntimeError(
                    f"Missing 26.3 block state match for {bname} (mapped {target_bname}) props={props}"
                )
            pairs.append((sid_767, index_777[key]))

    pairs.sort(key=lambda p: p[0])
    if len(pairs) != max_767 + 1:
        raise RuntimeError(f"Block state count mismatch: {len(pairs)} vs {max_767 + 1}")
    return pairs, max_767, max_777


def map_registry_pairs(
    reg_767: dict[str, int],
    reg_777: dict[str, int],
    renames: dict[str, str] | None = None,
    strip_attr_prefixes: bool = False,
) -> list[tuple[int, int]]:
    renames = renames or {}
    pairs: list[tuple[int, int]] = []
    for name_767, id_767 in reg_767.items():
        target = renames.get(name_767, name_767)
        if strip_attr_prefixes and target.startswith("minecraft:"):
            path = target[len("minecraft:") :]
            for pfx in ("generic.", "player.", "zombie."):
                if path.startswith(pfx):
                    target = "minecraft:" + path[len(pfx) :]
                    break
        if target in reg_777:
            pairs.append((id_767, reg_777[target]))
    pairs.sort(key=lambda p: p[0])
    return pairs


def generate_vanilla_map(
    reg_767: dict[str, Any],
    reg_777: dict[str, Any],
    blocks_767: dict[str, Any],
    blocks_777: dict[str, Any],
    revs: dict[str, str],
) -> str:
    bs_pairs, max_bs_767, max_bs_777 = build_block_state_pairs(blocks_767, blocks_777)
    bs_runs = rle_encode(bs_pairs)
    global_bits = math.ceil(math.log2(max_bs_777 + 1))

    items_767 = load_registry_entries(reg_767, "minecraft:item")
    items_777 = load_registry_entries(reg_777, "minecraft:item")
    item_pairs = map_registry_pairs(items_767, items_777, ITEM_RENAMES_767_TO_777)
    item_runs = rle_encode(item_pairs)
    max_item_767 = max(items_767.values())

    ents_767 = load_registry_entries(reg_767, "minecraft:entity_type")
    ents_777 = load_registry_entries(reg_777, "minecraft:entity_type")
    ent_pairs = map_registry_pairs(ents_767, ents_777, ENTITY_RENAMES_767_TO_777)
    ent_runs = rle_encode(ent_pairs)
    max_ent_767 = max(ents_767.values())

    return (
        "// @generated by scripts/generate_protocol_tables.py -- DO NOT EDIT BY HAND.\n"
        f"// Sources: Mojang {SRC_GAME_VERSION} (767) & {revs['sunrise_game']} (777) --reports\n"
        f"//          sunrise-org/sunrise @ {revs['sunrise_rev']}\n\n"
        f"/// Highest vanilla 1.21.1 (protocol `767`) block state ID (`0..={max_bs_767}`, {max_bs_767 + 1:,} states total).\n"
        f"pub const VANILLA_1_21_1_MAX_BLOCK_STATE_ID: u32 = {max_bs_767};\n"
        f"/// Highest vanilla 1.21.1 (protocol `767`) item ID (`0..={max_item_767}`, {max_item_767 + 1:,} items total).\n"
        f"pub const VANILLA_1_21_1_MAX_ITEM_ID: i32 = {max_item_767};\n"
        f"/// Highest vanilla 1.21.1 (protocol `767`) entity type ID (`0..={max_ent_767}`, {max_ent_767 + 1:,} types total).\n"
        f"pub const VANILLA_1_21_1_MAX_ENTITY_ID: i32 = {max_ent_767};\n\n"
        f"/// Sunrise {revs['sunrise_game']} (protocol `777`) direct block palette bit width (`ceil(log2({max_bs_777 + 1:_})) = {global_bits}`).\n"
        f"pub const SUNRISE_26_3_BLOCK_GLOBAL_BITS: u8 = {global_bits};\n\n"
        f"/// Contiguous `(src_767_start, len, dst_777_start)` runs covering all {max_bs_767 + 1:,} vanilla 1.21.1 block states.\n"
        "const BLOCK_STATE_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(bs_runs)}\n"
        "];\n\n"
        f"/// Contiguous `(src_767_start, len, dst_777_start)` runs covering all {max_item_767 + 1:,} vanilla 1.21.1 items.\n"
        "const ITEM_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(item_runs)}\n"
        "];\n\n"
        f"/// Contiguous `(src_767_start, len, dst_777_start)` runs covering all {max_ent_767 + 1:,} vanilla 1.21.1 entity types.\n"
        "const ENTITY_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(ent_runs)}\n"
        "];\n"
    )


def generate_vanilla_registries(
    reg_767: dict[str, Any],
    reg_777: dict[str, Any],
    blocks_767: dict[str, Any],
    blocks_777: dict[str, Any],
    revs: dict[str, str],
) -> str:
    def sorted_stripped_777(entries_777: dict[str, int]) -> list[tuple[str, int]]:
        return sorted((strip_minecraft_ns(k), v) for k, v in entries_777.items())

    blocks_r_767 = load_registry_entries(reg_767, "minecraft:block")
    blocks_r_777 = load_registry_entries(reg_777, "minecraft:block")
    block_runs = rle_encode(map_registry_pairs(blocks_r_767, blocks_r_777, BLOCK_RENAMES_767_TO_777))
    block_name_to_777 = sorted_stripped_777(blocks_r_777)

    block_state_info_767: list[tuple[str, int, int]] = []
    for bname, binfo in blocks_767.items():
        ids = [int(st["id"]) for st in binfo["states"]]
        lo = min(ids)
        hi = max(ids)
        if hi - lo + 1 != len(ids):
            raise RuntimeError(f"Non-contiguous block state span for {bname}")
        block_state_info_767.append((strip_minecraft_ns(bname), lo, len(ids)))
    block_state_info_767.sort(key=lambda t: t[0])

    items_767 = load_registry_entries(reg_767, "minecraft:item")
    items_777 = load_registry_entries(reg_777, "minecraft:item")
    item_pairs_767_to_777 = map_registry_pairs(items_767, items_777, ITEM_RENAMES_767_TO_777)
    item_runs_777_to_767 = rle_encode([(d, s) for s, d in item_pairs_767_to_777])
    item_names_767 = id_ordered_names(items_767)
    item_name_to_777 = sorted_stripped_777(items_777)

    ents_767 = load_registry_entries(reg_767, "minecraft:entity_type")
    ents_777 = load_registry_entries(reg_777, "minecraft:entity_type")
    ent_names_767 = id_ordered_names(ents_767)
    ent_name_to_777 = sorted_stripped_777(ents_777)

    fluids_767 = load_registry_entries(reg_767, "minecraft:fluid")
    fluids_777 = load_registry_entries(reg_777, "minecraft:fluid")
    fluid_runs = rle_encode(map_registry_pairs(fluids_767, fluids_777))
    fluid_name_to_777 = sorted_stripped_777(fluids_777)

    menus_767 = load_registry_entries(reg_767, "minecraft:menu")
    menus_777 = load_registry_entries(reg_777, "minecraft:menu")
    menu_runs = rle_encode(map_registry_pairs(menus_767, menus_777))
    menu_name_to_777 = sorted_stripped_777(menus_777)

    effects_767 = load_registry_entries(reg_767, "minecraft:mob_effect")
    effects_777 = load_registry_entries(reg_777, "minecraft:mob_effect")
    effect_pairs = map_registry_pairs(effects_767, effects_777)
    effect_runs_767_to_777 = rle_encode(effect_pairs)
    effect_runs_777_to_767 = rle_encode([(d, s) for s, d in effect_pairs])
    effect_name_to_777 = sorted_stripped_777(effects_777)

    attrs_767 = load_registry_entries(reg_767, "minecraft:attribute")
    attrs_777 = load_registry_entries(reg_777, "minecraft:attribute")
    attr_runs = rle_encode(map_registry_pairs(attrs_767, attrs_777, strip_attr_prefixes=True))
    attr_name_to_777 = sorted_stripped_777(attrs_777)

    potions_767 = load_registry_entries(reg_767, "minecraft:potion")
    potions_777 = load_registry_entries(reg_777, "minecraft:potion")
    potion_runs = rle_encode(map_registry_pairs(potions_767, potions_777))
    potion_name_to_777 = sorted_stripped_777(potions_777)

    be_767 = load_registry_entries(reg_767, "minecraft:block_entity_type")
    be_777 = load_registry_entries(reg_777, "minecraft:block_entity_type")
    be_runs = rle_encode(map_registry_pairs(be_767, be_777))
    be_names_767 = id_ordered_names(be_767)
    be_name_to_777 = sorted_stripped_777(be_777)

    part_767 = load_registry_entries(reg_767, "minecraft:particle_type")
    part_777 = load_registry_entries(reg_777, "minecraft:particle_type")
    part_runs = rle_encode(map_registry_pairs(part_767, part_777))
    part_names_767 = id_ordered_names(part_767)
    part_name_to_777 = sorted_stripped_777(part_777)

    sound_767 = load_registry_entries(reg_767, "minecraft:sound_event")
    sound_777 = load_registry_entries(reg_777, "minecraft:sound_event")
    sound_runs = rle_encode(map_registry_pairs(sound_767, sound_777))
    sound_names_767 = id_ordered_names(sound_767)
    sound_name_to_777 = sorted_stripped_777(sound_777)

    cmd_767 = load_registry_entries(reg_767, "minecraft:command_argument_type")
    cmd_777 = load_registry_entries(reg_777, "minecraft:command_argument_type")
    cmd_runs = rle_encode(map_registry_pairs(cmd_767, cmd_777))
    cmd_names_767 = id_ordered_names(cmd_767)

    dc_767 = load_registry_entries(reg_767, "minecraft:data_component_type")
    dc_names_767 = id_ordered_names(dc_767)

    fluid_states: list[int] = []
    for bname, binfo in blocks_777.items():
        always = bname in ALWAYS_FLUID_BLOCKS
        for st in binfo["states"]:
            if always or (st.get("properties") or {}).get("waterlogged") == "true":
                fluid_states.append(int(st["id"]))
    fluid_ranges = collapse_ranges(fluid_states)

    parts = [
        "// @generated by scripts/generate_protocol_tables.py -- DO NOT EDIT BY HAND.\n"
        f"// Sources: Mojang {SRC_GAME_VERSION} (767) & {revs['sunrise_game']} (777) --reports\n"
        f"//          sunrise-org/sunrise @ {revs['sunrise_rev']}\n",
        "const BLOCK_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(block_runs)}\n"
        "];\n",
        "const BLOCK_NAME_TO_777: &[(&str, u32)] = &[\n"
        f"{format_name_id_pairs(block_name_to_777)}\n"
        "];\n",
        "const BLOCK_STATE_INFO_767: &[(&str, u32, u32)] = &[\n"
        f"{format_block_state_info(block_state_info_767)}\n"
        "];\n",
        "const ITEM_RUNS_777_TO_767: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(item_runs_777_to_767)}\n"
        "];\n",
        "const ITEM_NAMES_767: &[&str] = &[\n"
        f"{format_str_list(item_names_767)}\n"
        "];\n",
        "const ITEM_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(item_name_to_777)}\n"
        "];\n",
        "/// `minecraft:armor_stand` entity type ID in protocol `767` (`1.21.1`).\n"
        "#[allow(dead_code)]\n"
        f"pub const ENTITY_767_ARMOR_STAND: i32 = {ents_767['minecraft:armor_stand']};\n"
        "/// `minecraft:experience_orb` entity type ID in protocol `767` (`1.21.1`).\n"
        "#[allow(dead_code)]\n"
        f"pub const ENTITY_767_EXPERIENCE_ORB: i32 = {ents_767['minecraft:experience_orb']};\n"
        "/// `minecraft:falling_block` entity type ID in protocol `767` (`1.21.1`).\n"
        "#[allow(dead_code)]\n"
        f"pub const ENTITY_767_FALLING_BLOCK: i32 = {ents_767['minecraft:falling_block']};\n"
        "/// `minecraft:player` entity type ID in protocol `767` (`1.21.1`).\n"
        "#[allow(dead_code)]\n"
        f"pub const ENTITY_767_PLAYER: i32 = {ents_767['minecraft:player']};\n"
        f"/// `minecraft:experience_orb` entity type ID in protocol `777` (`{revs['sunrise_game']}`).\n"
        "#[allow(dead_code)]\n"
        f"pub const ENTITY_777_EXPERIENCE_ORB: i32 = {ents_777['minecraft:experience_orb']};\n"
        f"/// `minecraft:player` entity type ID in protocol `777` (`{revs['sunrise_game']}`).\n"
        "#[allow(dead_code)]\n"
        f"pub const ENTITY_777_PLAYER: i32 = {ents_777['minecraft:player']};\n",
        "const ENTITY_NAMES_767: &[&str] = &[\n"
        f"{format_str_list(ent_names_767)}\n"
        "];\n",
        "const ENTITY_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(ent_name_to_777)}\n"
        "];\n",
        "const FLUID_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(fluid_runs)}\n"
        "];\n",
        "const FLUID_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(fluid_name_to_777)}\n"
        "];\n",
        "const MENU_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(menu_runs)}\n"
        "];\n",
        "const MENU_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(menu_name_to_777)}\n"
        "];\n",
        "const MOB_EFFECT_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(effect_runs_767_to_777)}\n"
        "];\n",
        "const MOB_EFFECT_RUNS_777_TO_767: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(effect_runs_777_to_767)}\n"
        "];\n",
        "const MOB_EFFECT_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(effect_name_to_777)}\n"
        "];\n",
        "const ATTRIBUTE_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(attr_runs)}\n"
        "];\n",
        "const ATTRIBUTE_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(attr_name_to_777)}\n"
        "];\n",
        "const POTION_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(potion_runs)}\n"
        "];\n",
        "const POTION_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(potion_name_to_777)}\n"
        "];\n",
        "const BLOCK_ENTITY_TYPE_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(be_runs)}\n"
        "];\n",
        "const BLOCK_ENTITY_NAMES_767: &[&str] = &[\n"
        f"{format_str_list(be_names_767)}\n"
        "];\n",
        "const BLOCK_ENTITY_TYPE_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(be_name_to_777)}\n"
        "];\n",
        "const PARTICLE_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(part_runs)}\n"
        "];\n",
        "const PARTICLE_NAMES_767: &[&str] = &[\n"
        f"{format_str_list(part_names_767)}\n"
        "];\n",
        "const PARTICLE_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(part_name_to_777)}\n"
        "];\n",
        "const SOUND_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(sound_runs)}\n"
        "];\n",
        "const SOUND_NAMES_767: &[&str] = &[\n"
        f"{format_str_list(sound_names_767, per_line=3)}\n"
        "];\n",
        "const SOUND_NAME_TO_777: &[(&str, i32)] = &[\n"
        f"{format_name_id_pairs(sound_name_to_777, per_line=2)}\n"
        "];\n",
        "const COMMAND_ARG_RUNS_767_TO_777: &[(u32, u32, u32)] = &[\n"
        f"{format_runs(cmd_runs)}\n"
        "];\n",
        f"/// Exact MC `1.21.1` (`767`) `minecraft:command_argument_type` registry order (`0..={len(cmd_names_767) - 1}`).\n"
        f"pub const VANILLA_COMMAND_ARGS_767: [&str; {len(cmd_names_767)}] = [\n"
        + "".join(f"    {json.dumps(s)},\n" for s in cmd_names_767)
        + "];\n",
        f"/// Exact MC `1.21.1` (`767`) `minecraft:data_component_type` registration order (`0..={len(dc_names_767) - 1}`).\n"
        f"pub const VANILLA_DATA_COMPONENTS_767: [&str; {len(dc_names_767)}] = [\n"
        + "".join(f"    {json.dumps(s)},\n" for s in dc_names_767)
        + "];\n",
        f"/// Inclusive `(lo, hi)` ranges of `{revs['sunrise_game']}` (`777`) block state IDs that carry fluid\n"
        f"/// ({len(fluid_states):,} fluid-bearing states across {len(fluid_ranges):,} ranges).\n"
        "const FLUID_BEARING_RANGES_777: &[(u32, u32)] = &[\n"
        f"{format_ranges(fluid_ranges)}\n"
        "];\n",
    ]
    return "\n".join(parts)


def strip_rust_comments(text: str) -> str:
    """Remove Rust line (//) and nested block (/* ... */) comments while preserving strings."""
    out: list[str] = []
    i = 0
    n = len(text)
    in_string = False
    block_depth = 0
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                i += 2
                if block_depth == 0:
                    out.append(" ")
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
        elif in_string:
            out.append(ch)
            if ch == "\\" and i + 1 < n:
                out.append(nxt)
                i += 2
            elif ch == '"':
                in_string = False
                i += 1
            else:
                i += 1
        else:
            if ch == '"':
                in_string = True
                out.append(ch)
                i += 1
            elif ch == "/" and nxt == "/":
                i += 2
                while i < n and text[i] != "\n":
                    i += 1
            elif ch == "/" and nxt == "*":
                block_depth = 1
                i += 2
            else:
                out.append(ch)
                i += 1
    return "".join(out)


def parse_sunrise_entity_serializers(src: str, entity_names_777: list[str]) -> list[list[int]]:
    clean_src = strip_rust_comments(src)

    const_slices: dict[str, list[int]] = {}
    for m in re.finditer(
        r"(?:pub(?:\([^)]*\))?\s+)?const\s+([A-Z0-9_]+)\s*:\s*&\[(?:i32|u8|u32|usize)\]\s*=\s*&\[([^\]]*)\];",
        clean_src,
        flags=re.DOTALL,
    ):
        name = m.group(1)
        nums = [int(x) for x in re.findall(r"\d+", m.group(2))]
        const_slices[name] = nums

    m = re.search(
        r"(?:pub(?:\([^)]*\))?\s+)?(?:const|static)\s+ENTITY_SERIALIZERS\s*:\s*[^=]+=\s*&?\[(.*?)\];",
        clean_src,
        flags=re.DOTALL,
    )
    if not m:
        raise RuntimeError("Could not find `ENTITY_SERIALIZERS` in Sunrise entity_data_schema.rs")
    body = m.group(1)

    by_name: dict[str, list[int]] = {}
    for em in re.finditer(
        r'\(\s*"([^"]+)"\s*,\s*(&\[[^\]]*\]|[A-Z][A-Z0-9_]*)\s*,?\s*\)',
        body,
        flags=re.DOTALL,
    ):
        ename = em.group(1)
        val = em.group(2)
        if val.startswith("&["):
            by_name[ename] = [int(x) for x in re.findall(r"\d+", val)]
        elif val in const_slices:
            by_name[ename] = list(const_slices[val])
        else:
            raise RuntimeError(f"Unrecognized serializer const {val!r} for {ename}")

    schemas: list[list[int]] = []
    for ename in entity_names_777:
        if ename not in by_name:
            raise RuntimeError(f"Missing Sunrise ENTITY_SERIALIZERS entry for {ename}")
        schemas.append(by_name[ename])
    return schemas


def verify_horizon_zombie_779_override(translate_v26_3_src: str) -> None:
    if not re.search(r"DATA_FROSTBITE_CONVERSION_ID\b[^\n]*\bat\s+(?:index\s+)?19\b", translate_v26_3_src):
        raise RuntimeError(
            "Expected Horizon translate/v26_3.rs to document Zombie.DATA_FROSTBITE_CONVERSION_ID at index 19"
        )

    non_test_src = translate_v26_3_src.split("#[cfg(test)]", 1)[0]
    code = strip_rust_comments(non_test_src)
    fn_match = re.search(
        r"pub\s+fn\s+entity_data\s*\([^)]*\)\s*\{(.*)\}",
        code,
        flags=re.DOTALL,
    )
    if not fn_match:
        raise RuntimeError("Could not find `pub fn entity_data` in Horizon translate/v26_3.rs")
    fn_body = fn_match.group(1)

    has_zv_guard = bool(re.search(r"kind\s*!=\s*et::ZOMBIE_VILLAGER", fn_body))
    has_range_shift = bool(
        re.search(
            r"matches!\s*\(\s*\*index\s*,\s*19\.\.=21\s*\)\s*\{\s*\*index\s*\+=\s*1\s*;\s*\}",
            fn_body,
            flags=re.DOTALL,
        )
    )
    if not (has_zv_guard and has_range_shift):
        raise RuntimeError(
            "Unsupported Horizon translate/v26_3.rs entity_data shift layout: "
            "expected ZOMBIE_VILLAGER indices 19..=21 shifted by +1"
        )


def generate_entity_data_schema(
    reg_777: dict[str, Any],
    sunrise_schema_src: str,
    horizon_translate_src: str,
    revs: dict[str, str],
) -> str:
    ents_777 = load_registry_entries(reg_777, "minecraft:entity_type")
    entity_names_777 = id_ordered_names(ents_777)
    schemas_777 = parse_sunrise_entity_serializers(sunrise_schema_src, entity_names_777)
    verify_horizon_zombie_779_override(horizon_translate_src)

    zombie_id = ents_777["minecraft:zombie"]
    zv_id = ents_777[ZOMBIE_VILLAGER_779_NAME]
    zombie_779 = list(schemas_777[zombie_id])
    zombie_779.insert(19, BOOLEAN_SERIALIZER_ID)
    zv_779 = list(schemas_777[zv_id])
    zv_779.insert(19, BOOLEAN_SERIALIZER_ID)

    zombie_family_ids = sorted(ents_777[n] for n in ZOMBIE_779_OVERRIDE_NAMES)
    for zid in zombie_family_ids:
        if schemas_777[zid] != schemas_777[zombie_id]:
            raise RuntimeError(
                f"Expected zombie-family entity {entity_names_777[zid]} to share base zombie 777 schema"
            )

    def fmt_slice(vals: list[int]) -> str:
        return "&[" + ", ".join(str(v) for v in vals) + "]"

    lines = [
        "// @generated by scripts/generate_protocol_tables.py -- DO NOT EDIT BY HAND.",
        f"// Sources: sunrise-org/sunrise @ {revs['sunrise_rev']} (ENTITY_SERIALIZERS)",
        f"//          horizon-rust/horizon @ {revs['horizon_rev']} (translate/v26_3.rs)",
        f"//          Mojang {revs['sunrise_game']} (777) registries.json",
        "",
        "/// Base `Entity` serializer prefix shared by all vanilla entity types.",
        f"const BASE: &[i32] = {fmt_slice(schemas_777[ents_777['minecraft:wind_charge']])};",
        "",
        "/// Canonical `777` entity IDs whose `779` (`26.4.1`) schema differs from `777` (`26.3`)",
        "/// due to `Zombie::DATA_FROSTBITE_CONVERSION_ID` (`BOOLEAN = 8`) inserted at index 19.",
        f"const ZOMBIE_779: &[i32] = {fmt_slice(zombie_779)};",
        f"const ZOMBIE_VILLAGER_779: &[i32] = {fmt_slice(zv_779)};",
        "",
        "/// Return the Horizon `26.4.1` (`779`) schema override for a canonical `777` entity ID,",
        "/// or `None` when the `779` schema is identical to `SCHEMA_777_BY_ENTITY_777`.",
        "#[inline]",
        "pub(crate) fn schema_779_override(entity_777: i32) -> Option<&'static [i32]> {",
        "    match entity_777 {",
        f"        {' | '.join(str(i) for i in zombie_family_ids)} => Some(ZOMBIE_779),",
        f"        {zv_id} => Some(ZOMBIE_VILLAGER_779),",
        "        _ => None,",
        "    }",
        "}",
        "",
        f"/// Expected `777` (`{revs['sunrise_game']}`) serializer IDs per slot index, indexed by canonical `777` entity ID.",
        f"const SCHEMA_777_BY_ENTITY_777: [&[i32]; {len(schemas_777)}] = [",
    ]
    for idx, (ename, schema) in enumerate(zip(entity_names_777, schemas_777)):
        lines.append(f"    // {idx}: {ename}")
        lines.append(f"    {fmt_slice(schema)},")
    lines.append("];")
    lines.append("")
    return "\n".join(lines)


def generate_v779_ids(horizon_v26_3_ids_src: str, revs: dict[str, str]) -> str:
    raw_lines = horizon_v26_3_ids_src.splitlines()
    start = 0
    while start < len(raw_lines) and (
        raw_lines[start].startswith("//!") or raw_lines[start].strip() == ""
    ):
        start += 1

    end = len(raw_lines)
    for i in range(start, len(raw_lines)):
        if raw_lines[i].startswith("pub const IDS:"):
            end = i
            break
    while end > start and (
        raw_lines[end - 1].strip() == ""
        or raw_lines[end - 1].lstrip().startswith("///")
        or raw_lines[end - 1].lstrip().startswith("#[")
    ):
        end -= 1

    body = "\n".join(raw_lines[start:end])
    if "pub const OLD_STATES:" not in body or "pub const BLOCK_STATE_UP:" not in body:
        raise RuntimeError("Horizon v26_3_ids.rs did not contain expected ID tables")

    header = (
        "// @generated by scripts/generate_protocol_tables.py -- DO NOT EDIT BY HAND.\n"
        f"// Source: horizon-rust/horizon @ {revs['horizon_rev']}\n"
        "//         crates/horizon-protocol/src/adapter/v26_3_ids.rs\n\n"
    )
    return header + body + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="Verify checked-in generated files match fresh generator output (non-zero on drift).",
    )
    parser.add_argument(
        "--cache-dir",
        default="target/protocol-codegen-cache",
        help="Cache directory for downloaded Mojang reports and upstream source files.",
    )
    parser.add_argument(
        "--java",
        default=os.environ.get("JAVA_BIN") or shutil.which("java") or "java",
        help="Path to Java executable (Java 25+ required for Minecraft 26.3 --reports).",
    )
    parser.add_argument("--reports-1-21-1", help="Optional local path to 1.21.1 generated/reports dir.")
    parser.add_argument("--reports-26-3", help="Optional local path to 26.3 generated/reports dir.")
    parser.add_argument("--sunrise-entity-schema", help="Optional local path to Sunrise entity_data_schema.rs.")
    parser.add_argument("--horizon-v26-3-ids", help="Optional local path to Horizon v26_3_ids.rs.")
    parser.add_argument("--horizon-translate-v26-3", help="Optional local path to Horizon translate/v26_3.rs.")
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    cache_dir = Path(args.cache_dir)
    if not cache_dir.is_absolute():
        cache_dir = repo_root / cache_dir

    revs = read_pinned_revs(repo_root)

    reports_767 = (
        Path(args.reports_1_21_1)
        if args.reports_1_21_1
        else ensure_mojang_reports(SRC_GAME_VERSION, cache_dir, args.java)
    )
    reports_777 = (
        Path(args.reports_26_3)
        if args.reports_26_3
        else ensure_mojang_reports(revs["sunrise_game"], cache_dir, args.java)
    )

    reg_767 = json.loads((reports_767 / "registries.json").read_text(encoding="utf-8"))
    blocks_767 = json.loads((reports_767 / "blocks.json").read_text(encoding="utf-8"))
    reg_777 = json.loads((reports_777 / "registries.json").read_text(encoding="utf-8"))
    blocks_777 = json.loads((reports_777 / "blocks.json").read_text(encoding="utf-8"))

    sunrise_schema_url = (
        f"https://raw.githubusercontent.com/sunrise-org/sunrise/{revs['sunrise_rev']}"
        "/crates/sunrise-gameplay-common/src/game/network/remote/entity_data_schema.rs"
    )
    horizon_v26_3_ids_url = (
        f"https://raw.githubusercontent.com/horizon-rust/horizon/{revs['horizon_rev']}"
        "/crates/horizon-protocol/src/adapter/v26_3_ids.rs"
    )
    horizon_translate_url = (
        f"https://raw.githubusercontent.com/horizon-rust/horizon/{revs['horizon_rev']}"
        "/crates/horizon-protocol/src/adapter/translate/v26_3.rs"
    )

    sunrise_schema_src = (
        Path(args.sunrise_entity_schema).read_text(encoding="utf-8")
        if args.sunrise_entity_schema
        else fetch_cached_text(
            sunrise_schema_url,
            cache_dir / "upstream" / f"sunrise_{revs['sunrise_rev']}_entity_data_schema.rs",
        )
    )
    horizon_v26_3_ids_src = (
        Path(args.horizon_v26_3_ids).read_text(encoding="utf-8")
        if args.horizon_v26_3_ids
        else fetch_cached_text(
            horizon_v26_3_ids_url,
            cache_dir / "upstream" / f"horizon_{revs['horizon_rev']}_v26_3_ids.rs",
        )
    )
    horizon_translate_src = (
        Path(args.horizon_translate_v26_3).read_text(encoding="utf-8")
        if args.horizon_translate_v26_3
        else fetch_cached_text(
            horizon_translate_url,
            cache_dir / "upstream" / f"horizon_{revs['horizon_rev']}_translate_v26_3.rs",
        )
    )

    outputs: dict[Path, str] = {
        repo_root / "src" / "vanilla_map_generated.rs": generate_vanilla_map(
            reg_767, reg_777, blocks_767, blocks_777, revs
        ),
        repo_root / "src" / "vanilla_registries_generated.rs": generate_vanilla_registries(
            reg_767, reg_777, blocks_767, blocks_777, revs
        ),
        repo_root / "src" / "translate" / "entity_data_schema_generated.rs": generate_entity_data_schema(
            reg_777, sunrise_schema_src, horizon_translate_src, revs
        ),
        repo_root / "src" / "translate" / "v779_ids_generated.rs": generate_v779_ids(
            horizon_v26_3_ids_src, revs
        ),
    }

    if args.check:
        drifted = False
        for path, expected in outputs.items():
            rel = path.relative_to(repo_root).as_posix()
            if not path.is_file():
                print(f"DRIFT: missing generated file {rel}", file=sys.stderr)
                drifted = True
                continue
            actual = path.read_text(encoding="utf-8")
            if actual != expected:
                drifted = True
                print(f"DRIFT: {rel} differs from generated output:", file=sys.stderr)
                diff = list(
                    difflib.unified_diff(
                        actual.splitlines(keepends=True),
                        expected.splitlines(keepends=True),
                        fromfile=f"a/{rel}",
                        tofile=f"b/{rel}",
                        n=2,
                    )
                )
                sys.stderr.writelines(diff[:120])
                if len(diff) > 120:
                    print(f"... ({len(diff) - 120} more diff lines truncated)", file=sys.stderr)
        if drifted:
            print(
                "\nProtocol tables are out of date. Re-run `python3 scripts/generate_protocol_tables.py`.",
                file=sys.stderr,
            )
            return 1
        print(f"OK: all {len(outputs)} generated protocol table files are up to date.")
        return 0

    for path, content in outputs.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        rel = path.relative_to(repo_root).as_posix()
        print(f"Wrote {rel} ({len(content):,} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
