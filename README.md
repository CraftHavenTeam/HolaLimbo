# Hola Limbo

[![Release](https://github.com/CraftHavenTeam/HolaLimbo/actions/workflows/release.yml/badge.svg)](https://github.com/CraftHavenTeam/HolaLimbo/actions/workflows/release.yml)

Hola Limbo is an independent Minecraft Java Edition waiting server written in Rust. It keeps players connected in an empty world while a proxy routes them to another server. It does not simulate gameplay or save a world.

**Experimental.** The packet handlers target 53 protocol IDs from 1.7.2 through 26.4. Synthetic TCP tests cover login and keep-alive traffic. They cannot confirm that every vanilla client loads the world. Registry data is minimal, especially in recent versions. Snapshots and Bedrock are outside the current test matrix.

## Run a build

1. Open [Releases](https://github.com/CraftHavenTeam/HolaLimbo/releases) and choose the commit you want.
2. Download the Windows x86-64 ZIP or Linux x86-64 tarball and compare its SHA-256 hash with the matching line in `SHA256SUMS`.
3. Extract the archive. In that directory, run `.\holalimbo.exe` in PowerShell or `./holalimbo` on Linux.
4. Connect to `127.0.0.1:25566` with a Java Edition client. Stop the server with Ctrl+C.

The first launch creates `config.toml` in the working directory. Restart after editing it. The archive includes [config.example.toml](config.example.toml) so extracting a new build preserves your settings.

## Configuration

| Key | Default | Purpose |
| --- | --- | --- |
| `bind` | `127.0.0.1:25566` | Backend listen address |
| `max_players` | `100` | Simultaneous player limit, from 1 to 100000 |
| `motd` | Hola Limbo • Waiting room | Server list description |
| `welcome` | `Welcome, {player}!` | Message shown on join |
| `velocity.enabled` | `false` | Require signed profiles from Velocity |
| `velocity.secret_file` | `forwarding.secret` | Absolute path or path relative to the working directory |

Direct mode does not authenticate Minecraft accounts. Keep the backend private. For a proxy on the same host, keep the loopback address.

## Velocity modern forwarding

In the existing `velocity.toml`, set the two top-level options before the first table. Add the backend to the existing `[servers]` table.

```toml
player-info-forwarding-mode = "modern"
forwarding-secret-file = "forwarding.secret"

[servers]
limbo = "127.0.0.1:25566"
```

In Hola Limbo's `config.toml`, update the existing section to point to the same secret file. On Windows a literal TOML string such as `'D:\Velocity\forwarding.secret'` preserves backslashes.

```toml
[velocity]
enabled = true
secret_file = "/srv/velocity/forwarding.secret"
```

Restart both processes and use `/server limbo` through the proxy. Modern forwarding requires protocol 1.13 or newer. The backend checks the HMAC-SHA256 signature and player name. It rejects invalid signatures and older protocols. Never commit the secret. See [Velocity forwarding documentation](https://docs.papermc.io/velocity/player-information-forwarding/).

## Build and test

Install stable Rust and Node.js 20 or newer. Node.js is only required for the TCP tests.

```sh
cargo test --locked --release
cargo build --locked --release
node tests/smoke.mjs target/release/holalimbo
```

On Windows append `.exe` to the binary path. Adjust the path if you set `CARGO_TARGET_DIR`. The test starts isolated local processes and checks direct login, signed profiles, rejection paths and packet exchange.

Every branch push starts [Release](.github/workflows/release.yml). Each commit in the push gets separate Windows and Linux build jobs. After both pass, GitHub publishes a prerelease tagged `build-<full commit SHA>` with both archives and `SHA256SUMS`. You can run the workflow manually for a selected ref. Existing releases are preserved.

## Roadmap

### Protocol compatibility
- [x] Implement server list ping, login, capacity limits and keep-alive.
- [x] Add TOML settings and signed Velocity forwarding.
- [x] Exercise 53 protocol IDs with a synthetic TCP client.
- [ ] Verify world loading, reconnects and server switching with real clients across each protocol family.
- [ ] Complete registry and chunk data and validate the 26.x packet mappings.

### Proxy and player experience
- [ ] Preserve forwarded skins and support legacy forwarding, BungeeGuard and Floodgate.
- [ ] Add configurable titles, action bars, boss bars and tab list headers.
- [ ] Support spawn settings, schematic loading and configurable commands.

### Operations
- [x] Publish tested Windows and Linux builds with checksums.
- [ ] Add compression controls, connection limits per address and structured logging.
- [ ] Measure memory usage and connection stability under sustained load.

Protocol references include the [Minecraft Wiki](https://minecraft.wiki/w/Java_Edition_protocol/Packets), [minecraft-data](https://github.com/PrismarineJS/minecraft-data) and [mcmeta](https://github.com/misode/mcmeta).
