# Hola Limbo

[![Release](https://github.com/CraftHavenTeam/HolaLimbo/actions/workflows/release.yml/badge.svg)](https://github.com/CraftHavenTeam/HolaLimbo/actions/workflows/release.yml)

Hola Limbo is an independent Minecraft Java Edition waiting server written in Rust. It keeps players connected in an empty world while a proxy routes them to another server. It does not simulate gameplay or save a world.

**Experimental.** The server targets 53 Java Edition protocols from 1.7.2 through 26.4. The test suite includes packet tests, independent headless clients and Velocity switching. Graphical vanilla clients and native Bedrock connections have not been verified. Snapshots are outside the test matrix.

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

## Write a plugin

1. Set `plugins = true` under `[limbo]` in `config.toml`. On older installations add the section if it is missing.
2. Create a `plugins` directory inside the working directory. Copy [hello.rhai](examples/hello.rhai) into it.
3. Restart the server and type `/hello` or `/protocol` in chat.

Plugins use Rhai scripts. Java plugin jars and Bukkit APIs are unsupported. No Rust rebuild is required. This is a complete command plugin you can save as `plugins/version.rhai`.

```rhai
fn on_command(player, protocol, command) {
    if command == "version" {
        return "chat:" + player + ", your protocol is " + protocol.to_string();
    }
    ""
}
```

| Optional hook | Third argument | Result |
| --- | --- | --- |
| `on_join(player, protocol, uuid)` | Player UUID | One message for the joining player |
| `on_command(player, protocol, command)` | Command including arguments, without the slash | One reply for the sender |
| `on_leave(player, protocol, uuid)` | Player UUID | Return an empty string. Use `print()` for logging |

Each handler returns a string. Use `chat:`, `action:`, `title:` or `subtitle:` to select the destination. An empty string sends nothing. Handlers run in filename order with fresh scopes. All matching scripts can respond. Command events are limited to one every 200 ms per player. Runtime errors are logged. A syntax error stops startup and identifies the file. Use trusted local scripts only. Module imports are disabled and each call has a 20,000-operation limit.

## Customize the waiting room

Merge these values into the existing sections. Leave text fields empty to disable them. The action bar appears once on join. Boss bars require Java Edition 1.9 or newer. Titles and TAB headers start at 1.8.

```toml
[limbo]
spawn = [8.0, 64.0, 8.0]
rotation = [90.0, 0.0]
title = "Welcome, {player}"
subtitle = "Please wait"
action_bar = "Connecting..."
boss_bar = "Waiting room"
tab_header = "Hola Limbo"
tab_footer = "Protocol {protocol}"
compression_threshold = 256
per_ip = 3
json_logs = true
plugins = true

[limbo.commands]
help = "chat:Hello, {player}. Use /server to change servers."
```

- Rotation uses yaw and pitch in degrees. Spawn height must be in the range 0 to 255. Without a schematic the server sends one empty spawn chunk.
- `compression_threshold` is measured in bytes. Use -1 to disable it or 0 to compress every packet from login onward on supported versions. Java Edition 1.7 uses its own chunk compression.
- `per_ip` limits concurrent logged-in players by client address, using the forwarded address in proxy mode. Zero disables the limit. It does not count status requests. `json_logs` enables JSON lines for ready, join and leave events.
- Command names are lowercase without the slash. Configuration replies support the same message prefixes as plugins. The server advertises configured commands from 1.13 onward. Plugin commands can be typed directly.

## Other proxy setups

For legacy BungeeCord forwarding, turn off `velocity.enabled` and set `legacy = true` and `trusted_proxies = ["127.0.0.1"]` under `[limbo]`. Use exact proxy IP addresses and keep the backend isolated. For BungeeGuard set `bungeeguard_file = "guard.secret"` to a file containing the shared token alone. An invalid or missing token is rejected when the file is configured. Signed texture properties are passed through to clients that support profiles.

For [Floodgate on Velocity](https://geysermc.org/wiki/floodgate/setup/proxy-servers/), use modern forwarding and set `limbo.floodgate_prefix` to the proxy's punctuation prefix, for example `"."`. This accepts prefixed names in signed profiles. Bedrock translation and authentication stay on the proxy. There is no backend Floodgate API or decryption of standalone Floodgate payloads.

## Build and test

Install stable Rust and Node.js 20 or newer. Node.js is only required for the TCP tests.

```sh
cargo test --locked --release
cargo build --locked --release
node tests/smoke.mjs target/release/holalimbo
node tests/features.mjs target/release/holalimbo
node tests/load.mjs target/release/holalimbo 100 60
```

On Windows append `.exe` to the binary path. Adjust the path if you set `CARGO_TARGET_DIR`. The test starts isolated local processes and checks direct login, signed profiles, rejection paths and packet exchange.

The load test runs on loopback and samples server working set on Windows or RSS on Linux. To repeat independent client checks, install the optional test dependencies in a disposable checkout.

```sh
npm install --no-save --ignore-scripts minecraft-protocol@1.68.0 prismarine-chunk@1.41.0 vec3
node tests/clients.cjs target/release/holalimbo
node tests/switch.cjs target/release/holalimbo /path/to/velocity.jar /path/to/default-velocity.toml
```

The switch test uses Java 21, Velocity 3.5.1 and the default TOML from its jar. It starts two temporary backends and a loopback-only offline proxy on ports 39565–39567. The headless client advertises the vanilla core pack. This checks packet decoding and does not render a world.

The [registry index](src/registries.txt) stores vanilla identifiers by protocol range. To regenerate it, run `node tests/registry-ids.cjs <data-directory>` with mcmeta summaries named `ids-<version>.json` for 1.20.6–1.21.11 and extracted Mojang jars at `versions/<version>/server-<version>.jar` for 26.x. The exact version list is in the script. No jars are included in the distribution.

Every branch push starts [Release](.github/workflows/release.yml). Each commit in the push gets separate Windows and Linux build jobs. After both pass, GitHub publishes a prerelease tagged `build-<full commit SHA>` with both archives and `SHA256SUMS`. You can run the workflow manually for a selected ref. Existing releases are preserved.

### Large schematics

Use a gzip-compressed Sponge v2 or v3 `.schem` file. Merge these keys into the existing `[limbo]` section. This example centers a 512 × 512 map around X=0, Z=0.

```toml
[limbo]
spawn = [8.0, 64.0, 8.0]
schematic = "lobby.schem"
schematic_origin = [-256, 0, -256]
view_distance = 6
schematic_limit_mib = 128
missing_block = "stone"
```

The origin is the world position of the minimum X, Y and Z corner. When omitted it defaults to the northwest corner of the spawn chunk at Y=0. Choose a spawn above the floor. The entire map must fit between Y=-64 and Y=319. Clients before 1.20.5 see only Y=0 through 255 in the limbo dimension.

The server reads the map once, stores two bytes per cell and shares it across players. A 512 × 32 × 512 map takes 16 MiB for cells. Allow extra RAM during startup for decompression, NBT and palette tables. The uncompressed NBT limit is configurable from 1 to 1024 MiB. Sponge palette IDs use VarInts and up to 65,536 distinct states can be loaded. The server sends the spawn chunk first, streams nearby map chunks as players fly and unloads distant chunks. View distance is a radius of 2–32 chunks. Larger values increase bandwidth. Enable compression for large lobbies.

Vanilla names and properties such as `minecraft:oak_log[axis=x]` resolve against each client's block table. Missing properties use that version's defaults. Unknown properties or values are ignored. Legacy clients use the closest available metadata. Unknown names, including blocks introduced in later versions, use `missing_block`, which must exist on all supported versions. Use `"air"` to hide them. The loader reads plain sign text from Sponge v2 and v3 block entities. Clients before 1.20 receive the front face only. Hanging signs and back faces require 1.20 or later. Formatting, click events, inventories, other block entity data, embedded offsets, entities and custom biomes are ignored. Maps are static.

### Protocol data and map verification

The executable embeds compact tables. Normal builds need no data downloads. To regenerate them, install `minecraft-data@3.120.0` and `prismarine-nbt` for Node.js. Run `node tests/block-tables.cjs <reports-root>` with Mojang block reports at `data-26.1/reports/blocks.json` through `data-26.4/reports/blocks.json` below that root. Run `node tests/registry-tables.cjs` to encode vanilla registry fields. These scripts use versioned protocol data from minecraft-data and Mojang reports.

Set `HOLA_LARGE_MAP=1` when running `node tests/clients.cjs target/release/holalimbo 1.21.4 1.21.11 26.1` to decode 320 palette entries in a generated 1,024-chunk map. Set `HOLA_NO_PACK=1` to exercise clients returning an empty known-pack list. For 1.20.5 through 26.1 the server can send embedded registry data in response. The available groups vary by release and some newer variant registries are incomplete. Clients on 26.2–26.4 still need a matching core pack.

## Roadmap

### Protocol compatibility
- [x] Implement server list ping, login, capacity limits and keep-alive.
- [x] Add TOML settings and signed Velocity forwarding.
- [x] Exercise 53 protocol IDs with a synthetic TCP client.
- [x] Check world packets and reconnects with independent headless clients from 1.7 through 26.1.
- [x] Switch between two backends through Velocity 3.5.1 with 24 headless client versions from 1.13.2 through 26.1.
- [x] Validate 26.1–26.4 packet IDs against Mojang reports and add spawn chunks and core registry identifiers.
- [ ] Verify rendering and server switching with graphical clients across all protocol families, including 26.2–26.4.
- [x] Expand the 1.16.2–1.20.4 registries and add embedded registry data for empty pack replies through 26.1.
- [ ] Complete variant data and support empty pack replies on 26.2–26.4.

### Proxy and player experience
- [x] Pass through texture properties, support legacy forwarding and BungeeGuard, and accept signed Floodgate-prefixed profiles.
- [x] Add configurable titles, action bars, boss bars and tab list headers.
- [x] Support spawn settings, multi-chunk Sponge v2/v3 schematics and configurable commands.
- [x] Load Rhai plugins with join, command and leave hooks.
- [x] Resolve versioned vanilla block states and stream large maps as players move.
- [x] Decode the spawn palette in a 512 × 32 × 512 map with 13 headless client versions from 1.13.2 through 26.1.
- [x] Show plain text on schematic signs and send both faces to compatible clients.
- [ ] Add more block entity types and inventory previews.
- [ ] Test a live Bedrock player through Geyser and Floodgate.

### Operations
- [x] Publish tested Windows and Linux builds with checksums.
- [x] Add compression controls, concurrent player limits per address and structured logging.
- [x] Measure working set and keep-alive stability with 100 local connections for 60 seconds.

On one Windows loopback run using protocol 47, 100 clients stayed connected for 60 seconds with no drops. Server working set rose from 7.2 MB at startup to 11.1 MB at the first sample and stayed near that value. This short check does not measure production capacity.

Protocol references include the [Minecraft Wiki](https://minecraft.wiki/w/Java_Edition_protocol/Packets), [minecraft-data](https://github.com/PrismarineJS/minecraft-data) and [mcmeta](https://github.com/misode/mcmeta).
