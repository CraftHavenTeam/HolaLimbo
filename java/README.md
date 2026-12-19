# HolaAPI for Java 21

HolaAPI runs trusted Java plugins on standalone listeners or a shared HolaWorlds engine. Install the matching HolaAPI.jar from the same release as the native binary.

## Try the example

1. Extract a release. Run the native server once to generate config.toml and stop it.
2. Install Java 21 or newer and check that `java -version` works in the server environment.
3. Create a directory named `plugins` beside the server binary. Copy Welcome.jar into it. Keep HolaAPI.jar beside the binary.
4. Edit the existing settings under `[limbo]` in config.toml.

```toml
[limbo]
java_host = "HolaAPI.jar"
plugin_directory = "plugins"
```

5. Start the native server from that directory. Look for `Loaded example.Welcome`, join and run `/hello`. Expect a greeting, the protocol number and a half-full XP bar.

The optional launcher `java -jar HolaAPI.jar config.toml` starts the local native binary from the working directory. It adds a launcher JVM. Starting the native executable directly uses less memory. The separate `plugins` boolean controls Rhai scripts.

## Build your own JAR

Use JDK 21 and Node.js 20+ in the project root. Run `node java/build.cjs` to build the SDK and [Welcome](../examples/java/Welcome.java). To build another single-file plugin, copy Welcome.java into MyPlugin.java, rename the class to MyPlugin and keep the package declaration.

```sh
node java/build.cjs MyPlugin.java example.MyPlugin
```

Deploy dist/MyPlugin.jar in the configured plugin directory and dist/HolaAPI.jar beside the server. Remove Welcome.jar if it handles the same command. Restart to reload.

For Gradle, use `compileOnly(files("libs/HolaAPI.jar"))` with the SDK from the same release. Implement [HolaPlugin](HolaPlugin.java) with a public no-argument constructor. Add a file named `src/main/resources/META-INF/services/holalimbo.HolaPlugin` containing the fully qualified provider class name on its own line. Package your own dependencies with the plugin. Each JAR gets a separate class loader.

## Callbacks and performance

Override register(HolaAPI api) and use api.on(Hook.JOIN, callback) or api.command("hello", callback). Command names are unique lowercase labels without a slash. The original hooks() and handle() interface remains supported. Use e.world to distinguish managed worlds or standalone listeners (standalone). Key shared state by world and player UUID. Hook.COMMAND corresponds to on_command. See the [server reference](../README.md) for input formats and actions. [Event](Event.java) exposes the player name, UUID string, protocol and input. Return actions during handle() using the convenience methods or e.action("time:6000"). LOGIN only accepts kick, CONFIG only accepts packet, and LEAVE is a best-effort notification. Use the forwarded identity after login. Never pass untrusted chat text directly to action().

One JVM per enabled standalone listener or managed engine processes subscribed events sequentially, in filename order, after Rhai. No listening port is needed. Avoid blocking calls and subscribe to movement or packet events only when necessary. Java has the same OS privileges as the server. Install only trusted JARs.

Startup requires at least one subscribed provider. The queue holds 256 events. A full queue fails the affected session. A three-second reply timeout stops that listener's Java host. Restart the server after fixing a stalled plugin. Each event allows 64 actions across all Java plugins, each up to 65535 UTF-8 bytes, subject to server packet limits. Runtime exceptions discard the failing callback’s actions and reject login during LOGIN. Background tasks cannot retain an event to send actions later.
