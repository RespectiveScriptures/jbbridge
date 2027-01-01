//! CLI entry point for the jbbridge status bridge.
//!
//! Stdout discipline: only the version banner goes to stdout on explicit
//! request; all logs and diagnostics go to stderr.

use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use tokio::net::TcpListener;

use jbbridge_core::bridge::{BedrockStatusSource, RakNetStatusSource};
use jbbridge_core::java::server::serve;

#[derive(Debug, Parser)]
#[command(name = "jbbridge", version, about = "Java-to-Bedrock status bridge")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Serve a Java server-list status endpoint backed by a Bedrock server.
    Serve {
        /// Bedrock server host or IP (e.g. sbs.ccgn.co).
        #[arg(long)]
        bedrock_host: String,
        /// Bedrock server RakNet port.
        #[arg(long, default_value_t = 19132)]
        bedrock_port: u16,
        /// Local address the Java status server listens on.
        #[arg(long, default_value = "127.0.0.1:25565")]
        listen: String,
        /// Status cache TTL in seconds.
        #[arg(long, default_value_t = 10)]
        ttl_secs: u64,
        /// RakNet ping timeout in milliseconds.
        #[arg(long, default_value_t = 3000)]
        timeout_ms: u64,
    },
}

fn main() {
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("jbbridge: failed to start async runtime: {err}");
            std::process::exit(2);
        }
    };
    if let Err(code) = runtime.block_on(run(cli)) {
        std::process::exit(code);
    }
}

async fn run(cli: Cli) -> Result<(), i32> {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    match cli.command {
        Commands::Serve {
            bedrock_host,
            bedrock_port,
            listen,
            ttl_secs,
            timeout_ms,
        } => {
            let source: Arc<dyn BedrockStatusSource> = Arc::new(
                RakNetStatusSource::new(bedrock_host, bedrock_port)
                    .with_timeout(Duration::from_millis(timeout_ms))
                    .with_ttl(Duration::from_secs(ttl_secs)),
            );
            let listener = match TcpListener::bind(&listen).await {
                Ok(l) => l,
                Err(err) => {
                    eprintln!("jbbridge: cannot bind {listen}: {err}");
                    return Err(2);
                }
            };
            tracing::info!("status bridge listening on {listen}");
            serve(listener, source).await;
            Ok(())
        }
    }
}
