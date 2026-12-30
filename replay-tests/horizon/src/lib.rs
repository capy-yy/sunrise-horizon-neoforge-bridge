//! End-to-end decode-verified replay tests feeding bridge `767 -> 779` output
//! directly into the pinned `horizon-protocol` decoders.

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use horizon_protocol::packets::{configuration, login, play};
    use mod_horizon_neoforge_bridge::replay::{
        CapturePhase, RAW_767_MODDED_ENTITY_ID, RAW_767_MODDED_ITEM_ID, ReplayTarget,
        decode_serverbound_handshake_protocol, expected_entity_data_serializer,
        player_entity_type_777, replay_capture_default, sanitized_full_session_capture,
    };

    #[test]
    fn full_session_replay_decodes_cleanly_in_horizon_779_protocol() {
        let frames = sanitized_full_session_capture(ReplayTarget::Horizon779);
        let result = replay_capture_default(ReplayTarget::Horizon779, &frames)
            .expect("767 -> 779 replay must succeed");

        assert_eq!(result.final_c2s_phase, CapturePhase::Play);
        assert_eq!(result.final_s2c_phase, CapturePhase::Play);
        assert_eq!(result.respawn_events, 1);
        assert_eq!(result.start_configuration_events, 1);
        assert_eq!(result.client_compression_in, Some(256));
        assert_eq!(result.client_compression_out, Some(256));
        assert_eq!(result.server_compression_in, Some(256));
        assert_eq!(result.server_compression_out, Some(256));
        assert_eq!(decode_serverbound_handshake_protocol(&result).unwrap(), 767);

        let mut login_decoded = 0usize;
        let mut config_decoded = 0usize;
        let mut play_decoded = 0usize;
        let mut seen_chunk = false;
        let mut seen_block_entity = false;
        let mut seen_container = false;
        let mut seen_commands = false;
        let mut seen_entity_data = 0usize;
        let mut seen_respawn = false;
        let mut seen_start_configuration = false;
        let mut seen_login_count = 0usize;
        let mut entity_types: HashMap<i32, i32> = HashMap::new();

        for pkt in &result.clientbound {
            match pkt.phase {
                CapturePhase::Login => {
                    let decoded = login::Clientbound::decode(pkt.packet_id, &pkt.payload)
                        .unwrap_or_else(|e| {
                            panic!(
                                "Horizon 779 Login decode failed at step '{}' (id={}, len={}): {e}",
                                pkt.step_label,
                                pkt.packet_id,
                                pkt.payload.len()
                            )
                        });
                    assert!(
                        !matches!(decoded, login::Clientbound::Unknown(..)),
                        "unexpected Unknown Login packet at step '{}' (id={})",
                        pkt.step_label,
                        pkt.packet_id
                    );
                    login_decoded += 1;
                }
                CapturePhase::Configuration => {
                    let decoded = configuration::Clientbound::decode(pkt.packet_id, &pkt.payload)
                        .unwrap_or_else(|e| {
                            panic!(
                                "Horizon 779 Configuration decode failed at step '{}' (id={}, len={}): {e}",
                                pkt.step_label,
                                pkt.packet_id,
                                pkt.payload.len()
                            )
                        });
                    assert!(
                        !matches!(decoded, configuration::Clientbound::Unknown(..)),
                        "unexpected Unknown Configuration packet at step '{}' (id={})",
                        pkt.step_label,
                        pkt.packet_id
                    );
                    config_decoded += 1;
                }
                CapturePhase::Play => {
                    let decoded = play::Clientbound::decode(pkt.packet_id, &pkt.payload)
                        .unwrap_or_else(|e| {
                            panic!(
                                "Horizon 779 Play decode failed at step '{}' (id={}, len={}): {e}",
                                pkt.step_label,
                                pkt.packet_id,
                                pkt.payload.len()
                            )
                        });
                    assert!(
                        !matches!(decoded, play::Clientbound::Unknown(..)),
                        "unexpected Unknown Play packet at step '{}' (id={})",
                        pkt.step_label,
                        pkt.packet_id
                    );
                    match &decoded {
                        play::Clientbound::Login(p) => {
                            seen_login_count += 1;
                            entity_types.clear();
                            entity_types.insert(p.player_id, player_entity_type_777());
                        }
                        play::Clientbound::Respawn(_) => {
                            seen_respawn = true;
                            entity_types.clear();
                        }
                        play::Clientbound::StartConfiguration(_) => {
                            seen_start_configuration = true;
                        }
                        play::Clientbound::LevelChunkWithLight(_) => {
                            seen_chunk = true;
                        }
                        play::Clientbound::BlockEntityData(_) => {
                            seen_block_entity = true;
                        }
                        play::Clientbound::AddEntity(p) => {
                            assert_ne!(
                                p.kind, RAW_767_MODDED_ENTITY_ID,
                                "leaked raw 767 modded entity type ID in AddEntity"
                            );
                            entity_types.insert(p.id, p.kind);
                        }
                        play::Clientbound::SetEntityData(p) => {
                            seen_entity_data += 1;
                            if let Some(&entity_kind) = entity_types.get(&p.id) {
                                for &(index, serializer_id, _) in &p.values {
                                    let expected = expected_entity_data_serializer(
                                        ReplayTarget::Horizon779,
                                        entity_kind,
                                        index,
                                    );
                                    assert_eq!(
                                        expected,
                                        Some(serializer_id),
                                        "SerializerMismatch at step '{}' for entity {} (kind {}): slot {} got serializer {}, expected {:?}",
                                        pkt.step_label,
                                        p.id,
                                        entity_kind,
                                        index,
                                        serializer_id,
                                        expected
                                    );
                                }
                            }
                        }
                        play::Clientbound::ContainerSetContent(p) => {
                            seen_container = true;
                            for stack in p.items.iter().flatten() {
                                assert_ne!(
                                    stack.item, RAW_767_MODDED_ITEM_ID,
                                    "leaked raw 767 modded item ID in ContainerSetContent"
                                );
                            }
                            if let Some(carried) = &p.carried {
                                assert_ne!(
                                    carried.item, RAW_767_MODDED_ITEM_ID,
                                    "leaked raw 767 modded carried item ID"
                                );
                            }
                        }
                        play::Clientbound::Commands(p) => {
                            seen_commands = true;
                            assert!(!p.nodes.is_empty(), "decoded Commands tree must be non-empty");
                        }
                        _ => {}
                    }
                    play_decoded += 1;
                }
                other => {
                    panic!(
                        "unexpected clientbound packet phase {other:?} at step '{}'",
                        pkt.step_label
                    );
                }
            }
        }

        assert!(login_decoded >= 2, "expected >= 2 decoded Login packets");
        assert!(config_decoded >= 4, "expected >= 4 decoded Configuration packets");
        assert!(play_decoded >= 10, "expected >= 10 decoded Play packets");
        assert_eq!(seen_login_count, 2, "expected initial + post-reconfig Login");
        assert!(seen_chunk, "expected decoded LevelChunkWithLight");
        assert!(seen_block_entity, "expected decoded BlockEntityData");
        assert!(seen_container, "expected decoded ContainerSetContent");
        assert!(seen_commands, "expected decoded Commands");
        assert!(seen_entity_data >= 2, "expected >= 2 decoded SetEntityData packets");
        assert!(seen_respawn, "expected decoded Respawn");
        assert!(seen_start_configuration, "expected decoded StartConfiguration");
    }
}
