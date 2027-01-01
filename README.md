# jbbridge

**Java ⇄ Bedrock status bridge in Rust** — lets a Minecraft Java Edition client see a Bedrock Edition server in its server list, built as a Horizon native mod.

```
Java client ──Server List Ping──▶ jbbridge ──RakNet Unconnected Ping──▶ Bedrock server (e.g. sbs.ccgn.co:19132)
```

> Learning / interoperability project. Not affiliated with Mojang or Microsoft.

## What works today (v0.1, `crates/core`)

- **RakNet codec**: `UnconnectedPing` (0x01) / `UnconnectedPong` (0x1c) build & parse, zero-copy, verified against the [Minecraft Wiki RakNet spec](https://minecraft.wiki/w/RakNet) (magic `00ffff00fefefefefdfdfdfd12345678`, big-endian longs, `u16`-prefixed MOTD string).
- **Bedrock MOTD decoding**: both the classic semicolon layout (`MCPE;name;protocol;version;online;max;uuid;subline;gamemode`) and the newer JSON layout, with tolerant field handling.
- **Java status server**: VarInt/frame codec, handshake parse, status-response JSON. The client's protocol version is **echoed back** so every Java client version sees the Bedrock server as joinable.
- **Bridge seam**: `BedrockStatusSource` trait + `RakNetStatusSource` (TTL-cached UDP pings) + thread-friendly `ping_blocking` for game-thread use.
- **CLI**: `jbbridge serve --bedrock-host sbs.ccgn.co --listen 127.0.0.1:25565`

Try it against a real server:

```sh
cargo run -p jbbridge-core --bin jbbridge -- serve --bedrock-host sbs.ccgn.co --listen 127.0.0.1:25565
# then add 127.0.0.1:25565 as a server in any Java client
```

## Roadmap

| Stage | Scope | Status |
|---|---|---|
| v0.1 | Status only: Bedrock MOTD visible in the Java/Horizon server list | **this repo** |
| v0.2 | Join redirect: `MODIFY_ARG` mixin on `Session::connect` + a Rust Bedrock-session translation layer | planned |
| v0.3+ | Full protocol translation (the ~300-class core of ViaBedrock, reimplemented) | long-term |

The trait boundary at [`crates/core/src/bridge.rs`](crates/core/src/bridge.rs) (`BedrockStatusSource`) is the insertion point where the pinger becomes a full session.

## Horizon native mod (`mod/`)

`mod/` is the Horizon native-mod shell that turns `jbbridge-core` into a `.hmod`.

Pinned to the local install **`nightly-2027-01-01-0632bb9`** (Minecraft 26.4.1):

- `game = "26.4.1"`
- `horizon = 0632bb989214233e82dcd837950a521c15d97d02`
- `mixins = 4b21053b491513f3991272cca1898e39889de06c` (horizon-mixins tool)

Build it on a machine with the matching Horizon install:

```sh
cargo horizon-mod check   # fetches .horizon/sdk/
horizon-launcher native-build . --instance <NAME> --trust-native-code
```

After upgrading Horizon, re-pin with `cargo horizon-mod update --horizon <BUILD>`.

It is not part of the cargo workspace on purpose: it only compiles where the SDK exists.

## Quality gates

`crates/core` is held to: `cargo fmt --all` clean, `cargo clippy --all-targets -- -D warnings` clean, `cargo test` green (unit + integration + doc tests), zero `unwrap`/`expect`/`panic!`/`unsafe` in production code.

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

## Repository layout

```
jbbridge/
├── crates/core/          # jbbridge-core: protocol library + CLI (workspace member)
│   └── src/
│       ├── bedrock/      # RakNet codec + MOTD parsing
│       ├── java/         # frames, handshake, status JSON, TCP server
│       ├── bridge.rs     # BedrockStatusSource trait + RakNet source (TTL cache)
│       ├── error.rs      # thiserror error taxonomy
│       └── main.rs       # jbbridge serve ...
└── mod/                  # Horizon native mod shell (.hmod), built by the launcher
```

## Notes

- **RakNet is deprecated upstream**: Bedrock 26.60+ prefers NetherNet (WebRTC). RakNet still works for servers like `sbs.ccgn.co` (Bedrock 1.26.70 / protocol 2259); NetherNet support is a v0.3 concern.
- The 5-IP round-robin behind `sbs.ccgn.co` (DonutShield) has one slow node (`40.223.15.101`); direct IP is an option if DNS lands on it.
- MT/credits aside: this project speaks real game protocols but is for interoperability and learning only.
