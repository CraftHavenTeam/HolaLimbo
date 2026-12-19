package holalimbo;

import holalimbo.HolaPlugin.Hook;
import java.io.*;
import java.net.*;
import java.nio.file.*;
import java.util.*;
import static java.nio.charset.StandardCharsets.UTF_8;

public final class Host {
    private static final Map<String, Hook> hooks = new HashMap<>();
    static {
        for (var hook : Hook.values()) hooks.put("on_" + hook.name().toLowerCase(Locale.ROOT), hook);
    }

    private static String field(DataInputStream wire) throws IOException {
        int length = wire.readInt();
        if (length < 0 || length > 1048576) throw new IOException("Invalid event size");
        byte[] data = new byte[length];
        wire.readFully(data);
        return new String(data, UTF_8);
    }

    private static void reply(DataOutputStream wire, List<String> actions) throws IOException {
        wire.writeByte(actions.size());
        for (var action : actions) {
            byte[] data = action.getBytes(UTF_8);
            if (data.length > 65535) throw new IOException("Oversized action");
            wire.writeShort(data.length);
            wire.write(data);
        }
        wire.flush();
    }

    private static void serve(Path directory) throws IOException {
        var input = new DataInputStream(new BufferedInputStream(System.in));
        var output = new DataOutputStream(new BufferedOutputStream(new FileOutputStream(FileDescriptor.out)));
        System.setIn(InputStream.nullInputStream());
        System.setOut(System.err);
        var api = new HolaAPI();
        try (var files = Files.list(directory)) {
            for (var path : files.filter(f -> f.toString().endsWith(".jar")).sorted().toList()) {
                var loader = new URLClassLoader(new URL[]{path.toUri().toURL()}, Host.class.getClassLoader());
                for (var provider : ServiceLoader.load(HolaPlugin.class, loader)) {
                    provider.register(api);
                    System.err.println("Loaded " + provider.getClass().getName());
                }
            }
        }
        var subscriptions = api.start();
        output.writeByte(0xA2);
        reply(output, subscriptions);
        while (true) {
            int version;
            try { version = input.readInt(); }
            catch (EOFException stopped) { return; }
            Hook hook = hooks.get(field(input));
            if (hook == null) throw new IOException("Unrecognized event");
            var event = new Event(hook, field(input), field(input), version, field(input), field(input));
            api.dispatch(event);
            reply(output, event.actions);
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length == 2 && args[0].equals("--plugins")) {
            serve(Path.of(args[1]));
            System.exit(0);
            return;
        }
        String executable = System.getProperty("os.name").startsWith("Windows") ? "holalimbo.exe" : "holalimbo";
        var launch = new ArrayList<>(List.of(Path.of(executable).toAbsolutePath().toString()));
        Collections.addAll(launch, args);
        var server = new ProcessBuilder(launch).inheritIO().start();
        Runtime.getRuntime().addShutdownHook(new Thread(server::destroy));
        System.exit(server.waitFor());
    }
}
