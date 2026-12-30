//! `horizon-neoforge-bridge` — shared NeoForge `1.21.1` (`21.1.248`, protocol `767`) <->
//! Horizon `26.4.1` (protocol `779`) protocol bridge and extension API library mod.
//!
//! Downstream Horizon native mods declare `horizon_neoforge_bridge` under `[dependencies]`
//! in `horizon-mod.toml` and register channel handlers, content mappers, fallback probe
//! providers, server matchers, and session lifecycle hooks through [`api`].

pub mod api;
pub(crate) mod diag;
pub(crate) mod neoforge;
pub(crate) mod proxy;
pub(crate) mod remap;
#[cfg(any(test, feature = "replay-harness"))]
pub mod replay;
pub(crate) mod target;
pub(crate) mod translate;
pub(crate) mod vanilla_map;
pub(crate) mod vanilla_registries;
pub(crate) mod wire;

use mod_api::Hooks;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {}

/// Load runtime Horizon/Sunrise `registries.json` once if the env var is set.
pub(crate) fn maybe_load_env_registries() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        for var in [target::REGISTRIES_ENV_VAR, target::FALLBACK_REGISTRIES_ENV_VAR] {
            if let Ok(path) = std::env::var(var) {
                let trimmed = path.trim();
                if !trimmed.is_empty() {
                    if let Err(err) =
                        api::load_horizon_registries_json(std::path::Path::new(trimmed))
                    {
                        eprintln!("[nf-bridge] failed to load {var} ({trimmed}): {err}");
                    }
                    break;
                }
            }
        }
    });
}

/// Invoked by `src/mixins/join_server_address.rs` (`HEAD` on `horizon_client_lib::multiplayer::Screen::click`).
pub fn rewrite_join_address(address: &str) -> &str {
    maybe_load_env_registries();
    proxy::rewrite_join_address(address)
}
