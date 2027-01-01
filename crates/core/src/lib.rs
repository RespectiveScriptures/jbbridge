//! `jbbridge` — a Java-to-Bedrock status bridge.
//!
//! The crate lets a Minecraft Java Edition client see a Bedrock Edition
//! server in its server list. It answers the Java Server List Ping protocol
//! with live status data pulled from the Bedrock server over RakNet.
//!
//! The bridge is layered so each concern stays replaceable:
//!
//! * [`bedrock`] — RakNet unconnected ping/pong codec and Bedrock MOTD parsing.
//! * [`java`] — Java protocol frames, handshake and status response encoding.
//! * [`bridge`] — the glue: a [`bridge::BedrockStatusSource`] trait plus the
//!   RakNet-backed implementation with TTL caching.
//!
//! The Java server depends only on the [`bridge::BedrockStatusSource`] trait,
//! so a future full-connection proxy can replace the RakNet pinger without
//! touching the Java side.
//!
//! # Examples
//!
//! Parse a semicolon-style Bedrock MOTD and read the player counts:
//!
//! ```
//! use jbbridge_core::bedrock::motd::Motd;
//!
//! let payload = "MCPE;BEDWARS & NEW GAME!;2259;1.26.70;9743;50000;uuid;Second line;Survival";
//! let motd = Motd::parse(payload)?;
//! assert_eq!(motd.players_online, Some(9743));
//! assert_eq!(motd.players_max, Some(50000));
//! assert_eq!(motd.version, "1.26.70");
//! # Ok::<(), jbbridge_core::BridgeError>(())
//! ```

pub mod bedrock;
pub mod bridge;
pub mod error;
pub mod java;

pub use error::{BridgeError, JavaError, MotdError, RaknetError};
