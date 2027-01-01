//! RakNet unconnected ping/pong codec.
//!
//! Only the stateless discovery subset of RakNet is implemented here: the
//! datagrams a client broadcasts to learn that a server exists. Session
//! establishment (connected ping, reliability layers, splitting) is out of
//! scope for the status bridge.

use crate::error::RaknetError;

/// RakNet magic constant shared by unconnected ping and pong datagrams.
pub const RAKNET_MAGIC: [u8; 16] = [
    0x00, 0xff, 0xff, 0x00, 0xfe, 0xfe, 0xfe, 0xfe, 0xfd, 0xfd, 0xfd, 0xfd, 0x12, 0x34, 0x56, 0x78,
];

/// Packet id for Unconnected Ping.
pub const PING_ID: u8 = 0x01;
/// Packet id for Unconnected Pong.
pub const PONG_ID: u8 = 0x1c;

/// Minimum byte length of a well-formed Unconnected Pong datagram:
/// id (1) + time (8) + server guid (8) + magic (16) + motd length (2).
pub const PONG_MIN_LEN: usize = 35;

/// Builds an Unconnected Ping datagram.
///
/// The datagram layout is `id(1) + time(8 BE) + magic(16) + client guid(8 BE)`.
///
/// # Examples
///
/// ```
/// use jbbridge_core::bedrock::ping::{build_unconnected_ping, PING_ID};
///
/// let packet = build_unconnected_ping(1_234, 42);
/// assert_eq!(packet[0], PING_ID);
/// assert_eq!(packet.len(), 33);
/// ```
pub fn build_unconnected_ping(time_ms: u64, client_guid: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(33);
    out.push(PING_ID);
    out.extend_from_slice(&time_ms.to_be_bytes());
    out.extend_from_slice(&RAKNET_MAGIC);
    out.extend_from_slice(&client_guid.to_be_bytes());
    out
}

/// Parsed fields of an Unconnected Pong datagram.
///
/// The MOTD string borrows from the input buffer (zero-copy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pong<'a> {
    /// Timestamp echoed back by the server, used for latency estimation.
    pub time_ms: u64,
    /// Server GUID.
    pub server_guid: u64,
    /// Raw MOTD payload (semicolon style or JSON style).
    pub motd: &'a str,
}

/// Parses an Unconnected Pong datagram borrowed from `buf`.
///
/// # Errors
///
/// Returns [`RaknetError::PongTooShort`] when the datagram is shorter than
/// the fixed header, [`RaknetError::UnexpectedPacketId`] when the id byte is
/// not `0x1c`, and [`RaknetError::MagicMismatch`] when the magic bytes differ.
pub fn parse_unconnected_pong(buf: &[u8]) -> Result<Pong<'_>, RaknetError> {
    if buf.len() < PONG_MIN_LEN {
        return Err(RaknetError::PongTooShort(buf.len()));
    }
    if buf[0] != PONG_ID {
        return Err(RaknetError::UnexpectedPacketId(buf[0]));
    }
    if buf[17..33] != RAKNET_MAGIC {
        return Err(RaknetError::MagicMismatch);
    }
    let time_ms = u64::from_be_bytes(buf[1..9].try_into().map_err(|_| {
        // Cannot happen: the slice is always 8 bytes long, but a panic-free
        // conversion keeps the contract explicit.
        RaknetError::PongTooShort(buf.len())
    })?);
    let server_guid = u64::from_be_bytes(
        buf[9..17]
            .try_into()
            .map_err(|_| RaknetError::PongTooShort(buf.len()))?,
    );
    let motd_len = u16::from_be_bytes(
        buf[33..35]
            .try_into()
            .map_err(|_| RaknetError::PongTooShort(buf.len()))?,
    ) as usize;
    let motd_end = 35 + motd_len;
    if buf.len() < motd_end {
        return Err(RaknetError::PongTooShort(buf.len()));
    }
    let motd = std::str::from_utf8(&buf[35..motd_end])?;
    Ok(Pong {
        time_ms,
        server_guid,
        motd,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_layout_matches_spec() {
        let packet = build_unconnected_ping(0x0102_0304_0506_0708, 0xA1A2);
        assert_eq!(packet.len(), 33);
        assert_eq!(packet[0], PING_ID);
        assert_eq!(
            &packet[1..9],
            &[0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08]
        );
        assert_eq!(&packet[9..25], &RAKNET_MAGIC);
        assert_eq!(&packet[25..33], &[0, 0, 0, 0, 0, 0, 0xA1, 0xA2]);
    }

    #[test]
    fn pong_roundtrip_zero_copy() {
        let mut packet = Vec::new();
        packet.push(PONG_ID);
        packet.extend_from_slice(&77u64.to_be_bytes());
        packet.extend_from_slice(&99u64.to_be_bytes());
        packet.extend_from_slice(&RAKNET_MAGIC);
        let motd = "MCPE;Hi;2259;1.26.70;1;20";
        packet.extend_from_slice(&(motd.len() as u16).to_be_bytes());
        packet.extend_from_slice(motd.as_bytes());

        let pong = parse_unconnected_pong(&packet).unwrap_or_else(|e| panic!("parse failed: {e}"));
        assert_eq!(pong.time_ms, 77);
        assert_eq!(pong.server_guid, 99);
        assert_eq!(pong.motd, motd);
    }

    #[test]
    fn pong_rejects_short_datagram() {
        let err = parse_unconnected_pong(&[0x1c, 0x00]).unwrap_err();
        assert!(matches!(err, RaknetError::PongTooShort(2)));
    }

    #[test]
    fn pong_rejects_wrong_packet_id() {
        let mut packet = vec![0x00u8; PONG_MIN_LEN + 4];
        packet[0] = 0x02;
        let err = parse_unconnected_pong(&packet).unwrap_err();
        assert!(matches!(err, RaknetError::UnexpectedPacketId(0x02)));
    }

    #[test]
    fn pong_rejects_bad_magic() {
        let mut packet = vec![0x1c; PONG_MIN_LEN + 4];
        packet[17] = 0xAA;
        let err = parse_unconnected_pong(&packet).unwrap_err();
        assert!(matches!(err, RaknetError::MagicMismatch));
    }

    #[test]
    fn pong_rejects_truncated_motd() {
        let mut packet = Vec::new();
        packet.push(PONG_ID);
        packet.extend_from_slice(&0u64.to_be_bytes());
        packet.extend_from_slice(&0u64.to_be_bytes());
        packet.extend_from_slice(&RAKNET_MAGIC);
        packet.extend_from_slice(&100u16.to_be_bytes());
        packet.extend_from_slice(b"short");
        let err = parse_unconnected_pong(&packet).unwrap_err();
        assert!(matches!(err, RaknetError::PongTooShort(_)));
    }
}
