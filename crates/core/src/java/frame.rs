//! VarInt and frame primitives of the Java protocol.
//!
//! A "frame" is the length-prefixed packet body used by every Java protocol
//! packet: a VarInt byte count followed by the packet id and payload. The
//! functions here are pure and operate on slices/vecs so they are directly
//! testable without sockets.

use crate::error::JavaError;

/// Maximum bytes a VarInt may occupy (32-bit values fit in 5 bytes).
pub const VARINT_MAX_BYTES: usize = 5;

/// Maximum accepted frame body size (1 MiB) — status payloads are far below.
pub const FRAME_MAX_LEN: u32 = 1024 * 1024;

/// Appends `value` to `out` as a protocol VarInt.
///
/// Layout: seven data bits per byte, high bit set on every byte except the
/// final one, least-significant bits first.
pub fn write_varint(out: &mut Vec<u8>, value: u32) {
    let mut v = value;
    loop {
        if v < 0x80 {
            out.push(v as u8);
            return;
        }
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
}

/// Reads a VarInt from the front of `buf`, returning `(value, bytes_read)`.
///
/// # Errors
///
/// Returns [`JavaError::InvalidVarint`] when the value exceeds five bytes or
/// the final byte truncates a continuation.
pub fn read_varint(buf: &[u8]) -> Result<(u32, usize), JavaError> {
    let mut value: u32 = 0;
    let mut shift = 0;
    for (i, byte) in buf.iter().take(VARINT_MAX_BYTES).enumerate() {
        value |= u32::from(*byte & 0x7f) << shift;
        if *byte & 0x80 == 0 {
            return Ok((value, i + 1));
        }
        shift += 7;
    }
    Err(JavaError::InvalidVarint)
}

/// Encodes a complete frame: VarInt length prefix followed by `body`.
pub fn encode_frame(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + body.len());
    write_varint(&mut out, body.len() as u32);
    out.extend_from_slice(body);
    out
}

/// Decodes a frame from `buf`, returning `(body, total_bytes_consumed)`.
///
/// The body borrows from `buf` (zero-copy).
///
/// # Errors
///
/// Returns [`JavaError::FrameTooLong`] when the declared length exceeds
/// [`FRAME_MAX_LEN`], [`JavaError::InvalidVarint`] for a bad prefix and
/// [`JavaError::Truncated`] when the buffer holds less than declared.
pub fn decode_frame(buf: &[u8]) -> Result<(&[u8], usize), JavaError> {
    let (len, prefix) = read_varint(buf)?;
    if len > FRAME_MAX_LEN {
        return Err(JavaError::FrameTooLong(len));
    }
    let body_start = prefix + len as usize;
    if buf.len() < body_start {
        return Err(JavaError::Truncated);
    }
    Ok((&buf[prefix..body_start], body_start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_single_byte_values() {
        let mut out = Vec::new();
        write_varint(&mut out, 0);
        assert_eq!(out, [0x00]);
        out.clear();
        write_varint(&mut out, 127);
        assert_eq!(out, [0x7f]);
    }

    #[test]
    fn varint_multi_byte_roundtrip() {
        for value in [128u32, 255, 16_383, 65_535, u32::MAX] {
            let mut out = Vec::new();
            write_varint(&mut out, value);
            assert!(out.len() <= VARINT_MAX_BYTES);
            let (decoded, consumed) = read_varint(&out).unwrap_or_else(|e| panic!("read: {e}"));
            assert_eq!(decoded, value);
            assert_eq!(consumed, out.len());
        }
    }

    #[test]
    fn varint_rejects_overlong_continuation() {
        let err = read_varint(&[0x80, 0x80, 0x80, 0x80, 0x80]).unwrap_err();
        assert!(matches!(err, JavaError::InvalidVarint));
    }

    #[test]
    fn varint_rejects_empty_buffer() {
        let err = read_varint(&[]).unwrap_err();
        assert!(matches!(err, JavaError::InvalidVarint));
    }

    #[test]
    fn frame_roundtrip() {
        let body = [0x00u8, 0x01, 0x02, 0x03];
        let frame = encode_frame(&body);
        assert_eq!(frame[0], body.len() as u8);
        let (decoded, consumed) = decode_frame(&frame).unwrap_or_else(|e| panic!("decode: {e}"));
        assert_eq!(decoded, &body);
        assert_eq!(consumed, frame.len());
    }

    #[test]
    fn frame_rejects_too_long_declaration() {
        let mut buf = Vec::new();
        write_varint(&mut buf, FRAME_MAX_LEN + 1);
        let err = decode_frame(&buf).unwrap_err();
        assert!(matches!(err, JavaError::FrameTooLong(_)));
    }

    #[test]
    fn frame_rejects_truncated_body() {
        let mut buf = Vec::new();
        write_varint(&mut buf, 10);
        buf.extend_from_slice(&[0, 1, 2]);
        let err = decode_frame(&buf).unwrap_err();
        assert!(matches!(err, JavaError::Truncated));
    }
}
