# Virtual servers on Velocity

Use this optional mode to run existing [LimboAPI](https://github.com/Elytrium/LimboAPI) plugins unchanged. Velocity loads the JARs and the official LimboAPI runtime handles protocol packets and virtual sessions. HolaWorlds adds named worlds, admin commands and a Java API. The Rust backend remains independent. It does not implement the LimboAPI ABI or run Velocity plugins in its Java host.

## Install

1. Stop the proxy and select matching Velocity, Java and LimboAPI builds. See the tested versions below.
2. Copy the upstream LimboAPI runtime, bridge/HolaWorlds.jar and your trusted LimboAPI plugins into **Velocity's plugins directory**. Do not install the compile-only API artifact. No third-party JARs are bundled.
3. Configure a return backend such as `lobby` in velocity.toml. It can be a Hola Limbo Rust listener with matching modern forwarding settings.
4. Optional routing through HolaBridge.jar requires the destination in plugins/holabridge/bridge.properties to exist. HolaWorlds works independently of HolaBridge.
5. Start Velocity and check that all plugins initialized successfully. Use the console or grant `holaworlds.admin` only to trusted administrators.

## Commands

```text
holaworld create queue
holaworld list
holaworld send queue Alex lobby
holaworld leave Alex
holaworld remove queue
```

The player can also use `/leave` inside a managed world. The last argument of send is a registered return server. Virtual worlds are local to the proxy and do not appear in Velocity's backend list. Each name accepts 1–32 lowercase ASCII letters, digits, underscores or hyphens. A world persists until removed or the proxy stops. Busy worlds cannot be removed. Other plugins manage their own LimboAPI worlds separately.

## Java API

Declare dependencies on holaworlds and limboapi in velocity-plugin.json. Compile against HolaWorlds.jar, the Velocity API and the LimboAPI API. From a Velocity plugin after initialization, with a connected player and a registered lobby, use

```java
var worlds = (team.crafthaven.hola.HolaWorlds) proxy.getPluginManager()
    .getPlugin("holaworlds").orElseThrow().getInstance().orElseThrow();
worlds.create("queue", net.elytrium.limboapi.api.chunk.Dimension.OVERWORLD, world -> {});
worlds.send(player, "queue", proxy.getServer("lobby").orElseThrow());
```

Create each world once and reuse it. The setup callback runs synchronously before publication. Avoid blocking work in it. A successful send indicates the request started. Use worlds.leave(player) to return and worlds.remove("queue") after the last visit ends. Let HolaWorlds own disposal.

## Resource use and verification

No separate process, port or polling task per world. The module limits the registry to 32 worlds and sets view and simulation distances to two. The upstream runtime prepares packet data and uses JVM and native memory. Limit its prepared version range only when your proxy actually restricts client versions. Measure memory before increasing the number of worlds. There is no per-world memory guarantee.

Build locally with JDK 21, Node.js and the compile-time artifacts Velocity 3.5.1 build 615 and net.elytrium.limboapi:api:1.1.26.

```sh
node bridge/build.cjs velocity.jar HolaBridge.jar
node bridge/build.cjs velocity.jar HolaWorlds.jar api.jar
```

The isolated integration test used Java 25, Velocity 4.4.1 build 1, the [LimboAPI development build](https://github.com/Elytrium/LimboAPI/releases/tag/dev-build) labelled 1.2.0 (SHA-256 `c415ef56c8778957f53b1b4998812091c7a8b5fdb851b0861b2af9ec0d547cd2`) and unmodified [LimboReconnect 1.1.7](https://github.com/Elytrium/LimboReconnect/releases/tag/1.1.7). The development URL changes. The stable 1.2.0 artifact failed to initialize on this proxy version.

To reproduce, install minecraft-protocol, set JAVA_HOME to Java 25 and set HOLA_BRIDGE, HOLA_WORLDS, LIMBO_API and LIMBO_RECONNECT to the four plugin JAR paths. Run `node tests/switch.cjs <rust-binary> <velocity-jar> <default-velocity.toml>`. The test uses loopback, two temporary Rust listeners and a 1.20.4 headless client. It restricts packet preparation to that protocol for the test only. Release CI compiles the modules. This proxy test runs separately.
