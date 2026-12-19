package holalimbo;

import holalimbo.HolaPlugin.Hook;
import java.io.*;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.file.*;
import java.util.*;
import static java.nio.charset.StandardCharsets.UTF_8;

public final class Host {
    private static String read(DataInputStream in) throws IOException {
        int size = in.readInt();
        if (size < 0 || size > 1048576) throw new IOException("Invalid field length");
        byte[] data = new byte[size];
        in.readFully(data);
        return new String(data, UTF_8);
    }

    private static void send(DataOutputStream out, List<String> values) throws IOException {
        var data = values.stream().map(s -> s.getBytes(UTF_8)).toList();
        if (data.size() > 64 || data.stream().anyMatch(b -> b.length > 65535))
            throw new IOException("Invalid response size");
        out.writeByte(data.size());
        for (byte[] bytes : data) {
            out.writeShort(bytes.length);
            out.write(bytes);
        }
        out.flush();
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 2 || !args[0].equals("--plugins")) {
            var binary = Path.of(System.getProperty("os.name").startsWith("Windows")
                ? "holalimbo.exe" : "holalimbo").toAbsolutePath();
            var command = new ArrayList<>(List.of(binary.toString()));
            Collections.addAll(command, args);
            var child = new ProcessBuilder(command).inheritIO().start();
            Runtime.getRuntime().addShutdownHook(new Thread(child::destroy));
            System.exit(child.waitFor());
        }

        var in = new DataInputStream(new BufferedInputStream(System.in));
        var out = new DataOutputStream(new BufferedOutputStream(new FileOutputStream(FileDescriptor.out)));
        System.setOut(System.err);
        System.setIn(InputStream.nullInputStream());
        var handlers = new EnumMap<Hook, List<HolaPlugin>>(Hook.class);
        try (var files = Files.list(Path.of(args[1]))) {
            for (Path jar : files.filter(p -> p.toString().endsWith(".jar")).sorted().toList()) {
                var loader = new URLClassLoader(new URL[]{jar.toUri().toURL()}, Host.class.getClassLoader());
                for (var plugin : ServiceLoader.load(HolaPlugin.class, loader)) {
                    for (var hook : plugin.hooks())
                        handlers.computeIfAbsent(hook, k -> new ArrayList<>()).add(plugin);
                    System.err.println("Loaded " + plugin.getClass().getName());
                }
            }
        }
        if (handlers.isEmpty()) throw new IOException("No HolaPlugin providers in " + args[1]);
        send(out, handlers.keySet().stream().map(h -> "on_" + h.name().toLowerCase(Locale.ROOT)).toList());
        while (true) {
            int protocol;
            try { protocol = in.readInt(); }
            catch (EOFException end) { System.exit(0); return; }
            Hook hook = Hook.valueOf(read(in).substring(3).toUpperCase(Locale.ROOT));
            var event = new Event(hook, read(in), read(in), protocol, read(in));
            try {
                for (var plugin : handlers.get(hook)) plugin.handle(event);
                send(out, event.actions);
            } catch (RuntimeException failure) {
                failure.printStackTrace();
                send(out, hook == Hook.LOGIN ? List.of("kick:Plugin error") : List.of());
            }
        }
    }
}
