# Hola Limbo

[![Release](https://github.com/CraftHavenTeam/HolaLimbo/actions/workflows/release.yml/badge.svg)](https://github.com/CraftHavenTeam/HolaLimbo/actions/workflows/release.yml)

Hola Limbo is an independent Minecraft Java Edition waiting server written in Rust. It keeps players connected in an empty world while a proxy routes them to another server. It does not simulate gameplay or save a world.

**Experimental.** The server targets 53 Java Edition protocols from 1.7.2 through 26.4. The test suite includes packet tests, independent headless clients and Velocity switching. Graphical vanilla clients and native Bedrock connections have not been verified. Snapshots are outside the test matrix.

## Write a Java plugin

Use the [Java 21 guide](java/README.md) and [Welcome example](examples/java/Welcome.java) to build a JAR with join and command handlers. Releases include HolaAPI.jar and Welcome.jar. Java is optional.

Use [HolaWorlds](bridge/README.md) to manage independent Rust worlds from Velocity. They share one engine, immutable map data and an optional HolaAPI host.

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

Each handler can return a string or an array of actions. Use `chat:`, `action:`, `title:` or `subtitle:` to select the destination. An empty string sends nothing. Handlers run in filename order with fresh scopes. All matching scripts can respond. Command events are limited to one every 200 ms per player. Runtime errors are logged. A syntax error stops startup and identifies the file. Use trusted local scripts only. Module imports are disabled and each call has a 20,000-operation limit.

## Optional Velocity bridge

HolaBridge runs inside Velocity. The Rust backend remains standalone. With JDK 21 and Node.js installed, run `node bridge/build.cjs /path/to/velocity.jar HolaBridge.jar` against a Velocity 3.5.1 distribution. Copy the resulting jar into Velocity's plugins directory. Define a registered server named `limbo` in Velocity or create `plugins/holabridge/bridge.properties` with the correct server name before startup.

```properties
server=limbo
initial=false
maintenance-message=
```

Set `initial=true` to choose this backend when Velocity has an initial server and the player lacks `holabridge.bypass`. The command `/holalimbo` requires `holabridge.join`. Other proxy plugins can call `HolaBridge.send(player)`. Routing happens after proxy authentication and cannot replace an authentication gate. For initial routing the setting overrides existing choices including forced hosts. Test routing on an isolated proxy before enabling it.

The bridge exposes `beforeAuthentication`, `onArrival` and `onProxyDisconnect` to other Java plugins. Each registration returns an `AutoCloseable` for removal. A pre-login listener receives Velocity's `PreLoginEvent`. Reject a connection there if needed, without relaxing the proxy authentication mode. A nonempty `maintenance-message` rejects new logins at this stage. The Rust world starts after proxy authentication.

## Performance and instances

Pass one or more TOML paths to the binary, for example `holalimbo lobby.toml queue.toml`. Each listener needs a different bind address or port. Each owns a world, limits, plugins, forwarding settings and packet cache. Paths are relative to the process working directory. With no arguments, the server loads or creates `config.toml`. Choose distinct `plugin_directory` values to isolate scripts.

Under `[limbo]`, start with the following settings.

| Setting | Default | Behavior |
| --- | --- | --- |
| `cache_mib` | 32 | Per-instance budget for encoded packet bytes. Set 0 to disable. |
| `chunks_per_second` | 50 | Per-player stream rate after spawn, from 1 to 500. |
| `metrics_seconds` | 0 | Positive values print periodic JSON with address, online count, cache hits, misses, bytes and entries. |
| `max_play_packet` | 32768 | Maximum decoded play packet bytes. |
| `max_input_per_second` | 1048576 | Decoded play bytes per connection per one-second window. |
| `max_chat_bytes` | 1024 | Maximum inbound chat text length in UTF-8 bytes. |
| `login_timeout` | 15 | Seconds allowed for handshake, login and spawn. |
| `tick_ms` | 1000 | Per-player plugin timer, from 50 to 60000 milliseconds. |

The cache stores framed join, registry, chunk and image packets after compression negotiation. It separates protocols, coordinates, registry modes and maps. It evicts the oldest insertions when the byte budget or 16,384 entries is reached. It never caches player profiles or private chat. The budget excludes indexes, in-flight writes, source maps and registry tables. Size it for the most common client versions and spawn areas. Compression is optional. A higher chunk rate also increases bandwidth and CPU use on cache misses.

Run `node tests/bench.cjs <binary> 0` and `node tests/bench.cjs <binary> 32` with the optional client test dependencies installed. Each round opens 80 local 1.8 connections and waits for 25 compressed chunks per client. Results include the stream rate limit and client overhead. Use `tests/load.mjs` separately for keep-alives and working set. In one Windows loopback comparison (eight rounds per setting, reversing the order after four rounds), the median for 2,000 chunks was 1,986 ms with caching disabled and 650 ms with a 32 MiB budget. This is a local wall-clock result with variable machine load, not a production throughput estimate.

## Shared world edits

The following actions update all viewers of the affected chunk on the current listener. They work in both Rhai and configured commands. Restrict editing commands to trusted callers in your plugin.

| Action | Effect |
| --- | --- |
| `set_block:-1 64 0 stone` | Override a block using a vanilla name and its default state. |
| `set_light:-1 64 0 12 9` | Set sky and emitted light from 0 to 15. This changes the specified cell without simulating light propagation. |
| `set_biome:-1 64 0 5` | Set a numeric biome in the containing 4 × 4 × 4 cell. Older 2D clients use the layer at Y=0. |
| `reset_chunk:-1 64 0` | Drop all overrides in the chunk containing this block. |

The original file stays immutable. Each affected chunk has a sparse, revisioned snapshot. Readers can finish encoding an older snapshot while writers update the current one. Clients in range receive refreshed chunks at the configured streaming rate. Pending updates for the same chunk are combined. Cached packets for unchanged chunks remain reusable. Old revisions are evicted within the normal cache budget. A listener allows 65,536 live overrides across up to 4,096 edited chunks. Changes last until reset or restart. Use `block_at` to read the current block. A temporary `block` action affects just one player and is not stored.

## Inventory and packet extensions

Set `inventory_directory = "inventories/lobby"` under `[limbo]` to persist typed items by player UUID across reconnects and restarts. Use a unique folder for each listener and authenticated forwarding for identities. The default empty path disables disk access. Saved items load before spawn actions. Slot actions, maps and previews are temporary.

```toml
[limbo]
inventory_directory = "inventories/lobby"
codecs = { "47/31" = "f32 varint varint", "47/1" = "string" }
[limbo.commands]
kit = 'give:{"slot":37,"item":"stone","count":3,"name":"Welcome","lore":["Hola"],"glint":true}'
clear = 'give:{"slot":37,"item":"stone","count":0}'
show = "preview:1 0 0"
```

`give` accepts a JSON object with a named item, slot, count and optional name, lore, damage and glint. Legacy encodings use NBT and omit the glint override. Use the raw `slot` action for additional version-specific components. `preview` displays the first 27 named item stacks from a schematic chest, barrel, shulker box, hopper, furnace, dropper or dispenser in slots 9–35. This is a read-only view of item names and quantities. It does not execute loot tables or simulate clicks.

Codec keys are decimal protocol/packet pairs. Supported ordered fields are `bool`, `u8`, `i16`, `i32`, `i64`, `varint`, `f32`, `f64` and `string`. Prefix a type with `?` for a boolean presence marker or `[]` for a VarInt-length list. For example `[]?i16` accepts a list with nullable entries. Nesting is limited to eight levels and each list to 256 entries. Use `encode:31 [0.5,4,20]` with the example schema on protocol 47. The `on_decode` hook receives a decimal ID, a space and a JSON array for matching inbound packets. Parsing rejects trailing data. The same layout applies in both directions. Use only IDs and layouts appropriate for the client and direction.

## Player and world actions

Use `on_spawn = ["time:6000", "weather:clear", "xp:0.5 5 25"]` under `[limbo]`. Commands and Rhai callbacks use the same strings. The server expands `{player}`, `{protocol}`, `{online}` and `{ping}` (last measured round trip in milliseconds). See [lobby.rhai](examples/lobby.rhai). Only install trusted plugins. Never return user input as a complete action or interpolate untrusted text into a packet or routing action.

| Action | Behavior |
| --- | --- |
| `chat:Hello`, `title:Ready`, `subtitle:Wait`, `action:Loading` | Display text to this player. |
| `teleport:8 64 8 0 0` | Absolute X Y Z yaw pitch with a new teleport ID. |
| `gamemode:3` | 0 survival, 1 creative, 2 adventure, 3 spectator. 1.7 lacks spectator mode. |
| `abilities:7 0.05 0.1` | Flags, fly speed and walk speed. Flags combine invulnerable 1, flying 2, allow flight 4 and creative 8. |
| `time:6000`, `weather:rain`, `weather:clear` | Override time or weather. |
| `xp:0.5 4 20` | Bar fraction, level and total XP. |
| `slot:37 stone 3` | Slot, item name or numeric ID, count. Zero clears. An optional fourth argument supplies hex-encoded wire NBT or the complete component patch for that protocol. |
| `block:1 64 3 glass` | Send a temporary player-only block change. Use a default block name or protocol state ID. Reloading the chunk restores the file. |
| `map:logo 36` | Send a map and put it in slot 36. Use `none` for pixels only. |
| `kick:Goodbye` | Close with a reason. |
| `connect:lobby` | Ask the proxy to connect to a registered server via the BungeeCord channel. Requires proxy support. |
| `transfer:example.org 25565` | Request client transfer on 1.20.5 and later. |
| `plugin:example:channel 0102` | Send a plugin message with a hex payload. |
| `event:3 2`, `packet:12 00ff` | Advanced game-event ID and float, or decimal packet ID and hexadecimal payload. Use only with matching protocols. |

Open [map.html](examples/map.html) locally to convert an image to 16,384 indexed map pixels. Configure `maps = { logo = "logo.map" }` in `[limbo]`. Images are loaded at startup. The converter uses a limited common palette. Map IDs follow the alphabetical order of configured names, starting at zero.

World settings include `dimension` (`overworld`, `the_nether`, `the_end`), `game_mode`, `reduced_debug`, `simulation_distance`, `fly_speed`, `walk_speed`, `biome` (numeric registry index, version dependent), `sky_light` and `block_light` (0–15). The configured levels are defaults. Per-position overrides use packed nibble arrays, with separate light packets for 1.14–1.17 map chunks. Non-overworld dimensions use Y=0–255. These options do not enable gameplay simulation.

### Rhai hooks

All hooks receive the player name, integer protocol ID and a string. Play hooks accept up to 32 actions per call, each up to 4096 bytes. Input hooks sample at most 64 inbound packets per second per player. Hook names are indexed at startup.

| Hook | Third argument and timing |
| --- | --- |
| `on_login` | UUID after forwarding and capacity checks. Only `kick:` is honored. |
| `on_config` | UUID before configuration registries on 1.20.2+. Only raw configuration `packet:` actions are sent. |
| `on_spawn`, `on_join` | UUID after spawn. Both run in that order. |
| `on_tick` | Elapsed session milliseconds as text. |
| `on_chat`, `on_command` | Chat text or command without the slash. |
| `on_move`, `on_rotate`, `on_ground` | Space-separated X Y Z, yaw pitch, or true/false. |
| `on_teleport` | Client acknowledgement ID. |
| `on_click` | First 2048 bytes of a container click payload as hex. |
| `on_plugin_message` | Channel and hex data for messages up to 2048 bytes. |
| `on_packet` | Hex play packet including ID, up to 2048 bytes. |
| `on_leave` | UUID for cleanup or logging. |

Use `block_at(x,y,z)` to query the map with current shared overrides, and `item_id(protocol,name)` or `state_id(protocol,name)` for numeric lookups. Missing names return -1. This is a standalone Rust backend. The optional bridge handles initial server selection. It does not load Java plugins into the Rust process or intercept unauthenticated sessions.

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

Use a gzip-compressed Sponge v2 or v3 `.schem`, legacy MCEdit `.schematic` or Java structure `.nbt` file. The extension selects the parser. Structure files use the first palette. The volume limit also bounds expanded structure cells to one cell per byte of the configured NBT budget. Merge these keys into the existing `[limbo]` section. This example centers a 512 × 512 map around X=0, Z=0.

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

Vanilla names and properties such as `minecraft:oak_log[axis=x]` resolve against each client's block table. Missing properties use that version's defaults. Unknown properties or values are ignored. Legacy clients use the closest available metadata. Unknown names, including blocks introduced in later versions, use `missing_block`, which must exist on all supported versions. Use `"air"` to hide them. The loader reads plain sign text from Sponge v2 and v3 block entities. Clients before 1.20 receive the front face only. Hanging signs and back faces require 1.20 or later. Formatting, click events, unsupported block entities, embedded offsets, entities and file-defined custom biomes are ignored. Supported containers can be previewed. Edits are held in memory.

### Protocol data and map verification

The executable embeds compact tables. Normal builds need no data downloads. To regenerate them, install `minecraft-data@3.120.0` and `prismarine-nbt` for Node.js. Run `node tests/block-tables.cjs <reports-root>` with Mojang block reports at `data-26.1/reports/blocks.json` through `data-26.4/reports/blocks.json` below that root. Run `node tests/action-ids.cjs <reports-root>` and `cargo fmt` for action IDs and item tables. Include the matching `packets.json` and `registries.json` reports. For 26.x, place verified server bundles and their extracted versions/ and libraries/ trees in the reports root. Run `node tests/export-registries.cjs <reports-root>` using JDK 25 and tar. This runs only the vanilla data bootstrap. Then use `node tests/registry-ids.cjs <reports-root>` with the older mcmeta summaries, `node tests/registry-tables.cjs <reports-root>` and `node tests/check-registries.cjs` to generate and check the registry packets. These scripts use versioned protocol data from minecraft-data and Mojang reports.

Set `HOLA_LARGE_MAP=1` when running `node tests/clients.cjs target/release/holalimbo 1.21.4 1.21.11 26.1` to decode 320 palette entries in a generated 1,024-chunk map. Set `HOLA_NO_PACK=1` to exercise clients returning an empty known-pack list. The server can send embedded registry data on an empty pack reply through 26.4. The 26.x data uses the synchronized registry codecs for each release. Earlier versions use recorded protocol metadata and may lack variant groups.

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
- [x] Export synchronized registries for 26.1–26.4 and support empty pack replies through 26.4.
- [ ] Verify older 1.21 variant registries on clients without a matching pack.

### Proxy and player experience
- [x] Pass through texture properties, support legacy forwarding and BungeeGuard, and accept signed Floodgate-prefixed profiles.
- [x] Add configurable titles, action bars, boss bars and tab list headers.
- [x] Support spawn settings, multi-chunk Sponge v2/v3 schematics and configurable commands.
- [x] Load Rhai plugins with join, command and leave hooks.
- [x] Resolve versioned vanilla block states and stream large maps as players move.
- [x] Decode the spawn palette in a 512 × 32 × 512 map with 13 headless client versions from 1.13.2 through 26.1.
- [x] Show plain text on schematic signs and send both faces to compatible clients.
- [x] Read common container block entities and display their named stacks.
- [ ] Test a live Bedrock player through Geyser and Floodgate.

### Virtual server API
- [x] Run multiple listeners with separate worlds and plugin directories.
- [x] Add player actions, per-player timers, login gates and input callbacks.
- [x] Load legacy schematics and structure NBT and expose static block queries.
- [x] Send maps, inventory slots, XP, world time and temporary block changes.
- [x] Route authenticated players with HolaBridge and test backend switching with 24 headless versions.
- [x] Expose pre-authentication, arrival and disconnect callbacks through HolaBridge.
- [x] Manage temporary native worlds through HolaWorlds and release the engine after the last removal.
- [x] Share a Java 21 HolaAPI host across managed worlds and route named commands.
- [x] Add shared world edits, revisioned partial snapshots, position-based light and biome updates.
- [x] Add typed item fields, persistent virtual inventory slots and custom primitive packet codecs.
- [x] Encode separate light packets for 1.14–1.17 map chunks.
- [x] Add nested arrays and optional fields to custom packet layouts.
- [ ] Extend typed item components beyond names, lore, damage and glint.
- [ ] Verify lighting, dimensions and inventory rendering with graphical clients.

### Operations
- [x] Share bounded prepared packet caches, expose JSON metrics and configure per-player streaming limits.
- [x] Publish tested Windows and Linux builds with checksums.
- [x] Add compression controls, concurrent player limits per address and structured logging.
- [x] Measure working set and keep-alive stability with 100 local connections for 60 seconds.

On one Windows loopback run using protocol 47, 100 clients stayed connected for 60 seconds with no drops. Server working set rose from 7.2 MB at startup to 11.1 MB at the first sample and stayed near that value. This short check does not measure production capacity.

Protocol references include the [Minecraft Wiki](https://minecraft.wiki/w/Java_Edition_protocol/Packets), [minecraft-data](https://github.com/PrismarineJS/minecraft-data) and [mcmeta](https://github.com/misode/mcmeta).
