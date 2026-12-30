//! Deterministic, sanitized multi-phase framed packet-capture replay harness.
//!
//! Exercises the full `ConnectionTranslator` + Minecraft packet framing + per-direction
//! compression pipeline across:
//! 1. Handshake & Login (including `LoginCompression` split-activation on Horizon 779)
//! 2. Configuration (NeoForge `c:register`, `neoforge:frozen_registry` snapshots,
//!    `sunrise:payloads` / `horizon:payloads` + `*:menu_extra` negotiation,
//!    `RegistryData` for `dimension_type` and `worldgen/biome`, `UpdateTags`,
//!    `FinishConfiguration`)
//! 3. Play (`LOGIN`, `LEVEL_CHUNK_WITH_LIGHT` with modded block state + sign block entity,
//!    `BLOCK_ENTITY_DATA`, `ADD_ENTITY` for vanilla + modded placeholder entities,
//!    `SET_ENTITY_DATA` with vanilla + mod-injected metadata slots, `CONTAINER_SET_CONTENT`
//!    with vanilla + modded items, `COMMANDS` with remapped + modded parser IDs, and C2S Play)
//! 4. `RESPAWN` dimension switch cycle (Overworld -> Nether + entity spawn/metadata)
//! 5. `START_CONFIGURATION` -> in-flight C2S Play drain -> `CONFIGURATION_ACKNOWLEDGED`
//!    -> second Configuration + Play `LOGIN` cycle
//!
//! All capture fixtures are strictly synthetic and scrubbed of any real server addresses,
//! player usernames, or UUIDs.

use std::collections::BTreeMap;
use std::io::Cursor;

use crate::api::BridgeRegistry;
use crate::neoforge;
use crate::target::TargetKind;
use crate::translate::{
    CompressionUpdate, ConnectionTranslator, LifecycleEvent, ProtocolState, UpstreamTarget,
    configuration, gameplay, login, play,
};
use crate::vanilla_registries;
use crate::wire::{self, NbtValue, Reader, Writer};

/// Synthetic placeholder server address used in all sanitized capture fixtures.
pub const SCRUBBED_UPSTREAM_HOST: &str = "bridge.example.invalid";
pub const SCRUBBED_UPSTREAM_PORT: u16 = 25565;
/// Synthetic placeholder player name used in all sanitized capture fixtures.
pub const SCRUBBED_PLAYER_NAME: &str = "ReplayTester";
/// Synthetic RFC 4122 v4 placeholder UUID used in all sanitized capture fixtures.
pub const SCRUBBED_PLAYER_UUID: u128 = 0x0000_0000_0000_4000_8000_0000_0000_0001;

/// Synthetic modded `767` registry IDs registered via `neoforge:frozen_registry` in the fixture.
/// Decoded target packets must never leak these raw `767` IDs.
pub const RAW_767_MODDED_BLOCK_ID: u32 = 30_000;
pub const RAW_767_MODDED_ITEM_ID: i32 = 5_000;
pub const RAW_767_MODDED_ENTITY_ID: i32 = 500;
pub const RAW_767_MODDED_CMD_ARG_ID: i32 = 250;

/// Public target selector for external protocol-decoder replay suites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayTarget {
    Sunrise777,
    Horizon779,
}

impl ReplayTarget {
    pub(crate) const fn to_target_kind(self) -> TargetKind {
        match self {
            Self::Sunrise777 => TargetKind::Sunrise777,
            Self::Horizon779 => TargetKind::Horizon779,
        }
    }

    pub const fn protocol_version(self) -> i32 {
        self.to_target_kind().protocol_version()
    }
}

/// Direction of a framed packet in a capture sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureDirection {
    /// Target client (`777` / `779`) -> Bridge -> Upstream NeoForge (`767`) server.
    ClientToServer,
    /// Upstream NeoForge (`767`) server -> Bridge -> Target client (`777` / `779`).
    ServerToClient,
}

/// Protocol phase in effect when a peer decodes an emitted packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturePhase {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}

impl From<ProtocolState> for CapturePhase {
    fn from(s: ProtocolState) -> Self {
        match s {
            ProtocolState::Handshake => Self::Handshake,
            ProtocolState::Status => Self::Status,
            ProtocolState::Login => Self::Login,
            ProtocolState::Configuration => Self::Configuration,
            ProtocolState::Play => Self::Play,
        }
    }
}

/// A single length-prefixed Minecraft wire frame in a sanitized capture fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedFrame {
    pub label: &'static str,
    pub direction: CaptureDirection,
    pub frame_bytes: Vec<u8>,
}

/// A single packet emitted by the bridge after full wire framing + compression round-trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedPacket {
    pub step_label: &'static str,
    pub phase: CapturePhase,
    pub packet_id: i32,
    pub payload: Vec<u8>,
    pub raw_frame_len: usize,
}

/// Summary of replaying a full multi-phase capture through `ConnectionTranslator`.
#[derive(Debug, Clone)]
pub struct ReplayResult {
    pub target: ReplayTarget,
    /// Every S2C packet emitted to the target client (`777` or `779`), tagged with the exact
    /// clientbound protocol phase in which the client decodes it.
    pub clientbound: Vec<EmittedPacket>,
    /// Every C2S packet emitted to the upstream `767` server, tagged with the exact
    /// serverbound protocol phase in which the server decodes it.
    pub serverbound: Vec<EmittedPacket>,
    pub final_c2s_phase: CapturePhase,
    pub final_s2c_phase: CapturePhase,
    pub respawn_events: usize,
    pub start_configuration_events: usize,
    pub client_compression_in: Option<i32>,
    pub client_compression_out: Option<i32>,
    pub server_compression_in: Option<i32>,
    pub server_compression_out: Option<i32>,
}

#[derive(Debug, Default, Clone, Copy)]
struct ReplayCompression {
    server_in: Option<i32>,
    server_out: Option<i32>,
    client_in: Option<i32>,
    client_out: Option<i32>,
}

impl ReplayCompression {
    fn apply(&mut self, update: CompressionUpdate) {
        match update {
            CompressionUpdate::Both(v) => {
                self.server_in = v;
                self.server_out = v;
                self.client_in = v;
                self.client_out = v;
            }
            CompressionUpdate::ServerOnly(v) => {
                self.server_in = v;
                self.server_out = v;
            }
            CompressionUpdate::ClientOutbound(v) => {
                self.client_out = v;
            }
            CompressionUpdate::ClientInbound(v) => {
                self.client_in = v;
            }
        }
    }
}

/// Look up the expected `SynchedEntityData` serializer ID for a target client entity type
/// (canonical `777` ID) and metadata slot index.
pub fn expected_entity_data_serializer(
    target: ReplayTarget,
    entity_type_777: i32,
    index: u8,
) -> Option<i32> {
    crate::translate::entity_data_schema::schema_for_entity_777(
        entity_type_777,
        target.to_target_kind(),
    )?
    .get(usize::from(index))
    .copied()
}

/// Return the canonical `777` (`26.3`) entity type ID for `minecraft:player`.
pub fn player_entity_type_777() -> i32 {
    vanilla_registries::canonical_entity_name_to_777("minecraft:player")
        .expect("minecraft:player must exist in canonical 777 entity registry")
}

/// Frame a `(packet_id, payload)` pair with optional zlib compression threshold.
fn frame_packet(packet_id: i32, payload: &[u8], compression: Option<i32>) -> Vec<u8> {
    let mut buf = Vec::new();
    wire::write_frame(&mut buf, packet_id, payload, compression)
        .expect("in-memory write_frame must succeed");
    buf
}

/// Round-trip an emitted packet through `wire::write_frame` -> `wire::read_frame`
/// to verify length-prefixing and compression framing end-to-end.
fn roundtrip_emitted_frame(
    step_label: &'static str,
    phase: CapturePhase,
    packet_id: i32,
    payload: &[u8],
    compression: Option<i32>,
) -> Result<EmittedPacket, String> {
    let mut wire_bytes = Vec::new();
    wire::write_frame(&mut wire_bytes, packet_id, payload, compression)
        .map_err(|e| format!("{step_label}: write_frame failed for id {packet_id}: {e}"))?;
    let raw_frame_len = wire_bytes.len();
    let mut cursor = Cursor::new(&wire_bytes);
    let (decoded_id, decoded_payload) = wire::read_frame(&mut cursor, compression)
        .map_err(|e| format!("{step_label}: read_frame failed for id {packet_id}: {e}"))?;
    if cursor.position() as usize != wire_bytes.len() {
        return Err(format!(
            "{step_label}: trailing unconsumed frame bytes ({} left)",
            wire_bytes.len() - cursor.position() as usize
        ));
    }
    if decoded_id != packet_id || decoded_payload != payload {
        return Err(format!(
            "{step_label}: frame round-trip mismatch for id {packet_id}"
        ));
    }
    Ok(EmittedPacket {
        step_label,
        phase,
        packet_id: decoded_id,
        payload: decoded_payload,
        raw_frame_len,
    })
}

/// Replay a sequence of framed C2S and S2C packets through `ConnectionTranslator`,
/// mirroring the exact framing, state-transition, and compression semantics of `src/proxy.rs`.
/// Replay a framed capture using a fresh default `BridgeRegistry`.
pub fn replay_capture_default(
    target: ReplayTarget,
    frames: &[CapturedFrame],
) -> Result<ReplayResult, String> {
    let registry = BridgeRegistry::new();
    replay_capture(target, frames, &registry)
}

pub(crate) fn replay_capture(
    target: ReplayTarget,
    frames: &[CapturedFrame],
    registry: &BridgeRegistry,
) -> Result<ReplayResult, String> {
    let upstream = UpstreamTarget {
        host: SCRUBBED_UPSTREAM_HOST.to_owned(),
        port: SCRUBBED_UPSTREAM_PORT,
    };
    let mut translator =
        ConnectionTranslator::with_extra_channels_for_target(upstream, Vec::new(), target.to_target_kind());
    let mut compression = ReplayCompression::default();
    let mut clientbound = Vec::new();
    let mut serverbound = Vec::new();
    let mut respawn_events = 0usize;
    let mut start_configuration_events = 0usize;

    for frame in frames {
        let mut cursor = Cursor::new(&frame.frame_bytes);
        match frame.direction {
            CaptureDirection::ClientToServer => {
                let (packet_id, payload) = wire::read_frame(&mut cursor, compression.client_in)
                    .map_err(|e| format!("{} (c2s read_frame): {e}", frame.label))?;
                if cursor.position() as usize != frame.frame_bytes.len() {
                    return Err(format!(
                        "{}: c2s fixture frame has {} trailing bytes",
                        frame.label,
                        frame.frame_bytes.len() - cursor.position() as usize
                    ));
                }
                let prev_c2s = translator.c2s_state;
                let prev_s2c = translator.s2c_state;
                let actions = translator
                    .translate_c2s(packet_id, &payload, registry)
                    .map_err(|e| {
                        format!(
                            "{} (translate_c2s state={prev_c2s:?} id=0x{packet_id:02x}): {e}",
                            frame.label
                        )
                    })?;
                if let Some(reason) = actions.disconnect_reason {
                    return Err(format!("{} (c2s disconnect): {reason}", frame.label));
                }
                // `reply_to_sender` on LoginAcknowledged / ConfigurationAcknowledged carries
                // Configuration-phase queries emitted immediately after transitioning into
                // Configuration; otherwise it is read by the client in `prev_s2c`.
                let reply_phase = if actions.next_state == Some(ProtocolState::Configuration) {
                    CapturePhase::Configuration
                } else {
                    CapturePhase::from(prev_s2c)
                };
                for (rep_id, rep_payload) in &actions.reply_to_sender {
                    clientbound.push(roundtrip_emitted_frame(
                        frame.label,
                        reply_phase,
                        *rep_id,
                        rep_payload,
                        compression.client_out,
                    )?);
                }
                for (fwd_id, fwd_payload) in &actions.forward {
                    serverbound.push(roundtrip_emitted_frame(
                        frame.label,
                        CapturePhase::from(prev_c2s),
                        *fwd_id,
                        fwd_payload,
                        compression.server_out,
                    )?);
                }
                if let Some(upd) = actions.set_compression {
                    compression.apply(upd);
                }
                for ev in actions.lifecycle_events {
                    match ev {
                        LifecycleEvent::Respawn => respawn_events += 1,
                        LifecycleEvent::StartConfiguration => start_configuration_events += 1,
                    }
                }
            }
            CaptureDirection::ServerToClient => {
                let (packet_id, payload) = wire::read_frame(&mut cursor, compression.server_in)
                    .map_err(|e| format!("{} (s2c read_frame): {e}", frame.label))?;
                if cursor.position() as usize != frame.frame_bytes.len() {
                    return Err(format!(
                        "{}: s2c fixture frame has {} trailing bytes",
                        frame.label,
                        frame.frame_bytes.len() - cursor.position() as usize
                    ));
                }
                let prev_s2c = translator.s2c_state;
                let prev_c2s = translator.c2s_state;
                let actions = translator
                    .translate_s2c(packet_id, &payload, registry)
                    .map_err(|e| {
                        format!(
                            "{} (translate_s2c state={prev_s2c:?} id=0x{packet_id:02x}): {e}",
                            frame.label
                        )
                    })?;
                if let Some(reason) = actions.disconnect_reason {
                    return Err(format!("{} (s2c disconnect): {reason}", frame.label));
                }
                let entered_config_from_play = prev_s2c == ProtocolState::Play
                    && actions.next_state == Some(ProtocolState::Configuration);
                for (idx, (fwd_id, fwd_payload)) in actions.forward.iter().enumerate() {
                    // When S2C receives `START_CONFIGURATION` in Play, packet 0 is
                    // `START_CONFIGURATION` itself (decoded in Play) and any subsequent packets
                    // appended by the bridge (`*:payloads` / `*:menu_extra` queries) are decoded
                    // by the client in Configuration.
                    let pkt_phase = if entered_config_from_play && idx > 0 {
                        CapturePhase::Configuration
                    } else {
                        CapturePhase::from(prev_s2c)
                    };
                    clientbound.push(roundtrip_emitted_frame(
                        frame.label,
                        pkt_phase,
                        *fwd_id,
                        fwd_payload,
                        compression.client_out,
                    )?);
                }
                for (rep_id, rep_payload) in &actions.reply_to_sender {
                    serverbound.push(roundtrip_emitted_frame(
                        frame.label,
                        CapturePhase::from(prev_c2s),
                        *rep_id,
                        rep_payload,
                        compression.server_out,
                    )?);
                }
                if let Some(upd) = actions.set_compression {
                    compression.apply(upd);
                }
                for ev in actions.lifecycle_events {
                    match ev {
                        LifecycleEvent::Respawn => respawn_events += 1,
                        LifecycleEvent::StartConfiguration => start_configuration_events += 1,
                    }
                }
            }
        }
    }

    Ok(ReplayResult {
        target,
        clientbound,
        serverbound,
        final_c2s_phase: CapturePhase::from(translator.c2s_state),
        final_s2c_phase: CapturePhase::from(translator.s2c_state),
        respawn_events,
        start_configuration_events,
        client_compression_in: compression.client_in,
        client_compression_out: compression.client_out,
        server_compression_in: compression.server_in,
        server_compression_out: compression.server_out,
    })
}

// ---------------------------------------------------------------------------
// Sanitized 767 <-> 777/779 multi-phase capture fixture builders
// ---------------------------------------------------------------------------

fn encode_custom_payload(channel: &str, body: &[u8]) -> Vec<u8> {
    let mut w = Writer::new();
    w.string(channel);
    w.bytes(body);
    w.data
}

fn encode_handshake_c2s(protocol_version: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(protocol_version);
    w.string(SCRUBBED_UPSTREAM_HOST);
    w.u16(SCRUBBED_UPSTREAM_PORT);
    w.varint(2); // intent = Login
    w.data
}

fn encode_login_start_c2s() -> Vec<u8> {
    let mut w = Writer::new();
    w.string(SCRUBBED_PLAYER_NAME);
    w.uuid(SCRUBBED_PLAYER_UUID);
    w.data
}

fn encode_login_compression_s2c(threshold: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(threshold);
    w.data
}

fn encode_login_finished_767_s2c() -> Vec<u8> {
    let mut w = Writer::new();
    w.uuid(SCRUBBED_PLAYER_UUID);
    w.string(SCRUBBED_PLAYER_NAME);
    w.varint(0); // 0 profile properties
    w.bool(true); // strict_error_handling (767 only; stripped by bridge for 777/779)
    w.data
}

fn encode_c_register_767_s2c() -> Vec<u8> {
    // c:register body: version (VarInt 1), phase (VarInt 0 = Configuration), channels list
    let mut body = Writer::new();
    body.varint(1);
    body.varint(0);
    body.varint(1);
    body.string("neoforge:frozen_registry");
    encode_custom_payload(neoforge::CHANNEL_COMMON_REGISTER, &body.data)
}

fn encode_frozen_registry_767_s2c(registry_name: &str, entries: &[(i32, &str)]) -> Vec<u8> {
    let mut body = Writer::new();
    body.string(registry_name);
    body.varint(entries.len() as i32);
    for &(id, name) in entries {
        body.varint(id);
        body.string(name);
    }
    encode_custom_payload(neoforge::CHANNEL_NEOFORGE_REGISTRY_SNAPSHOT, &body.data)
}

fn encode_client_payloads_offer_body() -> Vec<u8> {
    // Control::Offer: tag 0x01, schema version 0x01, 0 declared channels
    let mut w = Writer::new();
    w.u8(0x01);
    w.u8(0x01);
    w.varint(0);
    w.data
}

fn encode_dimension_type_registry_data_767_s2c() -> Vec<u8> {
    let make_dim_nbt = |min_y: i32, height: i32, logical_height: i32, ultrawarm: i8| -> NbtValue {
        NbtValue::Compound(BTreeMap::from_iter(vec![
            ("min_y".to_owned(), NbtValue::Int(min_y)),
            ("height".to_owned(), NbtValue::Int(height)),
            ("logical_height".to_owned(), NbtValue::Int(logical_height)),
            ("ultrawarm".to_owned(), NbtValue::Byte(ultrawarm)),
            ("natural".to_owned(), NbtValue::Byte(1)),
            ("coordinate_scale".to_owned(), NbtValue::Double(1.0)),
            ("has_skylight".to_owned(), NbtValue::Byte(if ultrawarm == 0 { 1 } else { 0 })),
            ("has_ceiling".to_owned(), NbtValue::Byte(ultrawarm)),
            ("ambient_light".to_owned(), NbtValue::Float(0.0)),
            ("piglin_safe".to_owned(), NbtValue::Byte(ultrawarm)),
            ("bed_works".to_owned(), NbtValue::Byte(if ultrawarm == 0 { 1 } else { 0 })),
            ("respawn_anchor_works".to_owned(), NbtValue::Byte(ultrawarm)),
            ("has_raids".to_owned(), NbtValue::Byte(1)),
            ("infiniburn".to_owned(), NbtValue::String("#minecraft:infiniburn_overworld".to_owned())),
            ("effects".to_owned(), NbtValue::String("minecraft:overworld".to_owned())),
            ("monster_spawn_light_level".to_owned(), NbtValue::Int(0)),
            ("monster_spawn_block_light_limit".to_owned(), NbtValue::Int(0)),
        ]))
    };
    let mut w = Writer::new();
    w.string("minecraft:dimension_type");
    w.varint(2);
    w.string("minecraft:overworld");
    w.bool(true);
    wire::write_nbt_value(&mut w, &make_dim_nbt(-64, 384, 384, 0));
    w.string("minecraft:the_nether");
    w.bool(true);
    wire::write_nbt_value(&mut w, &make_dim_nbt(0, 256, 128, 1));
    w.data
}

fn encode_biome_registry_data_767_s2c() -> Vec<u8> {
    let biome_nbt = NbtValue::Compound(BTreeMap::from_iter(vec![
        ("has_precipitation".to_owned(), NbtValue::Byte(1)),
        ("temperature".to_owned(), NbtValue::Float(0.8)),
        ("downfall".to_owned(), NbtValue::Float(0.4)),
        (
            "effects".to_owned(),
            NbtValue::Compound(BTreeMap::from_iter(vec![
                ("fog_color".to_owned(), NbtValue::Int(12_638_463)),
                ("water_color".to_owned(), NbtValue::Int(4_159_204)),
                ("water_fog_color".to_owned(), NbtValue::Int(329_011)),
                ("sky_color".to_owned(), NbtValue::Int(7_907_327)),
            ])),
        ),
    ]));
    let mut w = Writer::new();
    w.string("minecraft:worldgen/biome");
    w.varint(2);
    w.string("minecraft:plains");
    w.bool(true);
    wire::write_nbt_value(&mut w, &biome_nbt);
    w.string("examplemod:meadow");
    w.bool(true);
    wire::write_nbt_value(&mut w, &biome_nbt);
    w.data
}

fn encode_update_tags_767_s2c() -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(1); // 1 registry
    w.string("minecraft:block");
    w.varint(1); // 1 tag
    w.string("minecraft:mineable/pickaxe");
    w.varint(2); // 2 entries
    w.varint(1); // minecraft:stone
    w.varint(RAW_767_MODDED_BLOCK_ID as i32); // modded block ID
    w.data
}

fn write_common_spawn_info_767(w: &mut Writer, dim_type_idx: i32, dim_name: &str) {
    w.varint(dim_type_idx);
    w.string(dim_name);
    w.i64(0x0123_4567_89ab_cdef); // hashed seed
    w.u8(0); // game_mode = survival
    w.i8(-1); // previous_game_mode = none
    w.bool(false); // is_debug
    w.bool(false); // is_flat
    w.bool(false); // has_death_location
    w.varint(0); // portal_cooldown
}

fn encode_play_login_767_s2c(entity_id: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.i32(entity_id);
    w.bool(false); // hardcore
    w.varint(2); // 2 dimensions
    w.string("minecraft:overworld");
    w.string("minecraft:the_nether");
    w.varint(20); // max_players
    w.varint(10); // view_distance
    w.varint(10); // simulation_distance
    w.bool(false); // reduced_debug_info
    w.bool(true); // show_death_screen
    w.bool(false); // do_limited_crafting
    write_common_spawn_info_767(&mut w, 0, "minecraft:overworld");
    w.bool(false); // enforces_secure_chat
    w.data
}

fn encode_play_respawn_767_s2c() -> Vec<u8> {
    let mut w = Writer::new();
    write_common_spawn_info_767(&mut w, 1, "minecraft:the_nether");
    w.u8(0x01); // data_to_keep = KEEP_ATTRIBUTES
    w.data
}

fn encode_chunk_with_light_767_s2c(section_count: usize) -> Vec<u8> {
    let mut w = Writer::new();
    w.i32(0); // chunk_x
    w.i32(0); // chunk_z

    // 767 heightmaps NBT compound with MOTION_BLOCKING long array (37 longs for 16x16 @ 9 bits)
    let hm_nbt = NbtValue::Compound(BTreeMap::from_iter(vec![(
        "MOTION_BLOCKING".to_owned(),
        NbtValue::LongArray(vec![0i64; 37]),
    )]));
    wire::write_nbt_value(&mut w, &hm_nbt);

    // Chunk sections: section 0 uses single-valued modded block state (RAW_767_MODDED_BLOCK_ID),
    // remaining sections are uniform air (0).
    let mut sec = Writer::new();
    for s in 0..section_count {
        if s == 0 {
            sec.i16(4096); // non-empty block count
            // Block states: single-valued palette (bpe = 0) with modded 767 state ID
            sec.u8(0);
            sec.varint(RAW_767_MODDED_BLOCK_ID as i32);
            sec.varint(0); // 0 data longs
        } else {
            sec.i16(0); // empty air section
            sec.u8(0);
            sec.varint(0); // minecraft:air
            sec.varint(0);
        }
        // Biomes: single-valued palette (bpe = 0), biome 0 (minecraft:plains)
        sec.u8(0);
        sec.varint(0);
        sec.varint(0);
    }
    w.byte_array(&sec.data);

    // 1 block entity: minecraft:sign (767 canonical ID 7) with JSON text lines
    let sign_nbt = NbtValue::Compound(BTreeMap::from_iter(vec![(
        "front_text".to_owned(),
        NbtValue::Compound(BTreeMap::from_iter(vec![(
            "messages".to_owned(),
            NbtValue::List(vec![
                NbtValue::String(r#"{"text":"Line 1"}"#.to_owned()),
                NbtValue::String(r#"{"text":""}"#.to_owned()),
                NbtValue::String(r#"{"text":""}"#.to_owned()),
                NbtValue::String(r#"{"text":""}"#.to_owned()),
            ]),
        )])),
    )]));
    w.varint(1); // block_entity_count
    w.u8(0x12); // packed xz (x=1, z=2)
    w.i16(64); // y
    w.varint(7); // minecraft:sign in 767
    wire::write_nbt_value(&mut w, &sign_nbt);

    // Trailing light data (767 LongArray BitSets, all empty)
    w.varint(0); // sky_y_mask
    w.varint(0); // block_y_mask
    w.varint(0); // empty_sky_y_mask
    w.varint(0); // empty_block_y_mask
    w.varint(0); // sky_updates
    w.varint(0); // block_updates
    w.data
}

fn encode_block_entity_data_767_s2c() -> Vec<u8> {
    let mut w = Writer::new();
    // Packed block pos (x=1, y=64, z=2)
    let packed_pos: i64 = ((1i64 & 0x3FF_FFFF) << 38) | ((2i64 & 0x3FF_FFFF) << 12) | (64i64 & 0xFFF);
    w.i64(packed_pos);
    w.varint(7); // minecraft:sign in 767
    let sign_nbt = NbtValue::Compound(BTreeMap::from_iter(vec![(
        "front_text".to_owned(),
        NbtValue::Compound(BTreeMap::from_iter(vec![(
            "messages".to_owned(),
            NbtValue::List(vec![
                NbtValue::String(r#"{"text":"Updated"}"#.to_owned()),
                NbtValue::String(r#"{"text":""}"#.to_owned()),
                NbtValue::String(r#"{"text":""}"#.to_owned()),
                NbtValue::String(r#"{"text":""}"#.to_owned()),
            ]),
        )])),
    )]));
    wire::write_nbt_value(&mut w, &sign_nbt);
    w.data
}

fn encode_add_entity_767_s2c(entity_id: i32, uuid: u128, entity_type_767: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(entity_id);
    w.uuid(uuid);
    w.varint(entity_type_767);
    w.f64(1.5); // x
    w.f64(65.0); // y
    w.f64(2.5); // z
    w.i8(0); // pitch
    w.i8(0); // yaw
    w.i8(0); // head_yaw
    w.varint(0); // data
    w.i16(0); // vx
    w.i16(0); // vy
    w.i16(0); // vz
    w.data
}

fn encode_set_entity_data_zombie_767_s2c(entity_id: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(entity_id);
    // Index 0: BYTE (entity flags = 0x40 glowing)
    w.u8(0);
    w.varint(0); // BYTE
    w.u8(0x40);
    // Index 1: INT (air supply = 300)
    w.u8(1);
    w.varint(1); // INT
    w.varint(300);
    // Index 2: OPTIONAL_COMPONENT (custom name = present "Replay Mob")
    w.u8(2);
    w.varint(6); // OPTIONAL_COMPONENT
    w.bool(true);
    wire::write_nbt_text(&mut w, "Replay Mob");
    // Index 9: FLOAT (LivingEntity health = 20.0)
    w.u8(9);
    w.varint(3); // FLOAT
    w.f32(20.0);
    // Index 16: BOOLEAN (Zombie is_baby = true)
    w.u8(16);
    w.varint(8); // BOOLEAN
    w.bool(true);
    // Terminator
    w.u8(0xFF);
    w.data
}

fn encode_set_entity_data_modded_767_s2c(entity_id: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(entity_id);
    // Index 0: BYTE (valid base entity flag)
    w.u8(0);
    w.varint(0); // BYTE
    w.u8(0x00);
    // Index 22: mod-injected BOOLEAN slot (must be stripped by placeholder/schema sanitizer)
    w.u8(22);
    w.varint(8); // BOOLEAN
    w.bool(true);
    // Terminator
    w.u8(0xFF);
    w.data
}

fn encode_container_set_content_767_s2c() -> Vec<u8> {
    let mut w = Writer::new();
    w.u8(0); // container_id = 0 (player inventory, u8 in 767 -> VarInt in 777/779)
    w.varint(1); // state_id
    w.varint(3); // 3 slots
    // Slot 0: empty
    w.varint(0);
    // Slot 1: vanilla stone (item 1, count 16, 0 added, 0 removed)
    w.varint(16);
    w.varint(1);
    w.varint(0);
    w.varint(0);
    // Slot 2: modded item (RAW_767_MODDED_ITEM_ID = 5000, count 1, 0 added, 0 removed)
    w.varint(1);
    w.varint(RAW_767_MODDED_ITEM_ID);
    w.varint(0);
    w.varint(0);
    // Carried item: empty
    w.varint(0);
    w.data
}

fn encode_commands_767_s2c() -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(4); // 4 nodes: root(0), literal "test"(1), color arg(2), modded arg(3)
    // Node 0: root with child 1
    w.u8(0x00);
    w.varint(1);
    w.varint(1);
    // Node 1: literal "test" with children 2, 3
    w.u8(0x01);
    w.varint(2);
    w.varint(2);
    w.varint(3);
    w.string("test");
    // Node 2: argument "color" (767 parser 16 = minecraft:color -> remapped in 777/779)
    w.u8(0x02 | 0x04); // argument + executable
    w.varint(0);
    w.string("color");
    w.varint(16); // minecraft:color in 767
    // Node 3: argument "custom" (modded parser ID registered in frozen_registry -> downgraded)
    w.u8(0x02 | 0x04);
    w.varint(0);
    w.string("custom");
    w.varint(RAW_767_MODDED_CMD_ARG_ID);
    // Root index
    w.varint(0);
    w.data
}

/// Build a complete, deterministic, sanitized multi-phase framed capture covering:
/// Handshake -> Login (with compression) -> Configuration (`c:register`, `frozen_registry`,
/// `*:payloads` offer, `RegistryData`, `UpdateTags`, `FinishConfiguration`) -> Play
/// (`LOGIN`, `LEVEL_CHUNK_WITH_LIGHT`, `BLOCK_ENTITY_DATA`, `ADD_ENTITY`, `SET_ENTITY_DATA`,
/// `CONTAINER_SET_CONTENT`, `COMMANDS`, C2S Play) -> `RESPAWN` -> `START_CONFIGURATION`
/// -> in-flight C2S Play -> `CONFIGURATION_ACKNOWLEDGED` -> second Configuration + Play `LOGIN`.
pub fn sanitized_full_session_capture(target: ReplayTarget) -> Vec<CapturedFrame> {
    let tk = target.to_target_kind();
    let thr: i32 = 256;
    let mut frames = Vec::new();

    // Track sender-side compression as the fixture peer would apply it.
    let mut client_tx_comp: Option<i32> = None;
    let mut server_tx_comp: Option<i32> = None;

    fn push_c2s(
        frames: &mut Vec<CapturedFrame>,
        label: &'static str,
        id: i32,
        payload: &[u8],
        comp: Option<i32>,
    ) {
        frames.push(CapturedFrame {
            label,
            direction: CaptureDirection::ClientToServer,
            frame_bytes: frame_packet(id, payload, comp),
        });
    }
    fn push_s2c(
        frames: &mut Vec<CapturedFrame>,
        label: &'static str,
        id: i32,
        payload: &[u8],
        comp: Option<i32>,
    ) {
        frames.push(CapturedFrame {
            label,
            direction: CaptureDirection::ServerToClient,
            frame_bytes: frame_packet(id, payload, comp),
        });
    }

    // --- Phase 1: Handshake + Login ---
    push_c2s(
        &mut frames,
        "handshake_login",
        0x00,
        &encode_handshake_c2s(target.protocol_version()),
        client_tx_comp,
    );
    push_c2s(
        &mut frames,
        "login_start",
        login::c2s::HELLO,
        &encode_login_start_c2s(),
        client_tx_comp,
    );
    push_s2c(
        &mut frames,
        "login_compression",
        login::s2c::COMPRESSION,
        &encode_login_compression_s2c(thr),
        server_tx_comp,
    );
    // Upstream 767 server enables compression immediately after sending SetupCompression.
    server_tx_comp = Some(thr);
    // Sunrise 777 client also enables compression immediately; Horizon 779 waits until
    // LoginAcknowledged (which the client sends uncompressed before activating inbound compression).
    if !tk.is_horizon_779() {
        client_tx_comp = Some(thr);
    }
    push_s2c(
        &mut frames,
        "login_finished",
        login::s2c::LOGIN_FINISHED,
        &encode_login_finished_767_s2c(),
        server_tx_comp,
    );
    push_c2s(
        &mut frames,
        "login_acknowledged",
        login::c2s::LOGIN_ACKNOWLEDGED,
        &[],
        client_tx_comp,
    );
    // After LoginAcknowledged, Horizon 779 client activates compression too.
    client_tx_comp = Some(thr);

    // --- Phase 2: Configuration (NeoForge frozen_registry + RegistryData + UpdateTags) ---
    push_s2c(
        &mut frames,
        "config_c_register",
        configuration::s2c_767::CUSTOM_PAYLOAD,
        &encode_c_register_767_s2c(),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_frozen_blocks",
        configuration::s2c_767::CUSTOM_PAYLOAD,
        &encode_frozen_registry_767_s2c(
            "minecraft:block",
            &[
                (0, "minecraft:air"),
                (1, "minecraft:stone"),
                (RAW_767_MODDED_BLOCK_ID as i32, "examplemod:gearbox"),
            ],
        ),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_frozen_items",
        configuration::s2c_767::CUSTOM_PAYLOAD,
        &encode_frozen_registry_767_s2c(
            "minecraft:item",
            &[
                (0, "minecraft:air"),
                (1, "minecraft:stone"),
                (RAW_767_MODDED_ITEM_ID, "examplemod:wrench"),
            ],
        ),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_frozen_entities",
        configuration::s2c_767::CUSTOM_PAYLOAD,
        &encode_frozen_registry_767_s2c(
            "minecraft:entity_type",
            &[
                (121, "minecraft:zombie"),
                (RAW_767_MODDED_ENTITY_ID, "examplemod:automaton"),
            ],
        ),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_frozen_block_entities",
        configuration::s2c_767::CUSTOM_PAYLOAD,
        &encode_frozen_registry_767_s2c(
            "minecraft:block_entity_type",
            &[(0, "minecraft:furnace"), (7, "minecraft:sign")],
        ),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_frozen_cmd_args",
        configuration::s2c_767::CUSTOM_PAYLOAD,
        &encode_frozen_registry_767_s2c(
            "minecraft:command_argument_type",
            &[
                (16, "minecraft:color"),
                (RAW_767_MODDED_CMD_ARG_ID, "examplemod:custom_arg"),
            ],
        ),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_registry_dimension_type",
        configuration::s2c_767::REGISTRY_DATA,
        &encode_dimension_type_registry_data_767_s2c(),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_registry_biomes",
        configuration::s2c_767::REGISTRY_DATA,
        &encode_biome_registry_data_767_s2c(),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "config_update_tags",
        configuration::s2c_767::UPDATE_TAGS,
        &encode_update_tags_767_s2c(),
        server_tx_comp,
    );
    // Server sends FinishConfiguration before client Offer finishes (tests bridge hold/release).
    push_s2c(
        &mut frames,
        "config_finish_held",
        configuration::s2c_767::FINISH_CONFIGURATION,
        &[],
        server_tx_comp,
    );
    push_c2s(
        &mut frames,
        "config_client_payloads_offer",
        configuration::c2s::CUSTOM_PAYLOAD,
        &encode_custom_payload(tk.payloads_channel(), &encode_client_payloads_offer_body()),
        client_tx_comp,
    );
    push_c2s(
        &mut frames,
        "config_ack_finish",
        configuration::c2s::FINISH_CONFIGURATION,
        &[],
        client_tx_comp,
    );

    // --- Phase 3: Play (Join, Chunk+BlockEntity, Entities, Containers, Commands, C2S) ---
    push_s2c(
        &mut frames,
        "play_login",
        play::s2c_767::LOGIN,
        &encode_play_login_767_s2c(100),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_chunk_with_light",
        play::s2c_767::LEVEL_CHUNK_WITH_LIGHT,
        &encode_chunk_with_light_767_s2c(24),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_block_entity_data",
        play::s2c_767::BLOCK_ENTITY_DATA,
        &encode_block_entity_data_767_s2c(),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_add_entity_zombie",
        play::s2c_767::ADD_ENTITY,
        &encode_add_entity_767_s2c(201, 0x0000_0000_0000_4000_8000_0000_0000_0201, 121),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_set_entity_data_zombie",
        play::s2c_767::SET_ENTITY_DATA,
        &encode_set_entity_data_zombie_767_s2c(201),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_add_entity_modded",
        play::s2c_767::ADD_ENTITY,
        &encode_add_entity_767_s2c(
            202,
            0x0000_0000_0000_4000_8000_0000_0000_0202,
            RAW_767_MODDED_ENTITY_ID,
        ),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_set_entity_data_modded",
        play::s2c_767::SET_ENTITY_DATA,
        &encode_set_entity_data_modded_767_s2c(202),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_container_set_content",
        play::s2c_767::CONTAINER_SET_CONTENT,
        &encode_container_set_content_767_s2c(),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_commands",
        gameplay::ids_767::clientbound::COMMANDS,
        &encode_commands_767_s2c(),
        server_tx_comp,
    );
    // C2S Play: AcceptTeleportation (id = 0 in both 777 and 779)
    let mut tp_ack = Writer::new();
    tp_ack.varint(1);
    push_c2s(&mut frames, "play_c2s_accept_teleportation", 0, &tp_ack.data, client_tx_comp);

    // --- Phase 4: RESPAWN cycle (Overworld -> Nether) ---
    push_s2c(
        &mut frames,
        "play_respawn_nether",
        play::s2c_767::RESPAWN,
        &encode_play_respawn_767_s2c(),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_post_respawn_add_entity",
        play::s2c_767::ADD_ENTITY,
        &encode_add_entity_767_s2c(301, 0x0000_0000_0000_4000_8000_0000_0000_0301, 121),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "play_post_respawn_entity_data",
        play::s2c_767::SET_ENTITY_DATA,
        &encode_set_entity_data_zombie_767_s2c(301),
        server_tx_comp,
    );

    // --- Phase 5: START_CONFIGURATION -> Configuration -> Play reconfiguration cycle ---
    push_s2c(
        &mut frames,
        "play_start_configuration",
        play::s2c_767::START_CONFIGURATION,
        &[],
        server_tx_comp,
    );
    // In-flight C2S Play packet arriving before CONFIGURATION_ACKNOWLEDGED
    let mut tp_ack2 = Writer::new();
    tp_ack2.varint(2);
    push_c2s(
        &mut frames,
        "play_c2s_inflight_before_config_ack",
        0,
        &tp_ack2.data,
        client_tx_comp,
    );
    // C2S CONFIGURATION_ACKNOWLEDGED (777 id = 16; 779 id = 16 via v779_ids or c2s_777)
    let config_ack_c2s_id = play::c2s_777::CONFIGURATION_ACKNOWLEDGED;
    push_c2s(
        &mut frames,
        "play_c2s_configuration_acknowledged",
        config_ack_c2s_id,
        &[],
        client_tx_comp,
    );
    push_s2c(
        &mut frames,
        "reconfig_registry_dimension_type",
        configuration::s2c_767::REGISTRY_DATA,
        &encode_dimension_type_registry_data_767_s2c(),
        server_tx_comp,
    );
    push_s2c(
        &mut frames,
        "reconfig_finish_held",
        configuration::s2c_767::FINISH_CONFIGURATION,
        &[],
        server_tx_comp,
    );
    push_c2s(
        &mut frames,
        "reconfig_client_payloads_offer",
        configuration::c2s::CUSTOM_PAYLOAD,
        &encode_custom_payload(tk.payloads_channel(), &encode_client_payloads_offer_body()),
        client_tx_comp,
    );
    push_c2s(
        &mut frames,
        "reconfig_ack_finish",
        configuration::c2s::FINISH_CONFIGURATION,
        &[],
        client_tx_comp,
    );
    push_s2c(
        &mut frames,
        "reconfig_play_login",
        play::s2c_767::LOGIN,
        &encode_play_login_767_s2c(101),
        server_tx_comp,
    );

    frames
}

/// Extract the handshake protocol version from the first serverbound Handshake packet.
pub fn decode_serverbound_handshake_protocol(result: &ReplayResult) -> Result<i32, String> {
    let hs = result
        .serverbound
        .iter()
        .find(|p| p.phase == CapturePhase::Handshake && p.packet_id == 0x00)
        .ok_or_else(|| "missing serverbound Handshake packet".to_owned())?;
    let mut r = Reader::new(&hs.payload);
    r.varint()
        .map_err(|e| format!("failed to read Handshake protocol version: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_replay_invariants(target: ReplayTarget) {
        let frames = sanitized_full_session_capture(target);
        let reg = BridgeRegistry::new();
        let res = replay_capture(target, &frames, &reg)
            .unwrap_or_else(|e| panic!("replay failed for {target:?}: {e}"));

        assert_eq!(res.final_c2s_phase, CapturePhase::Play);
        assert_eq!(res.final_s2c_phase, CapturePhase::Play);
        assert_eq!(res.respawn_events, 1, "expected 1 Respawn lifecycle event");
        assert_eq!(
            res.start_configuration_events, 1,
            "expected 1 StartConfiguration lifecycle event"
        );
        assert_eq!(res.server_compression_in, Some(256));
        assert_eq!(res.server_compression_out, Some(256));
        assert_eq!(res.client_compression_in, Some(256));
        assert_eq!(res.client_compression_out, Some(256));

        // Verify Handshake forwarded to upstream NeoForge server uses protocol 767.
        assert_eq!(
            decode_serverbound_handshake_protocol(&res).unwrap(),
            crate::translate::PROTOCOL_NEOFORGE_767
        );

        // Verify all phases emitted clientbound packets.
        assert!(
            res.clientbound.iter().any(|p| p.phase == CapturePhase::Login),
            "expected clientbound Login packets"
        );
        assert!(
            res.clientbound
                .iter()
                .any(|p| p.phase == CapturePhase::Configuration),
            "expected clientbound Configuration packets"
        );
        assert!(
            res.clientbound.iter().any(|p| p.phase == CapturePhase::Play),
            "expected clientbound Play packets"
        );
    }

    #[test]
    fn sanitized_full_session_replays_cleanly_for_sunrise_777() {
        assert_replay_invariants(ReplayTarget::Sunrise777);
    }

    #[test]
    fn sanitized_full_session_replays_cleanly_for_horizon_779() {
        assert_replay_invariants(ReplayTarget::Horizon779);
    }

    #[test]
    fn capture_fixture_contains_no_unscrubbed_metadata() {
        for target in [ReplayTarget::Sunrise777, ReplayTarget::Horizon779] {
            let frames = sanitized_full_session_capture(target);
            for frame in &frames {
                let text = String::from_utf8_lossy(&frame.frame_bytes);
                assert!(!text.contains("mclo.gs"), "fixture must not contain log URLs");
                assert!(
                    !text.contains("192.168."),
                    "fixture must not contain private LAN IPs"
                );
            }
        }
    }
}
