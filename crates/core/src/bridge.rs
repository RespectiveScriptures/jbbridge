//! The bridge glue: status source abstraction and the RakNet-backed source.
//!
//! [`BedrockStatusSource`] is the seam between the two protocol worlds: the
//! Java status server depends only on this trait, so the RakNet pinger can
//! later be replaced by a full Bedrock session implementation without
//! touching the Java side.

use std::future::Future;
use std::net::UdpSocket;
use std::pin::Pin;
use std::time::{Duration, Instant};

use tokio::net::UdpSocket as AsyncUdpSocket;
use tokio::sync::RwLock as AsyncRwLock;

use crate::bedrock::motd::Motd;
use crate::bedrock::ping::{build_unconnected_ping, parse_unconnected_pong};
use crate::error::BridgeError;

/// Anything that can produce a live Bedrock status snapshot.
pub trait BedrockStatusSource: Send + Sync {
    /// Fetches the current status. Implementations may cache.
    fn fetch(&self) -> Pin<Box<dyn Future<Output = Result<Motd, BridgeError>> + Send + '_>>;
}

/// Sends one RakNet Unconnected Ping and returns the decoded MOTD payload.
///
/// Blocking (thread-friendly) variant used by native-mod helpers that run on
/// the game thread, where an async runtime is unavailable.
///
/// # Errors
///
/// Propagates I/O errors, [`BridgeError::Raknet`] codec failures and
/// [`BridgeError::Raknet`] timeout when no pong arrives in `timeout`.
pub fn ping_blocking(host: &str, port: u16, timeout: Duration) -> Result<Motd, BridgeError> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect((host, port))?;
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;

    let ping = build_unconnected_ping(now_ms(), client_guid());
    socket.send(&ping)?;

    let mut buf = vec![0u8; 2048];
    let read = socket.recv(&mut buf)?;
    buf.truncate(read);
    let pong = parse_unconnected_pong(&buf)?;
    Motd::parse(pong.motd).map_err(BridgeError::from)
}

/// RakNet-backed [`BedrockStatusSource`] with a TTL cache.
///
/// The Java server list pings frequently; caching keeps the UDP traffic at
/// one datagram pair per TTL window instead of per list refresh.
pub struct RakNetStatusSource {
    host: String,
    port: u16,
    timeout: Duration,
    ttl: Duration,
    client_guid: u64,
    cache: AsyncRwLock<Option<Cached>>,
}

struct Cached {
    fetched_at: Instant,
    motd: Motd,
}

impl RakNetStatusSource {
    /// Creates a source for `host:port` with sane defaults
    /// (3 s timeout, 10 s TTL).
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            timeout: Duration::from_secs(3),
            ttl: Duration::from_secs(10),
            client_guid: client_guid(),
            cache: AsyncRwLock::new(None),
        }
    }

    /// Overrides the per-ping timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Overrides the cache TTL.
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        self.ttl = ttl;
        self
    }

    /// Drops any cached status so the next fetch performs a live ping.
    pub async fn invalidate(&self) {
        *self.cache.write().await = None;
    }

    async fn ping(&self) -> Result<Motd, BridgeError> {
        let socket = AsyncUdpSocket::bind("0.0.0.0:0").await?;
        let target = tokio::net::lookup_host((self.host.as_str(), self.port))
            .await?
            .next()
            .ok_or(BridgeError::Config("host resolved to no addresses".into()))?;
        socket.connect(target).await?;

        let ping = build_unconnected_ping(now_ms(), self.client_guid);
        socket.send(&ping).await?;

        let mut buf = vec![0u8; 2048];
        let read = tokio::time::timeout(self.timeout, socket.recv(&mut buf)).await;
        match read {
            Err(_) => Err(BridgeError::Raknet(crate::error::RaknetError::Timeout)),
            Ok(Err(err)) => Err(err.into()),
            Ok(Ok(n)) => {
                buf.truncate(n);
                let pong = parse_unconnected_pong(&buf)?;
                Motd::parse(pong.motd).map_err(BridgeError::from)
            }
        }
    }
}

impl BedrockStatusSource for RakNetStatusSource {
    fn fetch(&self) -> Pin<Box<dyn Future<Output = Result<Motd, BridgeError>> + Send + '_>> {
        Box::pin(async move {
            if let Some(cached) = &*self.cache.read().await {
                if cached.fetched_at.elapsed() < self.ttl {
                    return Ok(cached.motd.clone());
                }
            }
            let motd = self.ping().await?;
            *self.cache.write().await = Some(Cached {
                fetched_at: Instant::now(),
                motd: motd.clone(),
            });
            Ok(motd)
        })
    }
}

/// Monotonic-ish wall clock in milliseconds (RakNet time field).
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// Random client GUID derived once per process.
///
/// Servers only echo the GUID back, so a time-and-pid-mixed value is
/// sufficient; the derivation is panic-free on every platform.
fn client_guid() -> u64 {
    use std::sync::OnceLock;
    static GUID: OnceLock<u64> = OnceLock::new();
    *GUID.get_or_init(|| {
        (now_ms() ^ (u64::from(std::process::id()) << 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_blocking_rejects_unreachable_host() {
        let result = ping_blocking("127.0.0.1", 1, Duration::from_millis(150));
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn silent_bedrock_times_out_cleanly() {
        let source =
            RakNetStatusSource::new("127.0.0.1", 1).with_timeout(Duration::from_millis(150));
        let err = source.fetch().await.unwrap_err();
        // Windows turns ICMP port-unreachable into ConnectionReset, so the
        // failure surfaces as either the RakNet timeout or an I/O error;
        // both are acceptable "server not answering" outcomes.
        assert!(matches!(err, BridgeError::Raknet(_) | BridgeError::Io(_)));
    }
}
