//! Login state (`767 <-> 777`) packet translation.
//!
//! Wire difference:
//! - NeoForge 767 `LoginFinished` (id 2): `GameProfile` + `strict_error_handling: bool` (1 byte).
//! - Sunrise 777 `LoginFinished` (id 2): `GameProfile` + `session: u128` (16 bytes).

use crate::api::SessionInfo;
use crate::target::TargetKind;
use crate::translate::{CompressionUpdate, ProtocolState, TranslationActions};
use crate::wire::{Reader, WireResult, Writer};

/// `ClientboundLoginFinishedPacket` / `ApplyOptions` bit enabling compression on Horizon 779.
pub const OPTION_COMPRESSION: u8 = 2;

/// Clientbound Login packet IDs (identical in 767 and 777/779).
pub mod s2c {
    pub const DISCONNECT: i32 = 0;
    pub const HELLO: i32 = 1;
    pub const LOGIN_FINISHED: i32 = 2;
    pub const COMPRESSION: i32 = 3;
    pub const CUSTOM_QUERY: i32 = 4;
    pub const COOKIE_REQUEST: i32 = 5;
}

/// Serverbound Login packet IDs (identical in 767 and 777/779).
#[allow(dead_code)]
pub mod c2s {
    pub const HELLO: i32 = 0;
    pub const KEY: i32 = 1;
    pub const CUSTOM_QUERY_ANSWER: i32 = 2;
    pub const LOGIN_ACKNOWLEDGED: i32 = 3;
    pub const COOKIE_RESPONSE: i32 = 4;
}

/// Translate C->S Login packets (`777 -> 767`) while capturing player identity for [`SessionInfo`].
#[cfg(test)]
pub fn translate_c2s(
    packet_id: i32,
    payload: &[u8],
    session: &mut SessionInfo,
) -> WireResult<TranslationActions> {
    let mut pending = None;
    translate_c2s_for_target(
        packet_id,
        payload,
        session,
        TargetKind::Sunrise777,
        &mut pending,
    )
}

/// Translate C->S Login packets (`777`/`779` -> `767`) with split compression for Horizon 779.
pub fn translate_c2s_for_target(
    packet_id: i32,
    payload: &[u8],
    session: &mut SessionInfo,
    target: TargetKind,
    pending_client_compression: &mut Option<i32>,
) -> WireResult<TranslationActions> {
    match packet_id {
        c2s::HELLO => {
            let mut r = Reader::new(payload);
            if let Ok(name) = r.string(16) {
                session.player_name = name;
            }
            if let Ok(uuid) = r.uuid() {
                session.player_uuid = uuid.to_be_bytes();
            }
            Ok(TranslationActions::forward_one(
                c2s::HELLO,
                payload.to_vec(),
            ))
        }
        c2s::LOGIN_ACKNOWLEDGED => {
            let set_compression = if target.is_horizon_779() {
                pending_client_compression
                    .take()
                    .map(|thr| CompressionUpdate::ClientInbound(Some(thr)))
            } else {
                None
            };
            Ok(TranslationActions {
                forward: vec![(c2s::LOGIN_ACKNOWLEDGED, payload.to_vec())],
                set_compression,
                next_state: Some(ProtocolState::Configuration),
                ..TranslationActions::default()
            })
        }
        _ => Ok(TranslationActions::forward_one(packet_id, payload.to_vec())),
    }
}

/// Translate S->C Login packets (`767 -> 777`).
#[cfg(test)]
pub fn translate_s2c(
    packet_id: i32,
    payload: &[u8],
    session: &mut SessionInfo,
) -> WireResult<TranslationActions> {
    let mut pending = None;
    translate_s2c_for_target(
        packet_id,
        payload,
        session,
        TargetKind::Sunrise777,
        &mut pending,
    )
}

/// Translate S->C Login packets (`767` -> `777`/`779`) with split compression for Horizon 779.
pub fn translate_s2c_for_target(
    packet_id: i32,
    payload: &[u8],
    session: &mut SessionInfo,
    target: TargetKind,
    pending_client_compression: &mut Option<i32>,
) -> WireResult<TranslationActions> {
    match packet_id {
        s2c::COMPRESSION => {
            let mut r = Reader::new(payload);
            let threshold = r.varint()?;
            let setting = (threshold >= 0).then_some(threshold);
            let set_compression = if target.is_horizon_779() {
                *pending_client_compression = setting;
                Some(CompressionUpdate::ServerOnly(setting))
            } else {
                Some(CompressionUpdate::Both(setting))
            };
            Ok(TranslationActions {
                forward: vec![(s2c::COMPRESSION, payload.to_vec())],
                set_compression,
                ..TranslationActions::default()
            })
        }
        s2c::LOGIN_FINISHED => {
            let (translated, name, uuid) =
                translate_login_finished_767_for_target(payload, target, *pending_client_compression)?;
            session.player_name = name;
            session.player_uuid = uuid.to_be_bytes();
            let set_compression = if target.is_horizon_779() {
                (*pending_client_compression)
                    .map(|thr| CompressionUpdate::ClientOutbound(Some(thr)))
            } else {
                None
            };
            Ok(TranslationActions {
                forward: vec![(s2c::LOGIN_FINISHED, translated)],
                set_compression,
                ..TranslationActions::default()
            })
        }
        s2c::CUSTOM_QUERY => {
            // Answer any login plugin query with `understood = false` so login proceeds cleanly.
            let mut r = Reader::new(payload);
            let transaction = r.varint()?;
            let mut reply = Writer::new();
            reply.varint(transaction);
            reply.bool(false);
            Ok(TranslationActions {
                reply_to_sender: vec![(c2s::CUSTOM_QUERY_ANSWER, reply.data)],
                ..TranslationActions::default()
            })
        }
        s2c::DISCONNECT | s2c::HELLO | s2c::COOKIE_REQUEST => {
            Ok(TranslationActions::forward_one(packet_id, payload.to_vec()))
        }
        _ => Ok(TranslationActions::forward_one(packet_id, payload.to_vec())),
    }
}

/// Convert NeoForge 767 `LoginFinished` (`GameProfile + strict_error_handling: bool`)
/// into Sunrise 777 `LoginFinished` (`GameProfile + session: u128`).
#[cfg(test)]
pub fn translate_login_finished_767_to_777(payload: &[u8]) -> WireResult<(Vec<u8>, String, u128)> {
    translate_login_finished_767_for_target(payload, TargetKind::Sunrise777, None)
}

/// Convert NeoForge 767 `LoginFinished` into Sunrise `777` or Horizon `779` (`+ options: u8`).
pub fn translate_login_finished_767_for_target(
    payload: &[u8],
    target: TargetKind,
    pending_compression: Option<i32>,
) -> WireResult<(Vec<u8>, String, u128)> {
    let mut r = Reader::new(payload);
    let uuid = r.uuid()?;
    let name = r.string(16)?;
    let prop_count = r.count(1024)?;

    let mut w = Writer::with_capacity(payload.len() + 17);
    w.uuid(uuid);
    w.string(&name);
    w.varint(prop_count as i32);
    for _ in 0..prop_count {
        let prop_name = r.string(64)?;
        let prop_value = r.string(32767)?;
        let has_sig = r.bool()?;
        w.string(&prop_name);
        w.string(&prop_value);
        w.bool(has_sig);
        if has_sig {
            let sig = r.string(1024)?;
            w.string(&sig);
        }
    }

    // NeoForge 1.21.1 (767) appends `strict_error_handling: bool` (1 byte).
    if r.remaining() >= 1 {
        let _strict_error_handling = r.bool()?;
    }

    // Sunrise 26.3 (777) and Horizon 26.4.1 (779) expect `session: u128` (16 bytes).
    w.uuid(0u128);
    if target.is_horizon_779() {
        let options = if pending_compression.is_some() {
            OPTION_COMPRESSION
        } else {
            0
        };
        w.u8(options);
    }
    Ok((w.data, name, uuid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_login_finished_bool_to_u128_session_and_populates_session_info() {
        let mut w = Writer::new();
        let uuid: u128 = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210;
        w.uuid(uuid);
        w.string("Capy");
        w.varint(1);
        w.string("textures");
        w.string("e30=");
        w.bool(false);
        w.bool(true); // 767 strict_error_handling

        let mut session = SessionInfo::new("127.0.0.1:25565", "", [0u8; 16]);
        let actions = translate_s2c(s2c::LOGIN_FINISHED, &w.data, &mut session).unwrap();
        assert_eq!(actions.forward.len(), 1);
        assert_eq!(actions.forward[0].0, s2c::LOGIN_FINISHED);
        assert_eq!(session.player_name, "Capy");
        assert_eq!(session.player_uuid, uuid.to_be_bytes());

        let mut r = Reader::new(&actions.forward[0].1);
        assert_eq!(r.uuid().unwrap(), uuid);
        assert_eq!(r.string(16).unwrap(), "Capy");
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.string(64).unwrap(), "textures");
        assert_eq!(r.string(32767).unwrap(), "e30=");
        assert!(!r.bool().unwrap());
        assert_eq!(r.uuid().unwrap(), 0u128);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn tracks_compression_threshold_and_login_ack() {
        let mut w = Writer::new();
        w.varint(256);
        let mut session = SessionInfo::new("127.0.0.1:25565", "", [0u8; 16]);
        let actions = translate_s2c(s2c::COMPRESSION, &w.data, &mut session).unwrap();
        assert_eq!(
            actions.set_compression,
            Some(CompressionUpdate::Both(Some(256)))
        );

        let ack = translate_c2s(c2s::LOGIN_ACKNOWLEDGED, &[], &mut session).unwrap();
        assert_eq!(ack.next_state, Some(ProtocolState::Configuration));
    }

    #[test]
    fn horizon_779_splits_compression_across_login_finished_and_ack() {
        let mut session = SessionInfo::new("127.0.0.1:25565", "", [0u8; 16]);
        let mut pending = None;

        let mut comp = Writer::new();
        comp.varint(256);
        let c_act = translate_s2c_for_target(
            s2c::COMPRESSION,
            &comp.data,
            &mut session,
            TargetKind::Horizon779,
            &mut pending,
        )
        .unwrap();
        assert_eq!(pending, Some(256));
        assert_eq!(
            c_act.set_compression,
            Some(CompressionUpdate::ServerOnly(Some(256)))
        );

        let mut lf = Writer::new();
        lf.uuid(0xAABB);
        lf.string("HorizonUser");
        lf.varint(0);
        lf.bool(true);
        let lf_act = translate_s2c_for_target(
            s2c::LOGIN_FINISHED,
            &lf.data,
            &mut session,
            TargetKind::Horizon779,
            &mut pending,
        )
        .unwrap();
        assert_eq!(
            lf_act.set_compression,
            Some(CompressionUpdate::ClientOutbound(Some(256)))
        );
        let mut r = Reader::new(&lf_act.forward[0].1);
        assert_eq!(r.uuid().unwrap(), 0xAABB);
        assert_eq!(r.string(16).unwrap(), "HorizonUser");
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.uuid().unwrap(), 0u128);
        assert_eq!(r.u8().unwrap(), OPTION_COMPRESSION);
        assert_eq!(r.remaining(), 0);

        let ack_act = translate_c2s_for_target(
            c2s::LOGIN_ACKNOWLEDGED,
            &[],
            &mut session,
            TargetKind::Horizon779,
            &mut pending,
        )
        .unwrap();
        assert_eq!(pending, None);
        assert_eq!(
            ack_act.set_compression,
            Some(CompressionUpdate::ClientInbound(Some(256)))
        );
        assert_eq!(ack_act.next_state, Some(ProtocolState::Configuration));
    }
}
