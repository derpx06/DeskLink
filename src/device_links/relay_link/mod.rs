//! Reaching a paired device through the DeskLink relay when no LAN link
//! exists: an end-to-end encrypted bootstrap link (signaling only).

pub mod client;
pub mod crypto;
pub mod handshake;
pub mod route;
pub mod transport;

#[cfg(test)]
mod lab;

/// The only control for everything off the LAN: the relay client and its
/// TURN. There is no setting or row that turns either on or off. On, the
/// relay (`relay_url` in config.json, else the built-in `DEFAULT_RELAY_URL`)
/// and its TURN credentials are simply used; off, neither runs and no surface
/// mentions them. 0.3 ships LAN-only, so it is `false` (Android:
/// `RELAY_ENABLED` in build.gradle.kts). The persisted `relay_enabled` and
/// `use_turn` are kept in config.json untouched and ignored. The relay code
/// still compiles and its tests still run (they start the client directly,
/// against a loopback relay).
pub const RELAY_ENABLED: bool = false;

/// [`RELAY_ENABLED`], or the network lab (`relay/lab/`): a test binary with
/// `DESKLINK_RELAY_LAB=1`. `cfg!(test)` is never true in an app, so no
/// variable can switch a released build on.
pub fn enabled() -> bool {
    RELAY_ENABLED || (cfg!(test) && std::env::var("DESKLINK_RELAY_LAB").as_deref() == Ok("1"))
}

#[cfg(test)]
mod release_guard_tests {
    /// The release workflow reads `RELAY_ENABLED` from this file with a grep
    /// (a missing relay URL only blocks a release when the relay is on): the
    /// declaration must stay in the shape that grep reads, or the guard would
    /// silently stop guarding.
    #[test]
    fn the_release_workflow_can_read_the_relay_flag() {
        let source = include_str!("mod.rs");
        assert!(source
            .lines()
            .any(|line| line.contains("const RELAY_ENABLED: bool = ")
                && (line.ends_with("true;") || line.ends_with("false;"))));
        let workflow = include_str!("../../../.github/workflows/release.yml");
        assert!(workflow.contains("const RELAY_ENABLED: bool = (true|false)"));
        // The update address reaches the build: without it a tagged release has
        // an inert update check even with real keys.
        assert!(workflow.contains("DESKLINK_UPDATE_URL: ${{ vars.DESKLINK_UPDATE_URL }}"));
        assert!(
            workflow.contains("DESKLINK_UPDATE_URL not set: the built-in update address is used")
        );
        assert!(include_str!("../../../flatpak/ci-manifest.py").contains("DESKLINK_UPDATE_URL"));
    }
}
