//! End-to-end integration tests: a stub Bedrock UDP server feeds the bridge,
//! and a real Java status client reads the answer back over TCP.

use std::time::Duration;

use jbbridge_core::bedrock::ping::{
    build_unconnected_ping, parse_unconnected_pong, PING_ID, PONG_ID, RAKNET_MAGIC,
};
use jbbridge_core::bridge::{BedrockStatusSource, RakNetStatusSource};
use jbbridge_core::java::server::{query_status, serve};
use tokio::net::{TcpListener, UdpSocket};

/// MOTD the stub server answers with; mirrors a real Bedrock pong payload.
const STUB_MOTD: &str =
    "MCPE;BEDWARS & NEW GAME!;2259;1.26.70;9743;50000;stub-uuid;Second line;Survival";

/// Spawns a stub Bedrock server that answers unconnected pings.
async fn spawn_stub_bedrock() -> std::net::SocketAddr {
    let socket = UdpSocket::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|e| panic!("bind udp: {e}"));
    let addr = socket
        .local_addr()
        .unwrap_or_else(|e| panic!("local_addr: {e}"));
    tokio::spawn(async move {
        let mut buf = vec![0u8; 512];
        loop {
            let (n, peer) = match socket.recv_from(&mut buf).await {
                Ok(v) => v,
                Err(_) => return,
            };
            if n < 33 || buf[0] != PING_ID {
                continue;
            }
            let mut pong = Vec::new();
            pong.push(PONG_ID);
            pong.extend_from_slice(&0u64.to_be_bytes());
            pong.extend_from_slice(&42u64.to_be_bytes());
            pong.extend_from_slice(&RAKNET_MAGIC);
            pong.extend_from_slice(&(STUB_MOTD.len() as u16).to_be_bytes());
            pong.extend_from_slice(STUB_MOTD.as_bytes());
            let _ = socket.send_to(&pong, peer).await;
        }
    });
    addr
}

#[tokio::test]
async fn raknet_source_decodes_stub_pong() {
    let bedrock_addr = spawn_stub_bedrock().await;
    let source = RakNetStatusSource::new(bedrock_addr.ip().to_string(), bedrock_addr.port())
        .with_timeout(Duration::from_secs(2));
    let motd = source
        .fetch()
        .await
        .unwrap_or_else(|e| panic!("fetch: {e}"));
    assert_eq!(motd.name, "BEDWARS & NEW GAME!");
    assert_eq!(motd.players_online, Some(9743));
    assert_eq!(motd.players_max, Some(50000));
}

#[tokio::test]
async fn java_client_sees_bedrock_motd_end_to_end() {
    let bedrock_addr = spawn_stub_bedrock().await;
    let source = std::sync::Arc::new(
        RakNetStatusSource::new(bedrock_addr.ip().to_string(), bedrock_addr.port())
            .with_timeout(Duration::from_secs(2)),
    );
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|e| panic!("bind tcp: {e}"));
    let java_addr = listener
        .local_addr()
        .unwrap_or_else(|e| panic!("addr: {e}"));
    tokio::spawn(serve(listener, source));

    let json = query_status(&java_addr.to_string(), 772)
        .await
        .unwrap_or_else(|e| panic!("query_status: {e}"));
    let parsed: serde_json::Value =
        serde_json::from_str(&json).unwrap_or_else(|e| panic!("json: {e}"));
    assert_eq!(
        parsed["description"]["text"],
        "BEDWARS & NEW GAME!\nSecond line"
    );
    assert_eq!(parsed["players"]["online"], 9743);
    assert_eq!(parsed["players"]["max"], 50000);
    assert_eq!(parsed["version"]["protocol"], 2259);
}

#[tokio::test]
async fn silent_bedrock_times_out_cleanly() {
    // Bind a UDP socket, then drop it so the port stays silent.
    let socket = UdpSocket::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|e| panic!("bind: {e}"));
    let addr = socket.local_addr().unwrap_or_else(|e| panic!("addr: {e}"));
    drop(socket);

    let source = RakNetStatusSource::new(addr.ip().to_string(), addr.port())
        .with_timeout(Duration::from_millis(200));
    let err = source.fetch().await.unwrap_err();
    // Windows turns ICMP port-unreachable into ConnectionReset; accept both
    // the RakNet timeout and I/O-level failures.
    assert!(matches!(
        err,
        jbbridge_core::BridgeError::Raknet(_) | jbbridge_core::BridgeError::Io(_)
    ));
}

#[test]
fn stub_motd_is_a_valid_pong_payload() {
    // Guards the stub against drift: the recorded MOTD must round-trip
    // through the real codec used in production.
    let mut pong = Vec::new();
    pong.push(PONG_ID);
    pong.extend_from_slice(&0u64.to_be_bytes());
    pong.extend_from_slice(&1u64.to_be_bytes());
    pong.extend_from_slice(&RAKNET_MAGIC);
    pong.extend_from_slice(&(STUB_MOTD.len() as u16).to_be_bytes());
    pong.extend_from_slice(STUB_MOTD.as_bytes());
    let parsed = parse_unconnected_pong(&pong).unwrap_or_else(|e| panic!("parse: {e}"));
    assert_eq!(parsed.motd, STUB_MOTD);
    assert!(build_unconnected_ping(0, 0).starts_with(&[PING_ID]));
}
