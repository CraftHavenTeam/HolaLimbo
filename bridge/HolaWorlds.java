package team.crafthaven.hola;

import com.google.inject.Inject;
import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.event.Subscribe;
import com.velocitypowered.api.event.connection.DisconnectEvent;
import com.velocitypowered.api.event.proxy.ProxyInitializeEvent;
import com.velocitypowered.api.event.proxy.ProxyShutdownEvent;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.ProxyServer;
import com.velocitypowered.api.proxy.server.RegisteredServer;
import net.elytrium.limboapi.api.Limbo;
import net.elytrium.limboapi.api.LimboFactory;
import net.elytrium.limboapi.api.LimboSessionHandler;
import net.elytrium.limboapi.api.chunk.Dimension;
import net.elytrium.limboapi.api.chunk.VirtualWorld;
import net.elytrium.limboapi.api.player.LimboPlayer;
import net.kyori.adventure.text.Component;

import java.util.*;
import java.util.function.Consumer;

/** Optional Velocity module. No world allocation until the first create call. */
public final class HolaWorlds implements SimpleCommand {
    private final ProxyServer proxy;
    private final LimboFactory factory;
    private final Map<String, Limbo> worlds = new TreeMap<>();
    private final Map<UUID, Visit> visits = new HashMap<>();
    private boolean closed;

    @Inject
    public HolaWorlds(ProxyServer proxy) {
        this.proxy = proxy;
        factory = (LimboFactory) proxy.getPluginManager().getPlugin("limboapi")
            .orElseThrow().getInstance().orElseThrow();
    }

    @Subscribe
    public void start(ProxyInitializeEvent event) {
        var commands = proxy.getCommandManager();
        commands.register(commands.metaBuilder("holaworld").plugin(this).build(), this);
    }

    public synchronized Limbo create(String name, Dimension dimension, Consumer<VirtualWorld> setup) {
        if (closed || worlds.size() >= 32 || !name.matches("[a-z0-9_-]{1,32}") || worlds.containsKey(name))
            throw new IllegalArgumentException("Invalid or duplicate name, world limit reached or shutting down");
        var world = factory.createVirtualWorld(dimension, 0.5, 64, 0.5, 0, 0);
        setup.accept(world);
        var limbo = factory.createLimbo(world);
        try {
            limbo.setName(name).setViewDistance(2).setSimulationDistance(2);
            worlds.put(name, limbo);
            return limbo;
        } catch (RuntimeException | Error e) {
            limbo.dispose();
            throw e;
        }
    }

    public synchronized boolean remove(String name) {
        var world = worlds.get(name);
        if (world == null || world.getCurrentOnline() != 0 ||
            visits.values().stream().anyMatch(v -> v.world == world)) return false;
        worlds.remove(name);
        world.dispose();
        return true;
    }

    public synchronized List<String> names() { return List.copyOf(worlds.keySet()); }

    private final class Visit implements LimboSessionHandler {
        final Player player;
        final Limbo world;
        final RegisteredServer back;
        LimboPlayer session;
        boolean leaving;

        Visit(Player player, Limbo world, RegisteredServer back) {
            this.player = player;
            this.world = world;
            this.back = back;
        }

        @Override public void onSpawn(Limbo limbo, LimboPlayer current) {
            synchronized (HolaWorlds.this) {
                if (visits.get(player.getUniqueId()) != this) return;
                session = current;
            }
            player.sendMessage(Component.text("HolaWorld ready. Type /leave to return."));
        }

        @Override public void onChat(String text) {
            if (text.equalsIgnoreCase("/leave")) leave(player);
        }

        @Override public void onDisconnect() {
            synchronized (HolaWorlds.this) { visits.remove(player.getUniqueId(), this); }
        }
    }

    public boolean send(Player player, String name, RegisteredServer back) {
        Visit visit;
        synchronized (this) {
            var world = worlds.get(name);
            if (closed || world == null || !player.isActive() || visits.containsKey(player.getUniqueId())) return false;
            visit = new Visit(player, world, Objects.requireNonNull(back));
            visits.put(player.getUniqueId(), visit);
        }
        try {
            visit.world.spawnPlayer(player, visit);
            return true;
        } catch (RuntimeException | Error e) {
            visit.onDisconnect();
            throw e;
        }
    }

    public boolean leave(Player player) {
        Visit visit;
        synchronized (this) {
            visit = visits.get(player.getUniqueId());
            if (visit == null || visit.player != player || visit.session == null || visit.leaving) return false;
            visit.leaving = true;
        }
        try {
            visit.session.disconnect(visit.back);
            return true;
        } catch (RuntimeException | Error e) {
            synchronized (this) { visit.leaving = false; }
            throw e;
        }
    }

    @Subscribe
    public synchronized void disconnected(DisconnectEvent event) {
        var player = event.getPlayer();
        var visit = visits.get(player.getUniqueId());
        if (visit != null && visit.player == player) visits.remove(player.getUniqueId());
    }

    @Subscribe
    public synchronized void stop(ProxyShutdownEvent event) {
        closed = true;
        visits.clear();
        worlds.values().forEach(Limbo::dispose);
        worlds.clear();
    }

    @Override public boolean hasPermission(Invocation call) {
        return call.source().hasPermission("holaworlds.admin");
    }

    @Override public void execute(Invocation call) {
        if (!hasPermission(call)) return;
        var a = call.arguments();
        String result = "Usage: holaworld list | create <name> | remove <name> | send <name> <player> <return-server> | leave <player>";
        try {
            if (a.length == 1 && a[0].equals("list")) result = "Worlds " + names();
            if (a.length == 2 && a[0].equals("create")) {
                create(a[1], Dimension.OVERWORLD, world -> {});
                result = "Created " + a[1];
            }
            if (a.length == 2 && a[0].equals("remove"))
                result = remove(a[1]) ? "Removed " + a[1] : "Missing or occupied " + a[1];
            if (a.length == 4 && a[0].equals("send"))
                result = send(proxy.getPlayer(a[2]).orElseThrow(), a[1], proxy.getServer(a[3]).orElseThrow())
                    ? "Sending " + a[2] : "Unknown world or player busy";
            if (a.length == 2 && a[0].equals("leave"))
                result = leave(proxy.getPlayer(a[1]).orElseThrow()) ? "Returning " + a[1] : "No active visit";
        } catch (NoSuchElementException e) {
            result = "Unknown player or return server";
        } catch (IllegalArgumentException e) {
            result = e.getMessage();
        }
        call.source().sendMessage(Component.text(result));
    }
}
