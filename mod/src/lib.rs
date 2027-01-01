//! jbbridge — Horizon native mod shell.
//!
//! v0.1 scope: surface a Bedrock server's live MOTD inside Horizon's server
//! list. The protocol work lives in `jbbridge-core`; this crate only wires
//! it into the game through mod hooks and native mixins.
//!
//! Build notes (see README):
//! - Requires the pinned SDK in `.horizon/sdk/` (fetched by
//!   `cargo horizon-mod check`).
//! - The exact `Hooks` method names and mixin `target` paths are resolved
//!   against the game source in the local Horizon install
//!   (`versions/<build>/crates/`) when the SDK lands; placeholders below
//!   mark the intended seams.

// The horizon-mod-api crate only exists after `cargo horizon-mod check`
// fetches the SDK. Until then this crate is intentionally not compiled by
// the workspace. When wiring up for real:
//
//   1. Add `mod` to workspace members or build it standalone with the SDK.
//   2. Implement the ping-side mixin helper using
//      `jbbridge_core::bridge::ping_blocking` (synchronous, game-thread
//      friendly).
//   3. Declare `[[native.mixin]]` rows in horizon-mod.toml with targets
//      resolved from the local game source (crates/horizon-client/src/net.rs
//      is where horizon-crossversion hooks `net::ping` and
//      `Session::connect`).

/// Mod entry metadata used by the launcher's mod listing.
pub const MOD_ID: &str = "jbbridge";
pub const MOD_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_metadata_matches_manifest() {
        assert_eq!(MOD_ID, "jbbridge");
        assert!(!MOD_VERSION.is_empty());
    }

    #[test]
    fn core_ping_helper_rejects_silent_ports() {
        // Ensures the synchronous helper the mixins will call behaves on the
        // game thread without an async runtime.
        let result = jbbridge_core::bridge::ping_blocking(
            "127.0.0.1",
            1,
            std::time::Duration::from_millis(150),
        );
        assert!(result.is_err());
    }
}
