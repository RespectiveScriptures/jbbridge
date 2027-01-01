//! TCP status server: speaks the Java Server List Ping to any Java client.
//!
//! Each connection performs the status handshake, fetches live Bedrock data
//! through the injected [`BedrockStatusSource`](crate::bridge::
//! BedrockStatusSource) and answers with a Java status response JSON.

use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::bridge::BedrockStatusSource;
use crate::error::{BridgeError, JavaError};
use crate::java::frame::{encode_frame, read_varint, write_varint};
use crate::java::handshake::{encode_status_request, Handshake, NEXT_STATE_STATUS};
use crate::java::status::build_status_json;

/// Reads one length-prefixed frame from the stream into a fresh buffer.
async fn read_frame(stream: &mut TcpStream) -> Result<Vec<u8>, BridgeError> {
    let mut prefix = [0u8; 1];
    let mut len: u32 = 0;
    let mut shift = 0;
    loop {
        let n = stream.read(&mut prefix).await?;
        if n == 0 {
            return Err(JavaError::Truncated.into());
        }
        let byte = prefix[0];
        len |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift >= 32 {
            return Err(JavaError::InvalidVarint.into());
        }
    }
    let mut body = vec![0u8; len as usize];
    stream.read_exact(&mut body).await?;
    Ok(body)
}

/// Serves Java status pings until the listener is closed.
///
/// Returns only when the accept loop fails; individual connection errors are
/// logged and skipped so one bad client never stops the bridge.
pub async fn serve(listener: TcpListener, source: Arc<dyn BedrockStatusSource>) {
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(%err, "accept failed; stopping status server");
                return;
            }
        };
        let source = Arc::clone(&source);
        tokio::spawn(async move {
            if let Err(err) = handle_connection(stream, source).await {
                tracing::debug!(%peer, %err, "status connection failed");
            }
        });
    }
}

/// Handles one Java client connection end to end.
async fn handle_connection(
    mut stream: TcpStream,
    source: Arc<dyn BedrockStatusSource>,
) -> Result<(), BridgeError> {
    let handshake_body = read_frame(&mut stream).await?;
    let handshake = Handshake::decode(&handshake_body)?;
    if handshake.next_state != NEXT_STATE_STATUS {
        // Login attempts are outside the status bridge's scope.
        return Err(JavaError::UnexpectedPacketId(handshake.next_state as u8).into());
    }

    let request_body = read_frame(&mut stream).await?;
    if request_body.first().copied() != Some(encode_status_request()[0]) {
        return Err(JavaError::UnexpectedPacketId(
            request_body.first().copied().unwrap_or_default(),
        )
        .into());
    }

    let motd = source.fetch().await?;
    let json = build_status_json(&motd, handshake.protocol_version);
    let mut body = Vec::with_capacity(json.len() + 5);
    body.push(0x00);
    write_varint(&mut body, json.len() as u32);
    body.extend_from_slice(json.as_bytes());
    stream.write_all(&encode_frame(&body)).await?;
    stream.flush().await?;
    Ok(())
}

/// Queries a Java status endpoint, returning the raw response JSON string.
///
/// Used by integration tests and useful as a diagnostics probe.
///
/// # Errors
///
/// Propagates I/O, frame and handshake errors.
pub async fn query_status(addr: &str, client_protocol: u32) -> Result<String, BridgeError> {
    let mut stream = TcpStream::connect(addr).await?;
    let handshake = Handshake {
        protocol_version: client_protocol,
        server_address: addr.split(':').next().unwrap_or_default().to_string(),
        server_port: addr
            .rsplit(':')
            .next()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(25565),
        next_state: NEXT_STATE_STATUS,
    };
    stream
        .write_all(&encode_frame(&handshake.encode()?))
        .await?;
    stream
        .write_all(&encode_frame(&encode_status_request()))
        .await?;
    stream.flush().await?;

    let response_body = read_frame(&mut stream).await?;
    // Response packet: id 0x00 followed by a length-prefixed JSON string.
    let (packet_id, rest) = response_body
        .split_first()
        .ok_or(BridgeError::Java(JavaError::Truncated))?;
    if *packet_id != 0x00 {
        return Err(JavaError::UnexpectedPacketId(*packet_id).into());
    }
    let (json_len, prefix) = read_varint(rest)?;
    let json_start = prefix;
    if rest.len() < json_start + json_len as usize {
        return Err(JavaError::Truncated.into());
    }
    let json = std::str::from_utf8(&rest[json_start..json_start + json_len as usize])
        .map_err(JavaError::Utf8)?;
    Ok(json.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn serves_status_from_stub_source() {
        use crate::bedrock::motd::Motd;
        use std::future::Future;
        use std::pin::Pin;

        struct Fixed;
        impl BedrockStatusSource for Fixed {
            fn fetch(
                &self,
            ) -> Pin<Box<dyn Future<Output = Result<Motd, BridgeError>> + Send + '_>> {
                Box::pin(async {
                    Ok(Motd::parse("MCPE;Stub;2259;1.26.70;4;20")
                        .unwrap_or_else(|e| panic!("parse: {e}")))
                })
            }
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap_or_else(|e| panic!("bind: {e}"));
        let addr = listener
            .local_addr()
            .unwrap_or_else(|e| panic!("addr: {e}"));
        tokio::spawn(serve(listener, Arc::new(Fixed)));

        let json = query_status(&addr.to_string(), 772)
            .await
            .unwrap_or_else(|e| panic!("query: {e}"));
        let parsed: serde_json::Value =
            serde_json::from_str(&json).unwrap_or_else(|e| panic!("json: {e}"));
        assert_eq!(parsed["description"]["text"], "Stub");
        assert_eq!(parsed["version"]["protocol"], 2259);
    }
}
