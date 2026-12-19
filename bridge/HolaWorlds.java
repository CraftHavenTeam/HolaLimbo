package team.crafthaven.hola;

import com.google.inject.Inject;
import com.velocitypowered.api.command.SimpleCommand;
import com.velocitypowered.api.event.Subscribe;
import com.velocitypowered.api.event.connection.DisconnectEvent;
import com.velocitypowered.api.event.player.ServerConnectedEvent;
import com.velocitypowered.api.event.proxy.ProxyInitializeEvent;
import com.velocitypowered.api.event.proxy.ProxyShutdownEvent;
import com.velocitypowered.api.plugin.annotation.DataDirectory;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.ProxyServer;
import com.velocitypowered.api.proxy.server.RegisteredServer;
import com.velocitypowered.api.proxy.server.ServerInfo;
import net.kyori.adventure.text.Component;
import java.io.*;
import java.net.InetSocketAddress;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import static java.nio.charset.StandardCharsets.UTF_8;

public final class HolaWorlds implements SimpleCommand {
    private final ProxyServer proxy;
    private final Path directory;
    private final Map<String, RegisteredServer> worlds = new TreeMap<>();
    private record Visit(Player player, RegisteredServer target, RegisteredServer back) {}
    private final Map<UUID, Visit> visits = new HashMap<>();
    private final Set<String> removing = new HashSet<>();
    private final ExecutorService control = new ThreadPoolExecutor(1, 1, 0, TimeUnit.SECONDS,
        new ArrayBlockingQueue<>(64), Thread.ofPlatform().daemon().name("hola-worlds").factory());
    private Path binary, secret;
    private volatile Process child;
    private BlockingQueue<String> replies;
    private BufferedWriter writer;
    private boolean closed;

    @Inject public HolaWorlds(ProxyServer proxy, @DataDirectory Path directory) {
        this.proxy = proxy;
        this.directory = directory.toAbsolutePath();
    }

    @Subscribe public void start(ProxyInitializeEvent event) throws IOException {
        Files.createDirectories(directory);
        var file = directory.resolve("worlds.properties");
        if (Files.notExists(file)) Files.writeString(file, "secret=forwarding.secret\n");
        var properties = new Properties();
        try (var input = Files.newBufferedReader(file)) { properties.load(input); }
        var exe = System.getProperty("os.name").startsWith("Windows") ? "holalimbo.exe" : "holalimbo";
        binary = directory.resolve(properties.getProperty("binary", exe)).normalize();
        secret = Path.of(properties.getProperty("secret")).toAbsolutePath();
        var manager = proxy.getCommandManager();
        manager.register(manager.metaBuilder("holaworld").plugin(this).build(), this);
        manager.register(manager.metaBuilder("leave").plugin(this).build(), new SimpleCommand() {
            public boolean hasPermission(Invocation call) {
                return call.source() instanceof Player player && active(player) != null;
            }
            public void execute(Invocation call) {
                if (call.source() instanceof Player player) leave(player);
            }
        });
    }

    private synchronized void launch() throws IOException {
        if (closed) throw new IOException("Shutting down");
        if (child != null && child.isAlive()) return;
        if (!Files.isRegularFile(secret)) throw new IOException("Missing forwarding secret");
        worlds.clear();
        visits.clear();
        var process = new ProcessBuilder(binary.toString(), "--worlds", secret.toString())
            .directory(directory.toFile()).redirectError(ProcessBuilder.Redirect.INHERIT).start();
        child = process;
        var mailbox = new ArrayBlockingQueue<String>(2);
        replies = mailbox;
        Thread.ofPlatform().daemon().name("hola-engine-output").start(() -> {
            try (var reader = process.inputReader(UTF_8)) {
                for (String line; (line = reader.readLine()) != null;) {
                    if (line.startsWith("HOLA/1 ")) mailbox.add(line.substring(7));
                    else System.out.println(line);
                }
            } catch (IOException e) {
                if (process.isAlive()) e.printStackTrace();
            } finally { mailbox.offer(""); }
        });
        writer = process.outputWriter(UTF_8);
        process.onExit().thenRun(() -> {
            synchronized (this) {
                if (child == process) {
                    worlds.clear();
                    visits.clear();
                }
            }
        });
    }

    // Only the control worker touches the pipes. Game traffic bypasses this queue.
    private String request(String command) throws IOException {
        var process = child;
        try {
            writer.write(command);
            writer.newLine();
            writer.flush();
            String result = replies.poll(45, TimeUnit.SECONDS);
            if (result == null || result.isEmpty()) throw new EOFException("Engine unavailable");
            return result;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            process.destroyForcibly();
            throw new IOException(e);
        } catch (IOException e) {
            process.destroyForcibly();
            throw e;
        }
    }

    private CompletableFuture<Boolean> submit(Callable<Boolean> work) {
        try {
            return CompletableFuture.supplyAsync(() -> {
                try { return work.call(); }
                catch (Exception e) { throw new CompletionException(e); }
            }, control);
        } catch (RejectedExecutionException e) { return CompletableFuture.failedFuture(e); }
    }

    public CompletableFuture<Boolean> create(String name) {
        if (!name.matches("[a-z0-9_-]{1,32}")) return CompletableFuture.completedFuture(false);
        return submit(() -> {
            launch();
            synchronized (this) {
                if (worlds.size() >= 32 || worlds.containsKey(name)) return false;
            }
            String reply = request("create " + name);
            if (!reply.startsWith("created ")) throw new IOException("World setup failed");
            var address = new InetSocketAddress("127.0.0.1", Integer.parseInt(reply.substring(8)));
            var target = proxy.createRawRegisteredServer(new ServerInfo("hola-" + name, address));
            synchronized (this) {
                if (closed || !child.isAlive()) return false;
                worlds.put(name, target);
            }
            return true;
        });
    }

    public CompletableFuture<Boolean> remove(String name) {
        return submit(() -> {
            synchronized (this) {
                var target = worlds.get(name);
                if (target == null || visits.values().stream().anyMatch(v -> v.target == target)) return false;
                removing.add(name);
            }
            try {
                if (!request("remove " + name).equals("removed")) return false;
                Process idle = null;
                synchronized (this) {
                    worlds.remove(name);
                    if (worlds.isEmpty()) {
                        idle = child;
                        child = null;
                    }
                }
                if (idle != null) {
                    try {
                        writer.close();
                        if (!idle.waitFor(3, TimeUnit.SECONDS)) idle.destroyForcibly();
                    } finally {
                        if (idle.isAlive()) idle.destroyForcibly();
                        writer = null;
                        replies = null;
                    }
                }
                return true;
            } finally { synchronized (this) { removing.remove(name); } }
        });
    }

    public synchronized List<String> names() { return List.copyOf(worlds.keySet()); }

    public CompletableFuture<Boolean> send(Player player, String name, RegisteredServer back) {
        Visit visit;
        synchronized (this) {
            var target = worlds.get(name);
            if (closed || target == null || removing.contains(name) || !player.isActive() ||
                visits.containsKey(player.getUniqueId())) return CompletableFuture.completedFuture(false);
            visit = new Visit(player, target, Objects.requireNonNull(back));
            visits.put(player.getUniqueId(), visit);
        }
        try {
            return player.createConnectionRequest(visit.target).connectWithIndication().whenComplete((ok, error) -> {
                if (error != null || !Boolean.TRUE.equals(ok)) forget(visit);
                else player.sendMessage(Component.text("HolaWorld ready. Type /leave to return."));
            });
        } catch (RuntimeException e) { forget(visit); throw e; }
    }

    private synchronized void forget(Visit visit) { visits.remove(visit.player.getUniqueId(), visit); }

    private synchronized Visit active(Player player) {
        var visit = visits.get(player.getUniqueId());
        return visit != null && visit.player == player ? visit : null;
    }

    public CompletableFuture<Boolean> leave(Player player) {
        var visit = active(player);
        if (visit == null) return CompletableFuture.completedFuture(false);
        return player.createConnectionRequest(visit.back).connectWithIndication();
    }

    @Subscribe public void connected(ServerConnectedEvent event) {
        var visit = active(event.getPlayer());
        if (visit != null && !visit.target.equals(event.getServer())) forget(visit);
    }

    @Subscribe public void disconnected(DisconnectEvent event) {
        var visit = active(event.getPlayer());
        if (visit != null) forget(visit);
    }

    @Subscribe public synchronized void stop(ProxyShutdownEvent event) {
        closed = true;
        control.shutdown();
        worlds.clear();
        visits.clear();
        if (child != null) child.destroy();
    }

    @Override public boolean hasPermission(Invocation call) {
        return call.source().hasPermission("holaworlds.admin");
    }

    private void report(Invocation call, CompletableFuture<Boolean> result, String yes, String no) {
        result.whenComplete((ok, error) -> {
            if (error != null) error.printStackTrace();
            call.source().sendMessage(Component.text(error != null ? "World engine unavailable" : ok ? yes : no));
        });
    }

    @Override public void execute(Invocation call) {
        if (!hasPermission(call)) return;
        var a = call.arguments();
        try {
            if (a.length == 1 && a[0].equals("list"))
                call.source().sendMessage(Component.text("Worlds " + names()));
            else if (a.length == 2 && a[0].equals("create"))
                report(call, create(a[1]), "Created " + a[1], "Invalid or duplicate name, or world limit reached");
            else if (a.length == 2 && a[0].equals("remove"))
                report(call, remove(a[1]), "Removed " + a[1], "Missing or occupied " + a[1]);
            else if (a.length == 4 && a[0].equals("send"))
                report(call, send(proxy.getPlayer(a[2]).orElseThrow(), a[1], proxy.getServer(a[3]).orElseThrow()),
                    "Sent " + a[2], "Unknown world or transfer failed");
            else if (a.length == 2 && a[0].equals("leave"))
                report(call, leave(proxy.getPlayer(a[1]).orElseThrow()), "Returned " + a[1], "No active visit");
            else call.source().sendMessage(Component.text("holaworld list | create <name> | remove <name> | send <name> <player> <return-server> | leave <player>"));
        } catch (NoSuchElementException e) {
            call.source().sendMessage(Component.text("Unknown player or return server"));
        }
    }
}
