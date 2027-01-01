//! Structured error types for every layer of the bridge.
//!
//! Each module owns its own error enum and [`BridgeError`] aggregates them
//! with stable, human-readable codes. Production code must never panic:
//! every failure path returns a typed error instead.

use thiserror::Error;

/// Top-level error type for the whole crate.
#[derive(Debug, Error)]
pub enum BridgeError {
    /// Failure inside the RakNet layer.
    #[error("raknet: {0}")]
    Raknet(#[from] RaknetError),
    /// Failure inside the Java protocol layer.
    #[error("java: {0}")]
    Java(#[from] JavaError),
    /// Failure while parsing a Bedrock MOTD payload.
    #[error("motd: {0}")]
    Motd(#[from] MotdError),
    /// Transport-level I/O failure.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    /// Invalid or missing configuration value.
    #[error("config: {0}")]
    Config(String),
}

/// Errors produced by the RakNet ping/pong codec and transport.
#[derive(Debug, Error)]
pub enum RaknetError {
    /// The pong datagram was shorter than the fixed header.
    #[error("pong too short: {0} bytes")]
    PongTooShort(usize),
    /// The datagram carried a packet id other than Unconnected Pong (0x1c).
    #[error("unexpected raknet packet id 0x{0:02x}")]
    UnexpectedPacketId(u8),
    /// The pong magic bytes did not match the RakNet magic constant.
    #[error("pong magic mismatch")]
    MagicMismatch,
    /// The MOTD payload inside the pong was not valid UTF-8.
    #[error("invalid utf8 in motd: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    /// No pong arrived before the deadline.
    #[error("timed out waiting for pong")]
    Timeout,
}

/// Errors produced while decoding a Bedrock MOTD payload.
#[derive(Debug, Error)]
pub enum MotdError {
    /// The payload was empty or whitespace only.
    #[error("empty motd payload")]
    Empty,
    /// The payload was neither semicolon style nor JSON style.
    #[error("unrecognized motd format")]
    Unrecognized,
    /// A numeric field could not be parsed.
    #[error("malformed numeric field {0}")]
    MalformedNumber(&'static str),
}

/// Errors produced by the Java protocol frame layer.
#[derive(Debug, Error)]
pub enum JavaError {
    /// A declared frame length exceeded the allowed maximum.
    #[error("frame length {0} exceeds maximum")]
    FrameTooLong(u32),
    /// A packet carried an id this bridge does not handle.
    #[error("unexpected java packet id 0x{0:02x}")]
    UnexpectedPacketId(u8),
    /// A varint was truncated or exceeded 5 bytes.
    #[error("invalid varint")]
    InvalidVarint,
    /// A frame declared fewer bytes than its body requires.
    #[error("frame body truncated")]
    Truncated,
    /// A string field contained invalid UTF-8.
    #[error("invalid utf8 in string field")]
    Utf8(#[from] std::str::Utf8Error),
}
