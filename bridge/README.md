# HolaWorlds

HolaWorlds is a Java 21 Velocity plugin that manages worlds in a single native Hola Limbo process. The process starts on the first create request and stops when the last world is removed. This also clears shared Java plugin state. It accepts control messages over private process pipes. Each world has its own ephemeral IPv4 loopback listener and a private Velocity destination. No new public port or velocity.toml server entry is needed for a world.

## Install

1. Configure Velocity for modern forwarding. Set up a regular return server such as `lobby`. Stop the proxy before installing JARs.
2. Place `bridge/HolaWorlds.jar` in Velocity's `plugins` directory. Put the matching release binary in `plugins/holaworlds/holalimbo` on Linux or `plugins/holaworlds/holalimbo.exe` on Windows. Keep the Linux executable bit set.
3. The default secret file is `forwarding.secret` in the proxy working directory. If yours differs, create `plugins/holaworlds/worlds.properties` with `secret=path/to/your.secret`. The optional `binary` property accepts a path relative to the holaworlds directory or an absolute path. Use forward slashes on Windows.
4. Optionally copy config.example.toml to `plugins/holaworlds/config.toml`. The first creation generates defaults if the file is absent. The engine overrides bind and forces modern forwarding with the proxy secret. Paths in this file resolve from the holaworlds directory.
5. Start Velocity. Use its console or grant trusted administrators `holaworlds.admin`. HolaBridge.jar is optional and handles initial routing to a separately configured server.

## Commands

```text
holaworld create queue
holaworld create afk
holaworld list
holaworld send queue Alex lobby
holaworld leave Alex
holaworld remove queue
```

Players can type `/leave` during a managed visit. The return destination must exist in Velocity. World names use 1–32 lowercase ASCII letters, digits, underscores or hyphens. Removal refuses active or pending visits. Removing a world discards its in-memory edits. Worlds are temporary and must be created again after proxy or engine restart.

## Java integration

Declare holaworlds as a Velocity plugin dependency and compile against HolaWorlds.jar and Velocity. After initialization, with a connected player and a configured lobby, use the asynchronous API.

```java
var worlds = (team.crafthaven.hola.HolaWorlds) proxy.getPluginManager()
    .getPlugin("holaworlds").orElseThrow().getInstance().orElseThrow();
var lobby = proxy.getServer("lobby").orElseThrow();
worlds.create("queue").thenCompose(created ->
    worlds.send(player, "queue", lobby));
```

Create once, then reuse the world. Check the returned futures for false or exceptions. Use `names()`, `leave(player)` and `remove("queue")` to manage the lifecycle. Avoid waiting on futures on proxy event threads.

For game events, install HolaAPI.jar beside the native binary and Welcome.jar in `plugins/holaworlds/plugins`. Set `java_host = "HolaAPI.jar"` under the existing [limbo] section. Ensure Java 21 is on PATH. See the [HolaAPI guide](../java/README.md). The server welcome and MOTD support `{world}`. Java callbacks receive `e.world`.

## Resources

One template supplies settings, the immutable schematic and maps to all worlds. Each world gets its own block edits, cache, player limits and inventory subdirectory. The 32-world cap does not cap total memory. Size cache_mib and max_players per world. A single optional Java host serves all managed worlds. Keep callbacks short because a slow plugin affects every world sharing the host. No extra JVM runs with java_host empty. Restart the proxy to reload settings or replace plugins.

## Build and test

Use JDK 21, Node.js and a Velocity 3.5.1 JAR. Only Velocity is needed on the compilation classpath.

```sh
node bridge/build.cjs velocity.jar dist/HolaBridge.jar
node bridge/build.cjs velocity.jar dist/HolaWorlds.jar worlds
node java/build.cjs
node tests/worlds.mjs target/release/holalimbo
```

For the isolated Velocity test, install minecraft-protocol and set HOLA_BRIDGE and HOLA_WORLDS to the built plugin JAR paths. Run `node tests/switch.cjs <native-binary> <velocity-jar> <default-velocity.toml>`. It starts two loopback backends and a temporary proxy, creates two managed worlds, checks a Java greeting on a 1.20.4 client, rejects deletion during a visit, returns through /leave and removes both worlds.
