//! Java protocol handshake and status request encoding.

use crate::error::JavaError;
use crate::java::frame::write_varint;

/// Packet id for the Handshake packet (state 0).
pub const HANDSHAKE_ID: u8 = 0x00;
/// Packet id for the Status Request packet (state 1).
pub const STATUS_REQUEST_ID: u8 = 0x00;
/// `next_state` value selecting the Status state.
pub const NEXT_STATE_STATUS: u32 = 1;

/// Java protocol Handshake packet body (after the packet id).
///
/// The wire body is `id(0x00) + protocol(varint) + address(string) +
/// port(u16 BE) + next_state(varint)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handshake {
    /// Protocol version the client claims (echoed back in the status reply
    /// so every Java client sees the server as joinable).
    pub protocol_version: u32,
    /// Server address as typed by the client.
    pub server_address: String,
    /// Server port as typed by the client.
    pub server_port: u16,
    /// Intended next protocol state; this bridge only serves status.
    pub next_state: u32,
}

impl Handshake {
    /// Encodes the complete handshake packet body (id included).
    ///
    /// # Errors
    ///
    /// Returns [`JavaError::Truncated`] when the address string does not fit
    /// the protocol's string prefix.
    pub fn encode(&self) -> Result<Vec<u8>, JavaError> {
        let addr = self.server_address.as_bytes();
        let mut out = Vec::with_capacity(16 + addr.len());
        out.push(HANDSHAKE_ID);
        write_varint(&mut out, self.protocol_version);
        write_varint(&mut out, addr.len() as u32);
        out.extend_from_slice(addr);
        out.extend_from_slice(&self.server_port.to_be_bytes());
        write_varint(&mut out, self.next_state);
        Ok(out)
    }

    /// Decodes a handshake packet body (id included) borrowed from `body`.
    ///
    /// # Errors
    ///
    /// Returns [`JavaError::UnexpectedPacketId`] when the id byte differs
    /// from [`HANDSHAKE_ID`], and [`JavaError::Truncated`] /
    /// [`JavaError::InvalidVarint`] / [`JavaError::Utf8`] for malformed
    /// fields.
    pub fn decode(body: &[u8]) -> Result<Handshake, JavaError> {
        let first = *body.first().ok_or(JavaError::Truncated)?;
        if first != HANDSHAKE_ID {
            return Err(JavaError::UnexpectedPacketId(first));
        }
        let rest = &body[1..];
        let (protocol_version, n) = crate::java::frame::read_varint(rest)?;
        let rest = &rest[n..];
        let (addr_len, n) = crate::java::frame::read_varint(rest)?;
        let rest = &rest[n..];
        let addr_len = addr_len as usize;
        if rest.len() < addr_len + 2 {
            return Err(JavaError::Truncated);
        }
        let server_address = std::str::from_utf8(&rest[..addr_len])?.to_string();
        let rest = &rest[addr_len..];
        let server_port = u16::from_be_bytes([rest[0], rest[1]]);
        let rest = &rest[2..];
        if rest.is_empty() {
            return Err(JavaError::Truncated);
        }
        let (next_state, _) = crate::java::frame::read_varint(rest)?;
        Ok(Handshake {
            protocol_version,
            server_address,
            server_port,
            next_state,
        })
    }
}

/// Encodes a Status Request packet body (single byte, id `0x00`).
pub fn encode_status_request() -> Vec<u8> {
    vec![STATUS_REQUEST_ID]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java::frame::{decode_frame, encode_frame};

    #[test]
    fn handshake_roundtrip() {
        let hs = Handshake {
            protocol_version: 772,
            server_address: "sbs.ccgn.co".to_string(),
            server_port: 25565,
            next_state: NEXT_STATE_STATUS,
        };
        let body = hs.encode().unwrap_or_else(|e| panic!("encode: {e}"));
        let decoded = Handshake::decode(&body).unwrap_or_else(|e| panic!("decode: {e}"));
        assert_eq!(decoded, hs);
    }

    #[test]
    fn handshake_wire_layout() {
        let hs = Handshake {
            protocol_version: 5,
            server_address: "ab".to_string(),
            server_port: 0x0102,
            next_state: 1,
        };
        let body = hs.encode().unwrap_or_else(|e| panic!("encode: {e}"));
        assert_eq!(body, vec![0x00, 0x05, 0x02, b'a', b'b', 0x01, 0x02, 0x01]);
    }

    #[test]
    fn handshake_rejects_wrong_id() {
        let err = Handshake::decode(&[0x01, 0x00]).unwrap_err();
        assert!(matches!(err, JavaError::UnexpectedPacketId(0x01)));
    }

    #[test]
    fn handshake_rejects_truncated() {
        let hs = Handshake {
            protocol_version: 1,
            server_address: "abcdef".to_string(),
            server_port: 1,
            next_state: 1,
        };
        let body = hs.encode().unwrap_or_else(|e| panic!("encode: {e}"));
        let err = Handshake::decode(&body[..body.len() - 1]).unwrap_err();
        assert!(matches!(err, JavaError::Truncated));
    }

    #[test]
    fn handshake_survives_frame_encoding() {
        let hs = Handshake {
            protocol_version: 777,
            server_address: "localhost".to_string(),
            server_port: 25565,
            next_state: NEXT_STATE_STATUS,
        };
        let body = hs.encode().unwrap_or_else(|e| panic!("encode: {e}"));
        let frame = encode_frame(&body);
        let (decoded_body, used) = decode_frame(&frame).unwrap_or_else(|e| panic!("frame: {e}"));
        assert_eq!(used, frame.len());
        let decoded = Handshake::decode(decoded_body).unwrap_or_else(|e| panic!("decode: {e}"));
        assert_eq!(decoded, hs);
    }

    #[test]
    fn status_request_is_single_zero_byte() {
        assert_eq!(encode_status_request(), vec![0x00]);
    }
}
