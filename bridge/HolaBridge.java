package team.crafthaven.hola;

import com.google.inject.Inject;
import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.event.Subscribe;
import com.velocitypowered.api.event.player.PlayerChooseInitialServerEvent;
import com.velocitypowered.api.event.proxy.ProxyInitializeEvent;
import com.velocitypowered.api.plugin.annotation.DataDirectory;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.ProxyServer;
import com.velocitypowered.api.proxy.server.RegisteredServer;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Properties;
import java.util.concurrent.CompletableFuture;

/** Optional proxy-side routing for independently configured Rust backends. */
public final class HolaBridge {
    private final ProxyServer proxy;
    private final Path directory;
    private volatile RegisteredServer destination;
    private volatile boolean initial;

    @Inject
    public HolaBridge(ProxyServer proxy, @DataDirectory Path directory) {
        this.proxy = proxy;
        this.directory = directory;
    }

    @Subscribe
    public void start(ProxyInitializeEvent event) throws IOException {
        Files.createDirectories(directory);
        Path file = directory.resolve("bridge.properties");
        if (Files.notExists(file)) {
            Files.writeString(file, "server=limbo\ninitial=false\n");
        }
        Properties options = new Properties();
        try (var in = Files.newBufferedReader(file)) {
            options.load(in);
        }
        String name = options.getProperty("server", "limbo").trim();
        destination = proxy.getServer(name).orElseThrow(() ->
            new IllegalArgumentException("Unknown Velocity server in bridge.properties: " + name));
        initial = Boolean.parseBoolean(options.getProperty("initial", "false"));
        var commands = proxy.getCommandManager();
        commands.register(commands.metaBuilder("holalimbo").plugin(this).build(), new SimpleCommand() {
            @Override public boolean hasPermission(Invocation call) {
                return call.source() instanceof Player && call.source().hasPermission("holabridge.join");
            }
            @Override public void execute(Invocation call) {
                if (hasPermission(call)) {
                    ((Player) call.source()).createConnectionRequest(destination).connectWithIndication();
                }
            }
        });
    }

    @Subscribe
    public void choose(PlayerChooseInitialServerEvent event) {
        if (initial && event.getInitialServer().isPresent()
                && !event.getPlayer().hasPermission("holabridge.bypass")) {
            event.setInitialServer(destination);
        }
    }

    public CompletableFuture<Boolean> send(Player player) {
        if (destination == null) return CompletableFuture.completedFuture(false);
        return player.createConnectionRequest(destination).connectWithIndication();
    }
}
